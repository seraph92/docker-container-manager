# 02. 설계서 — 아키텍처 및 모듈 상세 설계

| 항목 | 내용 |
| :--- | :--- |
| 문서 단계 | 설계 (Design) |
| 입력 문서 | `docs/01-analysis.md` (승인됨, 2026-12-14) |
| 관련 문서 | `docs/03-ui-spec.md` (화면·키맵·마우스·다국어), `docs/04-implementation-plan.md` (구현 마일스톤·테스트) |
| 범위 | Phase 1 상세 설계, Phase 2는 확장 지점만 표시 |
| 독자 | 구현 담당(Codex), 리뷰어 |

> **표기 규칙**
> - `FR-xx` / `NFR-xx`는 분석서의 요구사항 ID다.
> - "**반드시**"로 쓴 항목은 구현 시 바꾸면 안 되는 결정이다. "권장"은 더 나은 방법이 있으면 바꿔도 된다.
> - 코드 블록의 Rust 시그니처는 의도를 보여주기 위한 것이다. 이름은 유지하되 세부 타입(참조/소유, 에러 타입)은 컴파일러에 맞게 조정해도 된다.

---

## 1. Phase 1 확정 범위

| 영역 | 요구사항 ID |
| :--- | :--- |
| 목록/그룹핑 | FR-L01~L08, FR-L10 |
| 요약 바 | FR-O01 |
| 제어 | FR-C01~C06, FR-C08 |
| 로그 | FR-G01~G06, FR-G09, FR-G10 |
| 리소스 | FR-M01~M04 |
| 셸 | FR-E01~E04 |
| 상세 | FR-I01~I05 |
| 이력/알림 | FR-H01, FR-H02 |
| 다국어/설정 | FR-S01~S06 |
| 입력 | FR-U01~U06, FR-U08 |
| 비기능 | NFR-01~NFR-12 |

Phase 1에서 **제외**: FR-L09, FR-C07(Kill 제외 나머지), FR-G07, FR-G08, FR-E05, FR-U07, FR-U09, FR-P01~P04 및 부록 A의 P2/P3 항목.

---

## 2. 아키텍처 개요

### 2.1 구조 원칙
1. **단방향 데이터 흐름 (Elm 아키텍처 방식)**
   `입력/외부 이벤트 → Msg → update(state, msg) → Vec<Effect> → Effect 실행기 → (비동기 작업) → Msg …`
   - `AppState`는 **메인 태스크 하나만 소유**한다. `Mutex`로 감싸지 않는다. 단, 2.3의 `StatsStore`는 예외다.
   - `update`는 **I/O가 없는 순수 함수**다. Docker나 터미널 없이 단위 테스트할 수 있어야 한다 (NFR-10).
2. **Docker 접근은 trait 뒤로 숨긴다.** 상위 계층은 bollard 타입을 직접 쓰지 않는다. 변환은 `docker/convert.rs`에서만 한다.
3. **프로젝트 단위 작업은 Compose CLI, 컨테이너 단위 작업은 Engine API** (분석서 5.1 문제 3).
4. **키보드와 마우스 입력은 모두 `Action`으로 바꾼 뒤 같은 경로로 처리한다** (분석서 5.8).

### 2.2 구성도

```
 ┌──────────────── std::thread ────────────────┐
 │ InputThread                                 │  crossterm::event::poll/read
 │  (Pause/Resume 확인 응답)                    │──── Msg::Input(Event) ─────────┐
 └─────────────────────────────────────────────┘                                │
                                                                                 ▼
 ┌──────────────────────────── tokio 메인 태스크 ──────────────────────────────────────┐
 │  App 루프: select! { input_rx, msg_rx, render_tick, signal }                       │
 │    ├─ keymap / mouse(hit-test) → Action                                            │
 │    ├─ update(&mut AppState, Msg) → Vec<Effect>                                     │
 │    ├─ EffectExecutor: Effect → worker 명령 / tokio::spawn / 셸 suspend              │
 │    └─ dirty이면 draw(frame, &AppState, &mut HitMap)  (최대 30fps)                   │
 └───────▲───────────────▲──────────────▲──────────────▲──────────────▲───────────────┘
         │Msg            │Msg           │Msg           │Msg           │ read(최신값)
 ┌───────┴──────┐ ┌──────┴──────┐ ┌─────┴──────┐ ┌─────┴───────┐ ┌────┴─────────────┐
 │ Inventory    │ │ LogWorker   │ │ JobRunner  │ │ DetailFetch │ │ StatsStore       │
 │ list+events  │ │ (세션 1개)   │ │ compose CLI│ │ inspect/top │ │ Arc<Mutex<..>>   │
 │ +주기 재조회  │ │             │ │ engine ops │ │ yaml 읽기    │ │  ▲               │
 └──────┬───────┘ └─────────────┘ └────────────┘ └─────────────┘ │  │ write          │
        │ RunningSet                                              │ StatsSupervisor  │
        └──────────────────────────────────────────────────────▶│ (컨테이너별 스트림)│
                                                                  └──────────────────┘
```

### 2.3 채널과 공유 상태

| 이름 | 종류 | 방향 | 이유 |
| :--- | :--- | :--- | :--- |
| `input_rx` | `tokio::sync::mpsc::channel::<Msg>(256)` | InputThread → App | 입력 스레드는 `blocking_send`를 쓴다 |
| `msg_tx/msg_rx` | `tokio::sync::mpsc::channel::<Msg>(4096)` | 모든 worker → App | 꽉 차면 보내는 쪽이 대기한다(backpressure). 셸 실행 중에는 App이 메시지를 받지 않으므로 worker가 잠시 멈추며, 정상 동작이다 |
| worker 명령 채널 | `tokio::sync::mpsc::unbounded_channel` | App → worker | App이 worker 쪽 사정으로 블록되지 않게 한다. 사용자 조작 빈도라서 무한 증가 위험이 낮다 |
| `StatsStore` | `Arc<std::sync::Mutex<StatsStore>>` + `AtomicU64 version` | StatsSupervisor 쓰기 / App 읽기 | stats는 컨테이너 수 × 1Hz로 오므로 메시지로 보내면 셸 실행 중에 쌓인다. 최신값 덮어쓰기 방식이 맞다 (R3) |

**반드시**: Mutex 잠금은 짧게 유지한다. 잠근 상태로 await하지 않는다. 렌더링 때는 필요한 값만 복사한다.

### 2.4 런타임
- `#[tokio::main(flavor = "multi_thread", worker_threads = 2)]`. 이 앱은 I/O 위주라 스레드 2개면 충분하다.
- 신호 처리: `tokio::signal::unix`로 SIGTERM과 SIGHUP을 받아 정상 종료 경로로 보낸다 (NFR-06). raw mode에서 Ctrl+C는 키 이벤트로 들어온다 (3.7절).

---

## 3. 크레이트 구성

### 3.1 의존성 (2026-12-14 crates.io 기준 확인)

| 크레이트 | 버전 | features | 용도 |
| :--- | :--- | :--- | :--- |
| `ratatui` | `0.30` | 기본 | TUI. **crossterm은 `ratatui::crossterm` 재노출을 사용한다** (버전 불일치 방지). `crossterm`을 직접 의존성에 넣지 않는다 |
| `bollard` | `0.22` | 기본 (`http`, `pipe`) | Engine API. 기본 API 버전이 1.57로 대상 엔진과 같다 |
| `tokio` | `1` | `rt-multi-thread, macros, sync, time, process, signal, fs, io-util` | 비동기 런타임 |
| `futures` | `0.3` | 기본 | `Stream`, `StreamExt`, `BoxStream` |
| `ansi-to-tui` | `9` | 기본 | 로그 ANSI SGR → ratatui `Text` (ratatui-core 0.1 공유 확인) |
| `serde` | `1` | `derive` | 설정 직렬화 |
| `serde_json` | `1` | 기본 | Docker 컨텍스트 메타데이터(`config.json`, `meta.json`) 파싱 |
| `regex` | `1` | 기본 | 로그 검색의 re: 정규식 |
| `toml` | `1` | 기본 | 설정 파일 |
| `directories` | `6` | – | XDG 경로 |
| `clap` | `4` | `derive` | CLI |
| `chrono` | `0.4` | `clock` | 시각 표시, 로그 타임스탬프 파싱 |
| `unicode-width` | `0.2` | – | 표시 폭 계산 (NFR-12) |
| `thiserror` | `2` | – | 모듈별 에러 타입 |
| `anyhow` | `1` | – | `main` 최상위 에러 처리에만 사용 |
| `tracing` | `0.1` | – | 디버그 로그 |
| `tracing-subscriber` | `0.3` | `env-filter, fmt` | |
| `tracing-appender` | `0.2` | – | 파일 로그 (논블로킹) |
| dev: `insta` | `1` | – | UI 스냅샷 테스트 |
| dev: `tempfile` | `3` | – | 설정 저장 테스트 |

- `Cargo.toml`: `edition = "2024"`. `[profile.release]`에 `lto = "thin"`, `codegen-units = 1`, `strip = true`를 설정한다.
- 새 의존성을 추가할 때는 이 표에 사유를 적는다. **`async-trait`은 쓰지 않는다** (5.1절의 제네릭 방식).

### 3.2 디렉터리 / 모듈 구조

```
Cargo.toml
src/
├── main.rs              # 진입점: CLI 파싱 → 로깅 → 설정 → 터미널 가드 → App::run
├── cli.rs               # clap 정의 (8.1절)
├── config.rs            # Config 구조체, 로드/검증/원자적 저장 (8절)
├── terminal.rs          # TerminalGuard, panic hook, suspend/resume 헬퍼 (7절)
├── app/
│   ├── mod.rs           # App 런타임 루프 (select!), EffectExecutor
│   ├── state.rs         # AppState 및 하위 상태 (4.3절)
│   ├── msg.rs           # Msg enum
│   ├── action.rs        # Action enum (사용자 의도)
│   ├── effect.rs        # Effect enum
│   ├── update.rs        # update(): Msg → 상태 변경 + Effect
│   └── tree.rs          # 프로젝트/컨테이너 트리 평탄화, 선택, 필터, 정렬
├── input/
│   ├── mod.rs           # InputThread (Pause/Resume 확인 응답)
│   ├── keymap.rs        # (InputContext, KeyEvent) → Option<Action>
│   └── mouse.rs         # (HitMap, MouseEvent) → Option<Action>, 더블클릭 판정
├── docker/
│   ├── mod.rs           # DockerApi trait, DockerError
│   ├── client.rs        # BollardDocker: DockerApi 구현, 연결/협상
│   ├── model.rs         # 도메인 모델 (4.1절)
│   ├── convert.rs       # bollard 타입 → 도메인 모델
│   ├── group.rs         # 컨테이너 → 프로젝트 그룹핑 (순수 함수)
│   ├── inventory.rs     # Inventory worker
│   ├── stats.rs         # StatsSupervisor, StatsStore, CPU/메모리 계산 (순수 함수)
│   └── logs.rs          # LogWorker, LineAssembler
├── compose.rs           # ComposeCommand 빌더, JobRunner의 CLI 실행부
├── jobs.rs              # JobRunner: 작업 잠금, compose/engine 작업 실행, 출력 수집
├── detail.rs            # DetailFetcher: inspect, top, YAML 파일 읽기
├── shell.rs             # docker exec -it 실행 (TUI suspend 연계)
├── logbuf.rs            # LogBuffer(링 버퍼), 검색 인덱스
├── text.rs              # ANSI 정리, 폭 기반 자르기, 바이트/시간 포맷
├── history.rs           # 작업 이력/알림 기록
├── i18n/
│   ├── mod.rs           # Lang, Key enum(define_keys! 매크로), tr(), trf()
│   ├── en.rs            # 영어 (모든 키 필수, match로 빠짐없이 처리)
│   └── ko.rs            # 한국어 (Option 반환, 없으면 en으로 대체)
└── ui/
    ├── mod.rs           # draw(): 최상위 레이아웃, 크기 부족 안내
    ├── layout.rs        # 화면 크기별 레이아웃 계산
    ├── hitmap.rs        # HitMap, HitTarget
    ├── theme.rs         # 색상/기호, NO_COLOR 처리
    ├── summary.rs       # 상단 요약 바
    ├── list.rs          # 프로젝트/컨테이너 트리 목록
    ├── footer.rs        # 하단 단축키 안내줄 (클릭 가능)
    ├── statusline.rs    # 토스트/연결 상태
    ├── detail/
    │   ├── mod.rs       # 탭 헤더 + 탭 분기
    │   ├── info.rs      # 컨테이너/프로젝트 정보
    │   ├── logs.rs      # 로그 뷰
    │   ├── stats.rs     # sparkline, 수치
    │   ├── procs.rs     # 프로세스 목록
    │   └── yaml.rs      # compose YAML
    └── modal/
        ├── mod.rs       # 모달 스택 렌더링
        ├── confirm.rs
        ├── help.rs
        ├── settings.rs
        ├── history.rs
        ├── jobs.rs
        └── save_log.rs
tests/
├── fixtures/            # stats JSON, compose 테스트 스택 등
└── docker_it.rs         # 실제 Docker 통합 테스트 (#[ignore])
```

---

## 4. 데이터 모델

### 4.1 도메인 모델 (`docker/model.rs`)

```rust
pub type ContainerId = String;            // 전체 64자 ID

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContainerState { Running, Restarting, Paused, Created, Removing, Exited, Dead, Unknown }
// 정렬 순서는 "상태 정렬"에서 그대로 쓴다 (Running이 먼저)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health { None, Starting, Healthy, Unhealthy }

#[derive(Clone, Debug, PartialEq)]
pub struct PortMapping { pub ip: Option<String>, pub private: u16, pub public: Option<u16>, pub proto: String }

#[derive(Clone, Debug, PartialEq)]
pub struct ComposeMeta {
    pub project: String,                  // com.docker.compose.project
    pub service: String,                  // com.docker.compose.service
    pub working_dir: Option<PathBuf>,     // ...project.working_dir
    pub config_files: Vec<PathBuf>,       // ...project.config_files (쉼표로 분리, 앞뒤 공백 제거)
    pub container_number: Option<u32>,   // ...container-number
    pub oneoff: bool,                     // ...oneoff == "True"
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContainerInfo {
    pub id: ContainerId,
    pub name: String,                     // names[0]에서 앞의 '/' 제거
    pub image: String,
    pub state: ContainerState,
    pub status_text: String,              // "Up 2 hours (healthy)" 원문 — 번역하지 않음 (FR-S05)
    pub health: Health,
    pub created: i64,                     // unix 초
    pub ports: Vec<PortMapping>,          // (public, private) 기준 정렬, 중복(IPv4/IPv6) 제거
    pub compose: Option<ComposeMeta>,
    pub tty: Option<bool>,                // 목록 조회로는 알 수 없음 → 로그를 열 때 inspect로 채움
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProjectKey { Compose(String), Standalone }   // Ord: Compose(이름순) < Standalone(맨 끝)

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectInfo {
    pub key: ProjectKey,
    pub working_dir: Option<PathBuf>,
    pub config_files: Vec<PathBuf>,
    pub containers: Vec<ContainerId>,     // 정렬된 순서
    pub files_ok: bool,                   // working_dir과 config_files가 모두 존재
    pub ghost: bool,                      // FR-L10: 컨테이너 0개, 세션 중 down됨
}

pub struct EngineInfo { pub version: String, pub api_version: String, pub ncpu: u32, pub mem_total: u64 }

pub struct ContainerDetail {              // inspect 결과 (FR-I01)
    pub id: ContainerId, pub name: String, pub image: String,
    pub created: String, pub started_at: Option<String>, pub finished_at: Option<String>,
    pub restart_policy: String, pub restart_count: i64,
    pub entrypoint: Vec<String>, pub cmd: Vec<String>, pub working_dir: String, pub user: String,
    pub env: Vec<(String, String)>,       // "K=V"를 첫 '='에서 분리
    pub mounts: Vec<MountInfo>,           // type, source, destination, mode, rw
    pub networks: Vec<NetInfo>,           // name, ip, gateway, mac, aliases
    pub ports: Vec<PortMapping>,
    pub labels: Vec<(String, String)>,    // 키 기준 정렬
    pub tty: bool,
    pub exit_code: Option<i64>, pub oom_killed: bool,
}

pub struct ProcessTable { pub titles: Vec<String>, pub rows: Vec<Vec<String>> }  // FR-I05

pub enum DockerEvent {                    // events 스트림을 정제한 결과
    ContainerChanged { id: ContainerId, action: String },          // 목록 재조회 계기
    ContainerDied { id: ContainerId, name: String, exit_code: Option<i64> },
    ContainerOom { id: ContainerId, name: String },
    HealthChanged { id: ContainerId, name: String, health: Health },
}
```

**그룹핑 규칙 (`docker/group.rs`, 순수 함수)**

```rust
pub fn group(containers: &[ContainerInfo], ghosts: &[ProjectInfo], fs: &dyn PathCheck) -> Vec<ProjectInfo>
```
1. `compose`가 `Some`인 컨테이너는 `ProjectKey::Compose(project)`로, 그 외는 `Standalone`으로 묶는다.
2. 프로젝트의 `working_dir`/`config_files`는 **`oneoff == false`인 컨테이너 중 `created`가 가장 최근인 컨테이너**의 라벨을 쓴다. oneoff 컨테이너만 있으면 그중 가장 최근 것을 쓴다.
3. `files_ok`: `working_dir`이 존재하고, `config_files`가 비어 있지 않으면 모든 파일이 존재해야 한다. 파일 검사는 테스트를 위해 `PathCheck` trait으로 주입한다.
4. 컨테이너 정렬: `service` → `container_number` → `name`. Standalone은 `name`순.
5. `ghosts` 중 같은 키의 실제 프로젝트가 없는 항목만 결과에 넣는다 (컨테이너 0개, `ghost = true`).
6. 컨테이너가 없는 Standalone 그룹은 만들지 않는다.

**ghost 생성 규칙 (FR-L10)**: 재조회 결과에서 Compose 프로젝트가 사라졌고, 직전 상태에서 `working_dir`이 `Some`이었다면 그 `ProjectInfo`를 `ghost = true`, `containers = []`로 바꿔 `AppState.ghosts`에 넣는다. 같은 키의 프로젝트가 다시 나타나면 ghost에서 지운다. 메모리에만 두며 저장하지 않는다.

### 4.2 Stats 모델 (`docker/stats.rs`)

```rust
pub struct RawStats {                     // convert.rs가 ContainerStatsResponse에서 추출
    pub cpu_total: u64, pub precpu_total: u64,
    pub system: Option<u64>, pub presystem: Option<u64>,
    pub online_cpus: Option<u32>,
    pub mem_usage: Option<u64>, pub mem_limit: Option<u64>,
    pub mem_inactive_file: Option<u64>,       // stats["inactive_file"] (cgroup v2)
    pub mem_total_inactive_file: Option<u64>, // stats["total_inactive_file"] (cgroup v1)
    pub net_rx: u64, pub net_tx: u64,          // 모든 인터페이스 합
    pub blk_read: u64, pub blk_write: u64,     // io_service_bytes_recursive의 op "read"/"write" 합 (대소문자 무시)
    pub pids: Option<u64>,
}

pub struct StatsSample { pub cpu_pct: f64, pub mem_used: u64, pub mem_limit: u64, pub mem_pct: f64,
                         pub net_rx: u64, pub net_tx: u64, pub blk_read: u64, pub blk_write: u64, pub pids: Option<u64> }

pub fn compute(raw: &RawStats, host_ncpu: u32) -> StatsSample
```
- **CPU% (`docker stats`와 같은 공식)**
  - `cpu_delta = cpu_total - precpu_total`, `sys_delta = system - presystem`. 음수가 되면 0으로 처리한다 (saturating).
  - `ncpu = online_cpus.unwrap_or(host_ncpu)`
  - `sys_delta > 0 && cpu_delta > 0`이면 `cpu_delta / sys_delta * ncpu * 100`, 아니면 `0.0`
  - 첫 샘플(`presystem`이 `None`이거나 0)은 `0.0`으로 계산하되 **sparkline 기록에는 넣지 않는다**.
- **메모리**
  - `total_inactive_file`이 있고 `usage`보다 작으면 `usage - total_inactive_file`
  - 아니고 `inactive_file`이 있고 `usage`보다 작으면 `usage - inactive_file`
  - 둘 다 아니면 `usage`
  - `mem_pct = used / limit * 100` (`limit == 0`이면 0)

```rust
pub struct StatsHistory { pub latest: StatsSample, pub cpu: VecDeque<f64>, pub mem: VecDeque<u64> } // 최대 120개 (2분)
pub struct StatsStore { pub by_id: HashMap<ContainerId, StatsHistory>, pub version: u64 }
```
App은 렌더 틱마다 `version`을 비교해서, 바뀌었으면 화면을 다시 그린다(dirty 표시).

### 4.3 애플리케이션 상태 (`app/state.rs`)

```rust
pub struct AppState {
    pub config: Config,                     // 현재 적용된 설정 (CLI 덮어쓰기 포함)
    pub lang: Lang,
    pub conn: ConnState,
    pub engine: Option<EngineInfo>,
    pub cli: CliAvailability,               // docker CLI / compose 버전 확인 결과
    pub containers: HashMap<ContainerId, ContainerInfo>,
    pub projects: Vec<ProjectInfo>,         // group() 결과
    pub ghosts: Vec<ProjectInfo>,
    pub tree: TreeState,                    // 펼침 상태, 선택, 필터, 정렬, 스크롤
    pub focus: Focus,                       // List | Detail
    pub detail: DetailState,                // 활성 탭, 확대(zoom), 탭별 상태
    pub logs: Option<LogViewState>,         // 현재 로그 세션 (하나만)
    pub jobs: JobsState,                    // 실행 중/완료 작업, 대상별 잠금
    pub expected_stops: HashMap<ContainerId, Instant>,  // FR-H02 알림 제외용 (60초 유지)
    pub history: History,                   // FR-H01
    pub unseen_alerts: u32,                 // 요약 바 배지
    pub toast: Option<Toast>,
    pub modals: Vec<Modal>,                 // 스택. 마지막 항목이 최상단
    pub input_mode: InputMode,              // Normal | FilterInput | SearchInput (텍스트 입력 중)
    pub mouse_enabled: bool,                // 실제 마우스 캡처 상태
    pub term_size: (u16, u16),
    pub dirty: bool,
    pub quitting: bool,
}

pub enum ConnState { Connecting, Connected, Disconnected { error: String, retry_at: Instant } }
pub struct CliAvailability { pub docker: bool, pub compose_version: Option<String>, pub checked: bool }

pub enum TreeSel { Project(ProjectKey), Container(ContainerId) }
pub struct TreeState {
    pub expanded: HashSet<ProjectKey>,      // 처음 보는 프로젝트는 펼친 상태로 추가
    pub selected: Option<TreeSel>,          // 인덱스가 아닌 "정체성"으로 보관
    pub filter: String,
    pub sort: SortKey,                      // Name | Status | Cpu | Mem
    pub offset: usize,                      // 화면 스크롤
}
pub enum Focus { List, Detail }
pub enum DetailTab { Info, Logs, Stats, Procs, Yaml }
// 컨테이너 선택 시: Info, Logs, Stats, Procs / 프로젝트 선택 시: Info, Stats, Yaml
// 선택이 바뀌어 현재 탭이 없는 탭이 되면 Info로 돌아간다

pub enum Modal {
    Confirm(ConfirmState),  // 제목, 본문, 버튼, 확정 시 실행할 Action, 기본 버튼
    Help { scroll: usize },
    Settings(SettingsState),
    History { scroll: usize },
    Jobs(JobsViewState),     // 작업 목록 + 선택한 작업의 출력
    SaveLog(SaveLogState),
}
```

**선택 유지 규칙**: 재조회 뒤 `selected`가 가리키는 항목이 없으면, 평탄화한 목록에서 직전 인덱스 위치(범위를 넘으면 마지막)를 선택한다. 컨테이너가 사라졌는데 같은 프로젝트가 남아 있으면 그 프로젝트를 선택한다.

---

## 5. Docker 접근 계층

### 5.1 `DockerApi` trait (`docker/mod.rs`)

```rust
pub trait DockerApi: Clone + Send + Sync + 'static {
    fn engine_info(&self) -> impl Future<Output = Result<EngineInfo, DockerError>> + Send;
    fn ping(&self) -> impl Future<Output = Result<(), DockerError>> + Send;
    fn list_containers(&self) -> impl Future<Output = Result<Vec<ContainerInfo>, DockerError>> + Send; // all=true
    fn inspect(&self, id: &str) -> impl Future<Output = Result<ContainerDetail, DockerError>> + Send;
    fn top(&self, id: &str) -> impl Future<Output = Result<ProcessTable, DockerError>> + Send;
    fn start(&self, id: &str) -> impl Future<Output = Result<(), DockerError>> + Send;
    fn stop(&self, id: &str, timeout_secs: Option<i32>) -> impl Future<Output = Result<(), DockerError>> + Send;
    fn restart(&self, id: &str, timeout_secs: Option<i32>) -> impl Future<Output = Result<(), DockerError>> + Send;
    fn kill(&self, id: &str) -> impl Future<Output = Result<(), DockerError>> + Send;   // SIGKILL
    fn events(&self) -> BoxStream<'static, Result<DockerEvent, DockerError>>;            // type=container만
    fn stats(&self, id: &str) -> BoxStream<'static, Result<RawStats, DockerError>>;     // stream=true
    fn logs(&self, id: &str, req: LogRequest) -> BoxStream<'static, Result<LogChunk, DockerError>>;
}
pub struct LogRequest { pub follow: bool, pub tail: Option<u32>, pub since_unix: Option<i64>, pub timestamps: bool }
pub enum LogStream { Stdout, Stderr, Console }    // Console = TTY 컨테이너 (구분 없음)
pub struct LogChunk { pub stream: LogStream, pub bytes: bytes::Bytes }
```
- worker는 `D: DockerApi`로 제네릭하게 만든다. 테스트에서는 `FakeDocker`(채널로 응답을 주입)를 쓴다.
- `'static` 스트림을 만들 때는 `bollard::Docker`가 `Clone`(내부 Arc)인 점을 이용한다. 클라이언트를 복제해 `async move` 블록이나 `futures::stream::unfold`로 옮긴 뒤 `.boxed()` 한다.
- bollard 0.22는 `bollard::query_parameters::*OptionsBuilder`를 쓴다 (예: `ListContainersOptionsBuilder::default().all(true).build()`).

### 5.2 연결과 버전 협상 (`docker/client.rs`)

```rust
pub async fn connect(socket_override: Option<&Path>) -> Result<BollardDocker, StartupError>
```
1. 소켓 경로를 다음 순서로 정한다.
   1. `--socket`
   2. `DOCKER_HOST`가 `unix://`로 시작하면 그 경로
   3. `DOCKER_HOST`가 다른 스킴(`tcp://`, `ssh://` 등)이면 → `StartupError::UnsupportedHost` (Q3)
   4. 활성 Docker 컨텍스트(`DOCKER_CONTEXT` 또는 `$DOCKER_CONFIG/config.json`의 `currentContext` → `contexts/meta/*/meta.json`)가 `default`가 아니면 그 컨텍스트의 `unix://` 소켓
   5. 그 외에는 `/var/run/docker.sock` 및 사용자 런타임 후보(`~/.docker/run/docker.sock`, `~/.orbstack/run/docker.sock`, `~/.colima/default/docker.sock`, `~/.rd/docker.sock`, `~/.docker/desktop/docker.sock`)를 순서대로 탐색하며, 폴백으로 선택된 소켓은 `docker compose`와 `docker exec`에도 `DOCKER_HOST`로 전달한다
2. `Docker::connect_with_unix(path, 120, bollard::API_DEFAULT_VERSION)` 다음에 `.negotiate_version().await`
   - 타임아웃 120초는 응답 헤더를 받을 때까지만 적용된다. bollard 0.22는 요청 future에만 `tokio::time::timeout`을 건다. 따라서 로그/stats/events 스트림 본문은 끊기지 않는다. **M1 통합 테스트에서 3분 넘게 follow하여 확인한다.**
3. `ping` → `engine_info` (`version` + `info`의 `NCPU`, `MemTotal`)
4. 에러를 다음 사용자 메시지로 바꾼다. TUI 진입 **전**이므로 stderr에 출력하고 종료 코드 1로 끝낸다.

| 원인 | 판별 | 메시지(요지) |
| :--- | :--- | :--- |
| 소켓 없음 | `io::ErrorKind::NotFound` | Docker 소켓 `<path>`가 없음. Docker 데몬이 실행 중인지 확인 |
| 권한 없음 | `PermissionDenied` | `<path>` 접근 권한 없음. `sudo usermod -aG docker $USER` 후 재로그인 |
| 원격 호스트 | 1단계의 3번 | 원격 Docker 호스트는 지원하지 않음 |
| 그 외 | – | 원문 에러 + `--log-level debug` 안내 |

시작 메시지는 `--lang` 또는 설정 파일의 언어를 따른다 (설정 로드가 연결보다 먼저다).

### 5.3 Inventory worker (`docker/inventory.rs`)

```rust
pub enum InventoryCmd { Refresh }   // 사용자 작업이 끝난 뒤 즉시 재조회
```
동작:
1. 시작하면 `list_containers` → `Msg::Inventory(Vec<ContainerInfo>)`
2. `events()`를 구독한다. 이벤트별 처리:
   - `exec_` 로 시작하는 action은 **무시**한다. 셸 진입이나 top 조회 때 발생하는 잡음이다.
   - `ContainerDied` / `ContainerOom` / `HealthChanged`는 `Msg::Docker(DockerEvent)`로 App에 그대로 보낸다 (알림용).
   - 모든 컨테이너 이벤트는 **200ms 디바운스** 뒤 재조회를 한 번 트리거한다 (분석서 FR-L06).
3. `config.refresh.resync_interval_secs`마다 주기 재조회를 한다 (기본 10초).
4. 이벤트 스트림이 에러를 내거나 끝나면 `Msg::Conn(Disconnected)`를 보낸다. 백오프는 1, 2, 4, 8, 16, 30초(최대 30초 반복)로 `ping`한다. 성공하면 `Msg::Conn(Connected)` → 재조회 → 재구독한다.
5. 재조회가 끝날 때마다 **실행 중인 컨테이너 ID 집합**을 StatsSupervisor에 보낸다.

events → `DockerEvent` 변환 (convert.rs):
- `die` → `ContainerDied`. `exit_code`는 `actor.attributes["exitCode"]`, 이름은 `["name"]`
- `oom` → `ContainerOom`
- `health_status: healthy|unhealthy|starting` → `HealthChanged`. action 문자열은 `"health_status: unhealthy"` 형태다
- 나머지 → `ContainerChanged`

### 5.4 StatsSupervisor (`docker/stats.rs`)
- 입력: `RunningSet(HashSet<ContainerId>)`, `SetEnabled(bool)` (설정 `stats_enabled`)
- 집합에 새로 생긴 ID마다 태스크를 하나씩 `tokio::spawn`한다. 각 태스크는 `stats(id)` 스트림을 읽으며 `compute()` → `StatsStore` 갱신 → `version += 1` 을 반복한다.
- 집합에서 빠진 ID는 `JoinHandle::abort()` 하고 store에서 지운다.
- 실행 중인데 스트림이 끝나면 2초 뒤 한 번 재시도한다. 다시 실패하면 다음 `RunningSet`이 올 때까지 기다린다.
- `stats_enabled = false`면 모든 태스크를 abort하고 store를 비운다. UI는 CPU/MEM 칸에 `-`를 표시한다.

### 5.5 LogWorker (`docker/logs.rs`)

```rust
pub enum LogCmd {
    Open { session: u64, id: ContainerId, tail: u32, since_unix: Option<i64> },
    Close,
}
pub enum LogMsg {
    Lines { session: u64, lines: Vec<LogLine> },
    Ended { session: u64, error: Option<String> },
}
```
- 동시에 열리는 세션은 **하나뿐**이다. `Open`이 오면 이전 스트림 태스크를 abort하고 새로 시작한다.
- `session`은 App이 매번 증가시키는 번호다. App은 현재 세션 번호와 다른 메시지를 **버린다** (abort 직전에 보내진 묵은 배치를 막는다).
- 요청: `follow=true, stdout+stderr, timestamps=true(항상), tail, since`. 타임스탬프는 항상 받고, 표시 여부는 UI 토글로만 정한다.
- **LineAssembler** (`LogStream` 종류별로 따로 둔다):
  - 청크를 누적해서 `\n`으로 자른다. 줄 끝의 `\r`은 제거한다.
  - 한 줄 안에 `\r`이 있으면 마지막 `\r` 뒤 구간만 남긴다 (진행 표시줄 처리).
  - 남은 조각은 다음 청크와 합친다. 스트림이 끝날 때 남은 조각도 한 줄로 내보낸다.
  - 바이트는 `String::from_utf8_lossy`로 변환한다.
  - 한 줄은 최대 **16 KiB**다. 넘으면 잘라서 끝에 `…`를 붙인다.
- 줄 파싱: 첫 공백 앞을 RFC3339 타임스탬프로 파싱한다 (`chrono::DateTime::parse_from_rfc3339`). 실패하면 `ts = None`이고 원문 전체를 본문으로 쓴다.
- 배치: 50ms마다 또는 500줄이 쌓이면 `LogMsg::Lines`로 보낸다.
- 스트림이 끝나면(컨테이너 중지 등) `Ended`를 보낸다.

```rust
pub struct LogLine {
    pub seq: u64,                      // App이 LogBuffer에 넣을 때 매기는 절대 번호
    pub ts: Option<DateTime<Utc>>,
    pub stream: LogStream,
    pub styled: String,                // SGR 이스케이프만 남긴 본문 (ANSI 렌더용)
    pub plain: String,                 // 모든 이스케이프를 제거한 본문 (검색·저장·하이라이트용)
}
```
- `text::sanitize_ansi(input) -> (styled, plain)`
  - CSI `ESC [ … m`(SGR)은 styled에만 남긴다.
  - 다른 CSI/OSC/단일 ESC 시퀀스와 제어문자(`\t` 제외)는 둘 다에서 제거한다.
  - `\t`는 공백 4칸으로 바꾼다.

**자동 재연결**: 로그 세션이 `Ended` 상태일 때, 재조회 결과에서 그 컨테이너가 다시 `Running`이면 App이 `Open`을 다시 보낸다.
- 이때 `tail=0`, `since_unix = 마지막 줄 ts의 초 단위`로 요청한다.
- 받은 줄 중 `ts <= 마지막 ts`인 것은 버린다 (초 단위 since 때문에 생기는 중복 제거).
- 재연결 지점에 구분선 줄 `── restarted ──`(i18n 키 `log.reconnected`)을 하나 넣는다.

### 5.6 DetailFetcher (`detail.rs`)

| 요청 | 동작 | 응답 Msg |
| :--- | :--- | :--- |
| `Inspect(id)` | `inspect` | `DetailMsg::Inspect(id, Result<Box<ContainerDetail>>)` |
| `Top(id)` | `top` (ps_args 없음) | `DetailMsg::Top(id, Result<ProcessTable>)` |
| `Yaml(ProjectKey, files)` | `tokio::fs::read`로 파일을 각각 읽음 (파일당 최대 1 MiB, 넘으면 잘라서 안내 줄 추가) | `DetailMsg::Yaml(key, Vec<(PathBuf, Result<String>)>)` |

- Inspect는 다음 경우에 요청한다: Info 탭이 열릴 때, 선택이 바뀔 때(150ms 디바운스), 해당 컨테이너의 이벤트로 재조회될 때.
- Top은 Procs 탭이 보이는 동안 **2초마다** 요청한다. App의 1초 틱에서 경과 시간을 확인한다.
- 응답이 왔을 때 선택이 이미 바뀌었으면 결과를 캐시에만 넣는다 (`HashMap<ContainerId, ContainerDetail>`, 최근 20개 LRU).
- 프로젝트 Info 탭(FR-I02)은 Docker 조회가 필요 없다. 상태에 있는 정보로 그린다.

### 5.7 JobRunner (`jobs.rs`, `compose.rs`)

```rust
pub enum JobKind {
    Engine { op: EngineOp, id: ContainerId, name: String },          // Start | Stop | Restart | Kill
    Compose { op: ComposeOp, project: String, working_dir: PathBuf, files: Vec<PathBuf> }, // Start|Stop|Restart|Up|Down|Pull
}
pub enum JobStatus { Running, Succeeded, Failed { code: Option<i32>, message: String }, Cancelled }
pub struct Job {
    pub id: u64, pub kind: JobKind, pub target: JobTarget,          // JobTarget = Container(id) | Project(name)
    pub started: DateTime<Local>, pub finished: Option<DateTime<Local>>,
    pub status: JobStatus, pub output: VecDeque<JobLine>,           // 작업당 최대 5,000줄
}
pub enum JobMsg { Output { job: u64, line: String, is_err: bool }, Finished { job: u64, status: JobStatus } }
```

**잠금 규칙 (`JobsState`, App 쪽에서 판정)**
- 같은 `JobTarget`에 `Running`인 작업이 있으면 새 요청을 거부하고 토스트 `job.busy`를 띄운다.
- 컨테이너 작업 요청 시, 그 컨테이너가 속한 프로젝트에 실행 중인 작업이 있어도 거부한다 (반대 방향도 같다).
- `JobsState.jobs`는 최근 50개를 유지하고, 오래된 **완료** 작업부터 지운다.

**Compose 명령 구성 (`compose.rs`, 순수 함수로 테스트)**

```
docker compose --ansi never --progress plain
    -p <project>
    --project-directory <working_dir>
    [-f <file1> -f <file2> …]        # config_files가 비어 있으면 생략 (compose가 자동 탐색)
    <subcommand…>
```

| ComposeOp | subcommand |
| :--- | :--- |
| Start | `start` |
| Stop | `stop` |
| Restart | `restart` |
| Up | `up -d` |
| Down | `down` (볼륨 삭제 `-v`는 **쓰지 않는다**) |
| Pull | `pull` |

- 실행: `tokio::process::Command`
  - `current_dir(working_dir)`, `stdin(null)`, `stdout/stderr(piped)`, `kill_on_drop(true)`
  - 환경변수는 부모 것을 상속한다. `--socket`을 지정했으면 `DOCKER_HOST=unix://<path>`를 추가한다.
- stdout과 stderr를 각각 줄 단위로 읽어 `text::sanitize_ansi`의 plain을 `JobMsg::Output`으로 보낸다. compose는 진행 상황을 stderr로 출력하므로 **stderr 출력만으로 실패로 판단하지 않는다**. 성공/실패는 종료 코드로만 정한다.
- 취소: `JobCmd::Cancel(job)` → `child.start_kill()` → `Cancelled`
- 프로젝트 작업의 사전 조건 (App이 확인한다. 어긋나면 해당 액션을 비활성화하고 사유를 토스트로 표시):
  - `cli.docker && cli.compose_version.is_some()`
  - `ProjectKey::Compose`일 것 (Standalone 불가)
  - `files_ok == true`
  - `ghost` 프로젝트에서는 `Up`만 허용한다

**Engine 작업**
- `stop`/`restart`의 타임아웃은 `None`(Docker 기본 10초)이다. 출력 줄은 없다. 에러는 `Failed { message }`로 처리한다.

**작업 공통 후처리 (App의 `update`)**
- 시작할 때: 대상 컨테이너들을 `expected_stops`에 등록한다 (Stop/Restart/Kill/Down만 해당). 목록 행에 스피너를 표시한다.
- 끝날 때: `InventoryCmd::Refresh`, 이력 기록, 토스트(성공 3초 / 실패 8초)
  - 실패 토스트에는 "`J`: 출력 보기" 안내를 붙인다.
  - `JobsView` 모달이 열려 있지 않으면 실패 작업을 "읽지 않음"으로 표시한다.

### 5.8 CLI 사용 가능 여부 확인
App 시작 직후 백그라운드에서 `docker compose version --short`를 실행한다.
- 성공하면 `compose_version = Some(출력)`, `docker = true`
- `docker` 실행 파일이 없으면(`NotFound`) `docker = false`
- 그 외 실패는 `docker = true`, `compose_version = None`

`docker = false`이면 셸 진입도 비활성화한다.

---

## 6. App 루프와 update 설계

### 6.1 메인 루프 (`app/mod.rs`)

```rust
loop {
    tokio::select! {
        Some(msg) = input_rx.recv()  => self.dispatch(msg),
        Some(msg) = msg_rx.recv()    => self.dispatch(msg),
        _ = render_tick.tick()       => self.on_render_tick(),    // 33ms
        _ = sec_tick.tick()          => self.dispatch(Msg::Tick), // 1초: 토스트 만료, top 주기, 재연결 카운트다운
        _ = signals.recv()           => self.dispatch(Msg::Quit { force: true }),
    }
    if self.state.quitting { break; }
}
```
- `dispatch(msg)`: `let effects = update(&mut state, msg); for e in effects { self.execute(e).await }`
- `on_render_tick`: StatsStore `version`이 바뀌었으면 dirty로 표시한다. dirty일 때만 `terminal.draw()`를 한다.
- 한 번에 몰려온 메시지는 다음 렌더 틱 전까지 모두 처리된다(배치 효과). 따라서 고속 로그가 들어와도 화면은 초당 30회만 그린다 (R4).

### 6.2 Msg / Action / Effect

```rust
pub enum Msg {
    Input(crossterm::event::Event),
    Tick,
    Conn(ConnMsg),                  // Connected(EngineInfo) | Disconnected(String)
    Inventory(Vec<ContainerInfo>),
    Docker(DockerEvent),            // die/oom/health 알림
    Log(LogMsg),
    Job(JobMsg),
    Detail(DetailMsg),
    Cli(CliAvailability),
    LogSaved(Result<PathBuf, String>),
    Quit { force: bool },
}

pub enum Action {   // 키·마우스·푸터 클릭이 모두 여기로 모인다
    // 이동
    Up, Down, PageUp, PageDown, HalfPageUp, HalfPageDown, Top, Bottom, Left, Right,
    Select(TreeSel), Expand, Collapse, ToggleExpand(ProjectKey),
    FocusNext, Focus(Focus), SwitchTab(DetailTab), NextTab, PrevTab, ToggleZoom, OpenLogs,
    // 제어
    Start, Stop, Restart, Kill, ComposeUp, ComposeDown, ComposePull, Shell,
    // 목록
    StartFilter, CycleSort,
    // 로그
    StartSearch, SearchNext, SearchPrev, ToggleFollow, ToggleTimestamps, ToggleWrap, SaveLog, ClearLog,
    // 상세
    ToggleRevealEnv,
    // 모달/전역
    OpenHelp, OpenSettings, OpenHistory, OpenJobs, ToggleMouse, CancelJob,
    DialogButton(usize), DialogNext, DialogPrev, DialogConfirm, DialogCancel,
    SettingsSelect(usize), SettingsChange { index: usize, delta: i8 },
    Back,            // Esc: 입력 취소 → 모달 닫기 → 확대 해제 → 목록으로 포커스, 순서대로
    Quit, ForceQuit,
    // 텍스트 입력 (FilterInput/SearchInput 모드에서만)
    InputChar(char), InputBackspace, InputSubmit, InputCancel,
}

pub enum Effect {
    Inventory(InventoryCmd),
    Stats(StatsCmd),
    Log(LogCmd),
    Detail(DetailReq),
    Job(JobCmd),                        // Run(Job) | Cancel(u64)
    RunShell { id: ContainerId, name: String },
    SaveLog { path: PathBuf, source: SaveSource },   // Buffer(Vec<String>) | Full(ContainerId, timestamps: bool)
    SaveConfig(Config),
    SetMouseCapture(bool),
    Quit,
}
```

### 6.3 주요 Action 처리 규칙 (`update.rs`)

| Action | 사전 조건 | 처리 |
| :--- | :--- | :--- |
| `Start/Stop/Restart` | 컨테이너 선택: 연결됨, 대상 잠금 없음 | Stop/Restart는 확인 모달을 연다. Start는 바로 실행한다 (FR-C04) |
| | 프로젝트 선택: 5.7 사전 조건 | **세 가지 모두** 확인 모달을 연다 (Start도 여러 컨테이너에 영향을 주므로) |
| `Kill` | 컨테이너만, 실행 중일 것 | 확인 모달 (기본 버튼은 Cancel) |
| `ComposeUp/Down/Pull` | 프로젝트만 | 확인 모달. Down은 기본 버튼이 Cancel이고, 본문에 "컨테이너와 네트워크가 삭제된다(볼륨은 유지)"를 명시한다 |
| `Shell` | 컨테이너, `Running`, `cli.docker` | `Effect::RunShell` |
| `OpenLogs` | 컨테이너 | Logs 탭으로 전환, 포커스를 Detail로, 로그 세션 열기 |
| `ToggleMouse` | – | `mouse_enabled` 반전 → `SetMouseCapture`, 설정에 반영 → `SaveConfig` |
| `Quit` | 실행 중인 작업이 있으면 | 확인 모달 ("실행 중 작업 N개, 종료하면 취소됨") |

- 조건에 맞지 않으면 아무 것도 하지 않고, 이유를 토스트로 표시한다 (예: `toast.select_project`, `toast.not_running`, `toast.compose_unavailable`, `toast.files_missing`).
- 확인 모달은 확정 시 실행할 `Action`을 `ConfirmState.on_confirm`에 담는다. 확정하면 그 Action을 **사전 조건 검사 없이 실행하는 내부 함수**를 부른다. 단, 대상 잠금만은 다시 확인한다.

**로그 세션 열고 닫기**
- 열기: Logs 탭이 보이고 선택된 컨테이너가 있으면 세션을 연다. 선택이 바뀌어도 Logs 탭이 보이면 새 컨테이너로 세션을 바꾼다 (150ms 디바운스).
- 닫기: Logs 탭이 보이지 않게 되면 `LogCmd::Close`를 보낸다. 버퍼는 30초 동안 보관해서 같은 컨테이너로 돌아오면 이어 쓴다. 다른 컨테이너를 열면 즉시 버린다.

### 6.4 상태 전이

**연결 (`ConnState`)**

```
Connecting ──(첫 list 성공)──▶ Connected ──(events 끊김/에러)──▶ Disconnected{retry_at}
     ▲                                                              │
     └────────────────────(ping 성공: 재조회+재구독)─────────────────┘
```
`Disconnected`일 때:
- 목록은 마지막 상태를 흐리게(dim) 표시한다.
- 상태줄에 `conn.retrying`과 남은 초를 보여준다.
- 모든 제어 액션은 비활성화한다.

**로그 세션 (`LogViewState.status`)**

```
Loading ──(첫 Lines)──▶ Streaming ──(Ended)──▶ Ended ──(컨테이너 Running 재감지)──▶ Loading(since)
   │                                              │
   └──(Ended, 줄 0개)──▶ Ended(empty)              └──(선택 변경)──▶ 새 세션
```

**작업 (`JobStatus`)**: `Running → Succeeded | Failed | Cancelled` (되돌아가지 않음)

### 6.5 알림 규칙 (FR-H02)

| 이벤트 | 조건 | 결과 |
| :--- | :--- | :--- |
| `ContainerOom` | 항상 | 경고 알림 `alert.oom` |
| `ContainerDied` | `expected_stops`에 없거나 등록 후 60초가 지남 | 경고 알림 `alert.died` (exit code 포함) |
| `HealthChanged(Unhealthy)` | 항상 | 경고 알림 `alert.unhealthy` |
| `HealthChanged(Healthy)` | 직전 상태가 Unhealthy였음 | 정보 알림 `alert.recovered` |

알림은 다음 세 가지를 함께 한다.
- 이력 기록 (`kind = Alert`)
- 토스트 8초
- `unseen_alerts += 1`. History 모달을 열면 0으로 초기화한다.

`restart: always` 컨테이너가 계속 죽었다 살아나며 알림이 넘치는 것을 막기 위해, **같은 컨테이너의 같은 알림은 30초에 한 번만** 토스트로 띄운다. 이력에는 모두 남긴다.

---

## 7. 터미널 관리와 셸 진입

### 7.1 TerminalGuard (`terminal.rs`)

```rust
static TERMINAL_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn enter(mouse: bool) -> io::Result<()>     // raw mode → alternate screen → (마우스 캡처) → 커서 숨김; TERMINAL_ACTIVE=true
pub fn leave() -> io::Result<()>                // 위의 역순. 각 단계의 에러는 무시하고 계속 진행; TERMINAL_ACTIVE=false
pub fn install_panic_hook()                     // 기존 hook 보관 → 새 hook: if TERMINAL_ACTIVE { leave() } → 기존 hook 호출
pub struct TerminalGuard;                       // Drop 시 leave()
```
- `leave()`는 다음을 **항상** 실행한다. 마우스 캡처 해제는 캡처 여부와 상관없이 무조건 한다 (R9).
  - `DisableMouseCapture`
  - `LeaveAlternateScreen`
  - `disable_raw_mode`
  - `cursor::Show`
- 종료 경로는 다음 네 가지이며, 모두 `leave()`를 거친다.
  - 정상 종료 → Guard drop
  - 패닉 → hook
  - SIGTERM/SIGHUP → 정상 종료 경로
  - 시작 중 에러 → TUI 진입 전이므로 해당 없음
- SIGHUP(SSH 끊김)일 때는 터미널 쓰기 에러를 무시한다.

### 7.2 InputThread (`input/mod.rs`) — R2 대응의 핵심

crossterm의 `EventStream`은 내부 스레드가 `poll_internal(None)`로 stdin을 계속 읽는다 (0.29 소스로 확인함). 그래서 셸 실행 중에 입력을 가로챌 수 있다. **`EventStream`은 쓰지 않는다.** 대신 아래의 전용 스레드를 쓴다.

```rust
pub enum InputCtrl { Pause, Resume, Shutdown }
pub struct InputHandle { ctrl: std::sync::mpsc::Sender<InputCtrl>, ack: std::sync::mpsc::Receiver<()>, join: JoinHandle<()> }

// 스레드 본문
let mut paused = false;
loop {
    if paused {
        match ctrl_rx.recv() {
            Ok(InputCtrl::Resume) => {
                while event::poll(Duration::ZERO)? { let _ = event::read(); }  // 묵은 입력 버림
                paused = false; ack_tx.send(())
            }
            Ok(InputCtrl::Shutdown) | Err(_) => break,
            _ => {}
        }
        continue;
    }
    match ctrl_rx.try_recv() {
        Ok(InputCtrl::Pause) => { paused = true; ack_tx.send(()); continue; }
        Ok(InputCtrl::Shutdown) | Err(TryRecvError::Disconnected) => break,
        _ => {}
    }
    if event::poll(Duration::from_millis(50))? {
        let ev = event::read()?;
        if input_tx.blocking_send(Msg::Input(ev)).is_err() { break; }
    }
}
```
- `pause()`: `Pause`를 보내고 `ack`를 **최대 500ms** 기다린다. 응답이 오면, 스레드가 `poll` 밖에서 멈췄으므로 stdin을 읽지 않는다는 것이 보장된다.
- `resume()`: `Resume`을 보내고 `ack`를 기다린다.
- 입력 지연의 상한은 50ms 폴링 주기다. 키 반응 100ms 이내 요구(NFR-03)를 만족한다.

### 7.3 셸 실행 절차 (`shell.rs`, `Effect::RunShell` 실행부)

1. `input.pause()`
2. `terminal::leave()`, 그리고 화면에 안내 한 줄 출력: `[dcm] <name>: exit 로 dcm에 돌아갑니다` (i18n `shell.banner`)
3. 명령 구성:
   ```
   docker exec -it [-e TERM=<$TERM>] <id> sh -c '<script>'
   script = for each c in config.shell.candidates:
              "command -v <c> >/dev/null 2>&1 && exec <c>; "
            + "echo \"dcm: no shell found\" >&2; exit 127"
   ```
   - `-e TERM`은 `config.shell.pass_term == true`이고 `$TERM`이 있을 때만 붙인다.
   - 후보 이름은 `[A-Za-z0-9._/-]+`만 허용한다 (설정 검증에서 거른다). 셸 주입을 막기 위해서다.
   - 컨테이너에 `sh` 자체가 없으면(distroless) docker가 `exec: "sh": executable file not found` 오류와 함께 126/127로 끝난다. 사용자는 이 메시지를 터미널에서 본다 (FR-E04).
4. `std::process::Command`로 stdio를 상속해서 실행하고, `tokio::task::spawn_blocking(move || cmd.status()).await`로 기다린다. 이 동안 메인 루프는 멈추고, worker는 채널이 찰 때까지 계속 돈다.
5. 종료 코드가 0이 아니고 실행 시간이 2초 미만이면, `[dcm] Enter를 누르면 돌아갑니다` (`shell.press_enter`)를 출력하고 stdin에서 한 줄을 읽는다 (cooked mode). 오류 메시지를 읽을 시간을 주기 위해서다.
6. `terminal::enter(mouse_enabled)` → `terminal.clear()` (전체 다시 그리기 강제)
7. `input.resume()`
8. 결과를 `Msg`로 보낸다: 이력 기록(종료 코드), `InventoryCmd::Refresh`

`docker exec` 실행 자체가 실패하면(예: docker 실행 파일 없음) 7.3의 6~7단계를 거친 뒤 에러 토스트를 띄운다.

---

## 8. 설정, CLI, 로깅

### 8.1 CLI (`cli.rs`)

```
dcm [OPTIONS]
  --socket <PATH>        Docker 소켓 경로 (DOCKER_HOST보다 우선)
  --config <PATH>        설정 파일 경로 (기본: $XDG_CONFIG_HOME/dcm/config.toml)
  --lang <en|ko>         이번 실행의 언어 (저장 안 함)
  --no-mouse             이번 실행에서 마우스 끔 (저장 안 함)
  --log-level <LEVEL>    error|warn|info|debug|trace (기본: 환경변수 DCM_LOG, 없으면 info)
  --log-file <PATH>      기본: $XDG_STATE_HOME/dcm/dcm.log
  -V, --version
```
- CLI 덮어쓰기 값은 `AppState.config`에 적용한다. 단, 설정 화면에서 **그 항목을 직접 바꾸기 전까지는** 저장하지 않는다. 구현: 저장할 때는 "파일에서 읽은 원본 + 사용자가 설정 화면에서 바꾼 항목"만 쓴다.
- 디버그용 환경변수 `DCM_DEBUG_PANIC=1`: TUI 진입 2초 뒤 의도적으로 패닉을 일으킨다. 터미널 복구(NFR-06)를 검증하는 데 쓴다.

### 8.2 설정 파일 스키마 (`config.rs`)

```toml
# ~/.config/dcm/config.toml
[general]
language = "en"              # "en" | "ko"
mouse = true

[refresh]
resync_interval_secs = 10    # 허용: 5, 10, 30, 60
stats_enabled = true

[logs]
tail_lines = 500             # 허용: 100, 500, 1000, 5000
buffer_lines = 10000         # 허용: 5000, 10000, 50000
timestamps = false           # 로그 뷰 초기 타임스탬프 표시
wrap = true                  # 로그 뷰 초기 줄바꿈
ansi = "render"              # "render" | "strip"
save_dir = "~/dcm-logs"      # 로그 저장 기본 디렉터리 (~ 확장)

[shell]
candidates = ["bash", "sh"]  # 허용 문자: [A-Za-z0-9._/-]
pass_term = true

[security]
mask_env = true
mask_patterns = ["PASS", "SECRET", "TOKEN", "KEY", "PWD", "CREDENTIAL", "DATABASE_URL", "REDIS_URL", "MONGODB_URI", "CONNECTION_STRING", "DSN", "AUTHORIZATION"]  # 키에 포함되면(대소문자 무시) 마스킹

[ui]
show_oneoff = true           # compose run 일회성 컨테이너 표시
sort = "name"                # "name" | "status" | "cpu" | "mem"
```
- 모든 섹션과 필드에 `#[serde(default)]`를 붙인다. 모르는 키는 무시한다.
- 검증: 허용값 목록에 없는 숫자는 가장 가까운 허용값으로 바꾸고, 잘못된 enum 값은 기본값으로 바꾼다. 바꾼 내용은 `warn` 로그와 시작 토스트(`config.adjusted`)로 알린다.
- 파싱 실패: 기본값으로 시작하고 토스트 `config.parse_error`를 띄운다. 이 상태에서 사용자가 설정을 저장하면 기존 파일을 `config.toml.bak`으로 백업한 뒤 덮어쓴다.
- 저장: 같은 디렉터리에 임시 파일을 쓰고 `rename`한다 (원자적). 디렉터리가 없으면 만든다 (`0700`).
- 파일이 없으면 만들지 않는다. 사용자가 설정을 처음 바꿀 때 만든다.

### 8.3 로깅
- `tracing-appender::non_blocking` 파일 로그를 쓴다. stdout/stderr 출력은 **금지**한다 (TUI가 깨진다).
- 로그 파일 디렉터리가 없으면 만든다. 만들 수 없으면 로깅을 끄고 계속 실행한다.
- 다음을 기록한다: 연결/재연결, 작업 시작/종료(명령줄 포함), 설정 로드/저장 결과, worker 에러.
- **환경변수 값은 기록하지 않는다.**

---

## 9. 오류 처리 정책

| 상황 | 처리 |
| :--- | :--- |
| 시작 시 Docker 연결 실패 | TUI 진입 전에 stderr 메시지, 종료 코드 1 (5.2) |
| 실행 중 데몬 연결 끊김 | `Disconnected` 배너, 자동 재연결, 제어 비활성화 (NFR-05) |
| 개별 API 호출 실패 (inspect/top 등) | 해당 탭에 에러 문구를 표시한다. 앱은 계속 동작한다 |
| 404 (컨테이너가 이미 삭제됨) | 조용히 재조회한다. 토스트는 `toast.container_gone` |
| 작업 실패 | 실패 토스트 + 이력 + Jobs 모달에서 전체 출력 확인 (FR-C05) |
| 로그 저장 실패 | 에러 토스트 (경로와 원인) |
| 설정 저장 실패 | 에러 토스트. 메모리의 설정은 그대로 적용한다 |
| 터미널 크기 < 80×24 | 화면 전체에 `ui.too_small` 안내만 표시한다. 입력은 `q`, `Ctrl+C`만 받는다 (NFR-02) |
| worker 태스크 패닉 | `JoinHandle` 결과를 감시해서, 에러를 로그에 남기고 해당 worker를 다시 띄운다 (최대 3회, 넘으면 에러 토스트) |

- 에러 타입: `DockerError`, `ConfigError`, `ComposeError`, `StartupError`는 각각 `thiserror` enum이다.
- UI에 보여주는 에러 문구는 "번역된 설명 + 원문 에러(번역 안 함)" 형식이다.

---

## 10. 성능 예산

| 항목 | 목표 |
| :--- | :--- |
| 키 입력 → 화면 반영 | ≤ 100ms (입력 폴링 50ms + 렌더 틱 33ms) |
| 유휴 CPU (컨테이너 10개, stats 켜짐) | 1코어 기준 평균 ≤ 2% |
| 로그 초당 5,000줄 유입 | UI가 멈추지 않을 것. 렌더는 화면에 보이는 줄만 |
| 메모리 | 로그 버퍼 10,000줄 기준 RSS ≤ 60 MiB |
| 시작 → 첫 목록 표시 | ≤ 1초 (로컬 소켓) |

---

## 11. 보안 고려

- 셸 후보 문자열 검증 (7.3).
- compose 인자는 `Command::arg`로 하나씩 넘긴다. 셸을 거쳐 문자열로 실행하지 **않는다**.
- 환경변수 마스킹은 기본으로 켠다 (FR-I03). 마스킹된 값을 보려면 `v` 토글이 필요하고, 다른 항목을 선택하면 다시 가린다.
- 로그 저장 파일은 `0600`, 디렉터리는 `0700`으로 만든다.
- root 권한을 요구하지 않는다 (NFR-07). root로 실행해도 경고하지 않는다.

---

## 12. Phase 2 확장 지점

| Phase 2 기능 | 확장 지점 |
| :--- | :--- |
| 스택 디렉터리 스캔 / down 스택 영구 표시 | `group()`의 `ghosts` 입력을 "스캔 결과 + 등록 목록"으로 바꾼다. `ProjectInfo.ghost`는 그대로 쓴다 |
| compose 편집 후 재배포 | `Effect::RunEditor` 추가. 7.3의 suspend 절차를 재사용한다 (`$EDITOR` → `nano` → `vi`) |
| 프로젝트 통합 로그 | `LogCmd::OpenProject`. LogWorker가 세션 하나에 여러 스트림을 병합하고, `LogLine`에 `source` 필드를 추가한다 |
| 이미지/볼륨/네트워크 탭 | `DockerApi`에 메서드 추가, 최상위 화면에 `View` enum 도입 (현재는 단일 화면). `ui/` 아래에 뷰 모듈 추가 |
| 컨테이너 삭제·재생성, `up --build` | `EngineOp::Remove`, `ComposeOp::{Recreate(service), Build}` 추가 |
| 로그 기간 필터 | `LogRequest.until` 추가 |
| 작업 이력 파일 저장 | `history.rs`에 JSON Lines 저장소 추가 |
| 우클릭 메뉴 | `HitTarget`과 `Action`은 그대로 두고 `Modal::ContextMenu`를 추가한다 |
