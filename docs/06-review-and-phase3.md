# 06. 코드 검토 결과와 Phase 3 설계 (M10–M18)

- 작성: 2026-12-15 (Claude, 분석·설계)
- 상태: 승인됨 (2026-12-15)
- 구현: Codex
- 기준 커밋: `c1940a2` (fmt, clippy, `cargo test` 61건 통과 확인)
- 이 문서는 Phase 2 이후의 검토 결과(버그·위험), 운영 개선, 신규 기능을 한 번에 정의한다.

## 0. 읽는 법과 우선순위

### 0.1 문서 관계
- 이 문서에 나온 항목은 **이 문서가 01–04보다 우선**한다. 해당 마일스톤을 끝낼 때 01–04의 관련 절을 갱신하면 그 뒤로는 원래 우선순위(`03 > 02 > 01`)로 돌아간다. 마일스톤마다 갱신할 문서는 §5에 적었다.
- AGENTS.md의 반드시 규칙은 그대로 적용된다. 특히 다음 규칙이 중요하다.
  - `update`는 I/O를 하지 않는다.
  - 외부 명령은 `Command::arg`로만 실행한다.
  - 모든 문자열은 i18n 키로 두고 en과 ko를 모두 채운다.
  - 환경변수 값은 로그에 남기지 않는다.
- 편차 기록은 지금처럼 `docs/05-implementation-notes.md`에 04 §1.3 형식으로 남긴다.

### 0.2 ID 체계
| 접두사 | 의미 |
| :--- | :--- |
| RV-xx | 검토에서 찾은 문제 (수정 대상) |
| OP-xx | 빌드·CI·배포·코드 구조 |
| FR-N.. | Phase 3 신규 기능 요구사항 |

### 0.3 릴리스 묶음
| 버전 | 포함 마일스톤 | 내용 |
| :--- | :--- | :--- |
| 0.2.0 | M10–M13 | 아직 릴리스되지 않은 Phase 2 기능과 RV 수정, CI 강화 |
| 0.3.0 | M14–M18 | Phase 3 기능, 정적 바이너리 배포, 설치 스크립트 |

### 0.4 검토 중 정정한 사항
대화에서 처음 제시한 검토 내용 가운데 두 가지는 코드를 다시 확인해 정정했다.
- 네트워크·디스크 I/O는 이미 Stats 탭에 **누적값**으로 표시된다(`src/ui/detail.rs:141`). 그래서 FR-N02는 "초당 처리량 추가"로 범위를 바꾼다.
- PORTS 열은 이미 폭이 140 이상이면 표시된다(`src/ui/list.rs:30`). 그래서 FR-N03은 "재시작 배지와 IMAGE 열"로 범위를 바꾼다. 가동 시간은 STATE 열의 `status_text`("Up 3 hours")에 이미 나오므로 범위에서 뺀다.

---

## 1. 검토 결과 (RV)

| ID | 위치 | 문제 | 영향 | 마일스톤 |
| :--- | :--- | :--- | :--- | :--- |
| RV-01 | `src/app/mod.rs:642-651` | `Effect::Unregister`가 메인 루프에서 `spawn_blocking(..).await?`를 기다린다. `JoinError`가 나면 `?` 때문에 앱이 종료된다. | 그동안 UI가 멈추고, 드물게 앱이 비정상 종료된다 | M10 |
| RV-01b | `src/app/mod.rs:592-599` | `history::save`가 루프가 돌 때마다 인라인으로 `await`된다 | 이력이 자주 바뀌면 입력 처리가 늦어진다 | M10 |
| RV-02 | `src/app/mod.rs:671-715` | 셸·편집기·로그인으로 TUI를 일시 중단한 동안 `rx`를 소비하지 않는다. `jobs::read_output`이 `tx.send().await`에서 멈추고, compose 자식 프로세스는 파이프에 쓰다가 막힌다 | 긴 Pull이나 Up을 걸어 두고 셸에 들어가면 작업이 정지한다 | M11 |
| RV-03 | `src/stacks.rs:95-125` | ① `EDITOR="code --wait"`처럼 인수가 붙은 값은 NotFound로 처리되고 nano로 조용히 넘어간다. ② `VISUAL`을 보지 않는다. ③ `compose config --quiet`의 stderr를 버린다 | 사용자가 YAML 오류의 원인을 알 수 없다 | M12 |
| RV-04 | `src/docker/resources.rs:254-288` | Docker Hub 태그 조회 URL에 이름이 검증 없이 들어간다. curl이 없을 때 안내가 없다. Hub가 아닌 레지스트리 이미지도 Hub로 조회한다 | 잘못된 결과가 나오거나 원인 모를 오류가 난다 | M13 |
| RV-05 | `src/app/mod.rs:355-359` | CPU·MEM 정렬 중에는 통계가 갱신될 때마다(약 1초) 재정렬한다. 선택은 ID로 유지되지만 행 위치가 계속 바뀐다 | 클릭하는 순간 행이 바뀌어 다른 대상이 눌릴 수 있다 | M13 |
| RV-06 | `src/app/mod.rs:542`, `src/i18n/mod.rs:82` | `stack_roots`는 시작할 때 한 번만 읽고 config.toml에서만 바꿀 수 있다 | 루트를 바꾸려면 재시작해야 한다 | M13 |
| RV-07 | `src/app/mod.rs:568-572` | `history.jsonl`이 설정 폴더에 있다. XDG 규칙상 state 폴더가 맞다(로그 파일은 이미 state 폴더) | 설정 백업이나 동기화에 실행 이력이 섞인다 | M13 |
| RV-08 | `src/app/operations.rs:36-41` | 이력이 번역이 끝난 문자열로 저장된다 | 언어를 바꿔도 예전 기록은 번역되지 않는다. 종류별 필터를 만들 수 없다 | M14 (FR-N05) |

---

## 2. 요구사항

### 2.1 운영·코드 구조 (OP)
| ID | 요구사항 | 마일스톤 |
| :--- | :--- | :--- |
| OP-01 | 효과 실행부를 `app/effects.rs`로 분리한다. `run()` 본문은 120줄 이하로 줄인다. 동작은 바꾸지 않는다 | M10 |
| OP-02 | CI에 Docker 통합 테스트 job을 추가한다. 주 1회 schedule, 수동 실행, `integration` 라벨이 붙은 PR에서 실행한다 | M10 |
| OP-03 | CI에 `cargo audit`를 추가한다. 예외는 `.cargo/audit.toml`에 사유와 함께 적는다 | M10 |
| OP-04 | 0.2.0 버전으로 올리고 CHANGELOG를 정리한다 | M13 |
| OP-05 | 릴리스에 `x86_64-unknown-linux-musl`과 `aarch64-unknown-linux-musl` 정적 바이너리를 추가한다 | M18 |
| OP-06 | `install.sh --download [TAG]`: 릴리스 바이너리를 내려받아 SHA256SUMS로 검증한 뒤 설치한다 | M18 |
| OP-07 | 0.3.0 버전으로 올리고 CHANGELOG를 정리한다 | M18 |

### 2.2 Phase 3 기능 (FR-N)
| ID | 요구사항 | 우선 | 마일스톤 |
| :--- | :--- | :--- | :--- |
| FR-N01 | 재시작 루프 감지: 사용자가 요청하지 않은 die가 설정한 시간 안에 N회 이상 발생하면 한 번만 알린다. 목록에 `↻N` 배지를 표시한다 | M | M15 |
| FR-N02 | Stats 탭에 네트워크·디스크 **초당 처리량**을 추가한다(누적값은 유지). 프로젝트는 합계를 표시한다 | M | M15 |
| FR-N03 | 목록: 재시작 배지, 폭 160 이상에서 IMAGE 열 | S | M15 |
| FR-N04 | 알림 명령 훅: 알림이 발생하면 사용자가 지정한 argv 명령을 셸 없이 실행한다 | S | M16 |
| FR-N05 | 구조화 이력: 키와 인수로 저장하고 표시할 때 번역한다. 이력 창에서 종류별로 필터링한다 | M | M14 |
| FR-N06 | Compose 서비스 단위 Up과 Pull (`U`, `P`) | S | M17 |
| FR-N07 | 원격 Docker: 소켓 포워딩 사용법과 제약을 문서로 안내한다. 기본 지원은 조사만 한다 | C | M18 |
| FR-N08 | 편집 후 배포 확인창에 변경 diff를 표시한다 | S | M12 |

---

## 3. 상세 설계

### 3.1 M10 — 효과 실행부 분리와 메인 루프 비차단 (OP-01, RV-01, RV-01b)

**구조**
```rust
// src/app/effects.rs
pub(super) struct Runtime {
    pub api: BollardDocker,
    pub file: SettingsFile,
    pub tx: mpsc::Sender<Msg>,
    pub log_tx: mpsc::Sender<Msg>,
    pub refresh: mpsc::UnboundedSender<InventoryCmd>,
    pub stats_tx: mpsc::UnboundedSender<StatsCmd>,
    pub jobs: HashMap<u64, JoinHandle<()>>,
    pub detail_task: Option<JoinHandle<()>>,
    pub log_task: Option<JoinHandle<()>>,
    pub history: history::Writer,
    // 터미널·입력은 suspend에 필요하므로 함께 둔다
    pub input: InputHandle,
    pub guard: Option<TerminalGuard>,
    pub terminal: Terminal<CrosstermBackend<Stdout>>,
}
pub(super) enum Flow { Continue, Exit }
impl Runtime {
    pub async fn execute(&mut self, state: &mut AppState, effect: Effect, signals: &mut Signals) -> io::Result<Flow>;
    async fn suspend(&mut self, state: &mut AppState, kind: Suspend, signals: &mut Signals, rx: &mut mpsc::Receiver<Msg>) -> io::Result<Flow>;
}
```
- `run()`에 남기는 것: 초기화, `select!` 루프, 그리기, 종료 정리. `select!` 분기 하나는 한 줄 호출로 끝낸다. 그리기는 `fn draw(&mut Runtime, &mut AppState, ..)`로 뺀다. rustfmt가 매크로 안을 정리하지 못하기 때문이다.
- `Effect::Unregister`: `Effect::Create`와 같은 방식으로 `tokio::spawn` → `spawn_blocking`을 쓴다. `JoinError`는 `io::Error::other`로 바꿔 `Msg::Unregistered(Err)`로 보낸다. 새로고침은 `update`가 `Msg::Unregistered`를 처리할 때 `Effect::Refresh`를 반환하는 방식으로 옮긴다.
- **이력 저장 (`history::Writer`)**
  - 별도 태스크가 `tokio::sync::watch::Receiver<Option<Arc<Vec<Entry>>>>`를 받는다.
  - 변경이 오면 500ms 동안 모아서 최신본만 저장한다.
  - 메인 루프는 `history_dirty`일 때 스냅샷만 보낸다(최대 500건이라 복제 비용은 무시할 수준).
  - 종료할 때 마지막 스냅샷을 보내고 writer 종료를 최대 1초 기다린다.
  - 저장 실패는 지금처럼 `tracing::warn!`만 남긴다.
- M14 전에는 `Entry`가 현재 `String`이다. M14에서 구조체로 바꾼다.

**CI (OP-02, OP-03)**: `.github/workflows/ci.yml`
```yaml
on:
  schedule: [{ cron: '0 3 * * 1' }]   # 기존 push/pull_request/workflow_dispatch에 추가
jobs:
  integration:
    if: github.event_name == 'schedule' || github.event_name == 'workflow_dispatch' || contains(github.event.pull_request.labels.*.name, 'integration')
    runs-on: ubuntu-latest
    timeout-minutes: 30
    steps:
      - checkout (기존과 같은 SHA 고정, persist-credentials: false)
      - run: rustup toolchain install stable --profile minimal
      - run: docker compose -f tests/fixtures/compose/dcm-test/compose.yml up -d
      - run: cargo +stable test --locked -- --ignored
      - if: always()
        run: docker compose -f tests/fixtures/compose/dcm-test/compose.yml down -v
  audit:
    runs-on: ubuntu-latest
    steps:
      - checkout
      - run: cargo install cargo-audit --locked
      - run: cargo audit
```
- `.cargo/audit.toml`의 `ignore`에 `RUSTSEC-2026-0543`(chrono 유지보수 중단, 수정 버전 없음)을 넣고 주석으로 사유를 적는다.
- 러너의 Compose 버전이 개발 환경(v5.8.1)과 달라 통합 테스트가 실패하면, 실패 원인과 대응을 구현 기록에 남긴다. 테스트 기대값은 버전에 의존하지 않도록 고친다.

**수용 기준 (M10)**
- [ ] 기존 테스트와 스냅샷이 모두 바뀌지 않고 통과한다(동작 변경 없음).
- [ ] `run()` 본문이 120줄 이하이다.
- [ ] 단위 테스트: Unregister 실행 중 메인 루프가 다른 `Msg`를 처리할 수 있다. 가짜 blocking 함수에 `sleep(300ms)`을 넣고 그동안 `Msg::Tick`이 처리되는지 확인한다.
- [ ] 이력 writer 단위 테스트: 연속 10회 변경하면 저장은 1–2회이고 마지막 내용이 남는다.
- [ ] `workflow_dispatch`로 integration job과 audit job이 통과한다(수동 확인 결과를 기록).

### 3.2 M11 — 일시 중단 중 메시지 보존 (RV-02)

- `Runtime::suspend`의 `select!`에 `Some(msg) = rx.recv()` 분기를 추가한다. 받은 메시지는 `pending: VecDeque<Msg>`에 쌓는다.
- `log_rx`는 지금처럼 소비하지 않는다. 로그 스트림이 잠시 멈추는 것은 의도한 동작이다(`src/app/mod.rs:519` 주석).
- **보관 정책** (`const SUSPEND_QUEUE: usize = 4096`)
  - `Msg::Inventory`는 최신 1건만 남긴다(이전 것을 교체).
  - `Msg::Frame`과 `Msg::Tick`은 버린다.
  - `Msg::Job(JobMsg::Output(id, ..))`는 큐가 가득 차면 버리고 `dropped[id] += 1`만 센다.
  - 그 밖의 메시지(`Finished`, `Docker`, `Connection`, `Toast` 등)는 항상 보관한다. 빈도가 낮아 상한을 넘지 않는다.
- 재개한 뒤에는 `select!`에 들어가기 전에 `pending`을 순서대로 `update`하고, 그 결과로 나온 효과를 실행한다. 버린 줄이 있는 작업에는 `JobMsg::Output(id, trf(JobOutputDropped, n), true)`를 한 줄 추가한다.
- 보관 정책은 순수 함수 `fn queue_while_suspended(pending: &mut VecDeque<Msg>, dropped: &mut HashMap<u64, usize>, msg: Msg)`로 만들고 단위 테스트를 단다.

**i18n**
| 키 | en | ko |
| :--- | :--- | :--- |
| `JobOutputDropped` | `… {n} output lines dropped while the screen was suspended` | `… 화면이 일시 중단된 동안 출력 {n}줄을 버렸습니다` |

**수용 기준 (M11)**
- [ ] 단위 테스트: Output 5000건과 Finished 1건을 넣으면 Finished가 보존되고 dropped 합계가 맞다. Inventory 3건을 넣으면 마지막 1건만 남는다.
- [ ] 수동: 모의 docker CLI로 출력이 긴 Pull을 시작하고 셸에 30초 머문다. 복귀하면 작업이 계속 진행 중이거나 끝나 있다. 진행 여부는 Jobs 출력이 계속 늘어나는지로 확인한다.

### 3.3 M12 — 편집기, Compose 검증 오류, 변경 diff (RV-03, FR-N08)

**편집기 후보 (`stacks::editor_candidates`, 순수 함수)**
```rust
fn editor_candidates(visual: Option<OsString>, editor: Option<OsString>) -> Vec<(Source, Vec<OsString>)>
// Source::{Visual, Editor, Builtin}
```
- 순서는 `VISUAL` → `EDITOR` → `nano` → `vi`이다. 비어 있는 값은 건너뛴다.
- 값은 ASCII 공백으로만 나눈다(`OsStrExt::as_bytes`). 따옴표는 해석하지 않는다. 셸을 쓰지 않는 원칙에 따른 것으로, 이 제약은 사용자 설명서에 적는다.
- `argv[0]`이 NotFound이면 다음 후보로 넘어간다. 사용자가 지정한 후보(Visual, Editor)였다면 `tracing::warn!(source = ?src, "editor not found")`를 남긴다. 값은 남기지 않는다.
- 후보가 모두 NotFound이면 `EditorNotFound` 토스트를 띄운다.

**편집 결과**
```rust
pub struct EditOutcome {
    pub editor_ok: bool,                 // 편집기 종료 코드 0
    pub before: Option<String>,          // 편집 전 첫 파일. 1 MiB 초과 또는 UTF-8 아님 → None
    pub after: Option<String>,
    pub check: Result<(), String>,       // compose config --quiet 결과. Err는 stderr
}
Msg::Edited(Request, io::Result<EditOutcome>)   // 기존 (Request, bool)을 대체
```
- stderr는 최대 16 KiB까지 읽는다. `text::plain`으로 제어 문자를 지운 뒤 마지막 20줄만 남긴다.
- 편집기가 0이 아닌 코드로 끝나면 `check`를 실행하지 않는다. 기존 `EditFailed` 토스트를 띄운다.
- 처리 흐름(`update`):
  - `check`가 Err이면 `Modal::EditError { req, text, scroll }`를 연다.
    - 키: `e` 다시 편집(`Effect::Editor(req)`), `Esc` 취소, `j`/`k` 스크롤.
  - Ok이면 `Modal::Deploy { req, diff, scroll }`를 연다. 기존 `Modal::Confirm { request: Some(req), cancel: true }`를 대체한다.
    - 키: `y`/`Enter` 배포, `Esc` 취소, `j`/`k`/`PgUp`/`PgDn` 스크롤, `e` 다시 편집.

**diff (`src/diff.rs`, 새 모듈, 의존성 없음)**
```rust
pub enum DiffLine { Same(String), Add(String), Del(String), Skip(usize) }
pub fn lines(a: &str, b: &str) -> Option<Vec<DiffLine>>   // n*m > 4_000_000 이면 None
```
- LCS 동적 계획법으로 구한다. 변경되지 않은 구간이 7줄 이상이면 앞뒤 3줄만 남기고 나머지는 `Skip(n)`으로 접는다.
- 표시 규칙
  - `+`는 초록, `-`는 빨강이다. NO_COLOR에서는 기호만 남긴다.
  - `Skip`은 `⋯ {n}` dim으로 표시한다.
  - `before == after`이면 `EditNoChanges` 한 줄을 표시하고 배포는 계속 허용한다.
  - 결과가 None이면 `DiffTooLarge`를 표시한다.
- **마스킹**: `security.mask_env`가 켜져 있으면 `KEY=value`나 `KEY: value` 형태에서 KEY가 `mask_patterns`에 해당하는 줄의 값을 가린다. Info 탭과 **같은 마스킹 함수**를 쓰고, 필요하면 공용 위치로 옮긴다. `v` 키로 값 표시를 전환하는 것도 Info 탭과 같게 한다.
- diff는 파일 원문만 비교한다. `compose config` 출력은 환경변수가 치환되어 비밀값이 드러날 수 있으므로 쓰지 않는다.

**i18n**
| 키 | en | ko |
| :--- | :--- | :--- |
| `EditorNotFound` | `No editor found. Set VISUAL or EDITOR.` | `편집기를 찾을 수 없습니다. VISUAL 또는 EDITOR를 지정하세요.` |
| `EditInvalid` | `Compose file is invalid` | `Compose 파일이 올바르지 않습니다` |
| `EditInvalidKeys` | `e edit again  Esc cancel` | `e 다시 편집  Esc 취소` |
| `DeployTitle` | `Deploy {name}? Changes in {file}` | `{name}을 배포할까요? {file} 변경 내용` |
| `DeployKeys` | `y deploy  e edit again  Esc cancel` | `y 배포  e 다시 편집  Esc 취소` |
| `EditNoChanges` | `No changes` | `변경 사항 없음` |
| `DiffTooLarge` | `Too large to compare` | `너무 커서 비교할 수 없습니다` |

`DeployTitle`의 ko 문장은 받침과 관계없이 쓸 수 있도록 `{name}을`이 아니라 `{name} 배포할까요?`로 바꿔도 된다. 고른 쪽을 구현 기록에 남긴다.

**수용 기준 (M12)**
- [ ] 단위 테스트
  - `editor_candidates`: `VISUAL="code --wait"`는 `["code","--wait"]`가 된다. 빈 `EDITOR`는 건너뛴다. 순서가 맞다.
  - `diff::lines`: 추가, 삭제, 접기, 크기 초과 시 None, 동일 입력.
  - 마스킹 적용 여부.
- [ ] 화면 스냅샷: Deploy 모달(80×24 en/ko), EditError 모달.
- [ ] 수동
  - `EDITOR="sed -i s/alpine/alpine3/"`로 편집하면 diff가 보이고 배포된다.
  - 잘못된 YAML로 만들면 오류 줄이 보이고, `e`로 다시 편집할 수 있다.

### 3.4 M13 — 태그 조회, 정렬 안정화, 스택 루트 설정, 이력 위치 (RV-04–07, OP-04)

**RV-04 태그 조회**
```rust
fn hub_repo(name: &str) -> Result<String, TagError>  // TagError::{HubOnly, Invalid}
```
- 처리 순서
  1. 앞의 `docker.io/`나 `index.docker.io/`를 떼어 낸다.
  2. `registry(name)`이 docker.io가 아니면 `HubOnly`를 반환한다.
  3. `@digest`와 `:tag`를 떼어 낸다. 포트가 붙는 경우는 2번에서 이미 걸러진다.
  4. 경로 요소가 하나뿐이면 앞에 `library/`를 붙인다.
- 결과는 정확히 두 요소여야 한다. 각 요소는 `^[a-z0-9]+(?:[._-][a-z0-9]+)*$`에 맞아야 하며, `regex`는 이미 의존성에 있다. 맞지 않으면 `Invalid`를 반환한다.
- curl 실행이 NotFound이면 `TagsCurlMissing`을 표시한다.
- 화면에 "Docker Hub 첫 100건"이라는 범위 문구를 표시한다.

**RV-05 정렬 안정화**
- `TreeState`에 `sorted_at: Option<DateTime<Local>>`를, `AppState`에 `last_input: Option<DateTime<Local>>`를 추가한다.
- `last_input`은 키 입력이나 마우스 입력을 처리할 때 `s.now`로 갱신한다.
- `Msg::Stats`를 처리할 때 CPU·MEM 정렬이면 다음 두 조건이 **모두** 참일 때만 `rebuild`한다.
  - `sorted_at`이 없거나 5초 이상 지났다.
  - `last_input`이 없거나 2초 이상 지났다.
- 사용자가 `o`로 정렬을 바꿀 때는 즉시 정렬한다.
- 이 판단은 순수 함수 `fn resort_due(now, sorted_at, last_input) -> bool`로 만든다. `update`는 I/O 없이 `s.now`만 쓴다.

**RV-06 스택 루트 설정**
- 환경설정 모달에 "스택 루트 (N)" 행을 추가한다. Enter를 누르면 `Modal::Roots { index }`가 열린다.
- 키
  - `a`: 경로 입력. `~`를 확장하고 절대경로로 바꾼다.
  - `x`: 선택한 경로 삭제(y로 확인).
  - `j`/`k`: 이동.
  - `Esc`: 닫기.
- 경로를 추가할 때의 검사(존재하는 디렉터리인지, 중복인지)는 `Effect::CheckRoot(path)` → `Msg::RootChecked(path, Result<PathBuf, Key>)`로 한다. `update`가 파일 시스템에 접근하지 않게 하기 위해서다.
- 바뀌면 `Effect::Save`와 `Effect::Roots(Vec<PathBuf>)`를 반환한다. 실행부는 `InventoryCmd::Roots(Vec<PathBuf>)`를 보낸다.
- `inventory::with_roots`는 새 명령을 받으면 루트를 바꾸고 즉시 다시 스캔한다. `worker::service`는 명령 종류별로 최신값을 재생하므로, worker가 재시작돼도 새 루트가 유지된다.
- 읽어 들일 때 존재하지 않는 루트는 지금처럼 남겨 두고 스캔만 건너뛴다.
- 기존 `NoRoot` 문구를 바꾼다.
  - en: `Add a stack root in Settings (,) first`
  - ko: `먼저 환경설정(,)에서 스택 루트를 추가하세요`

**RV-07 이력 위치**
- `--config`를 지정하지 않았으면 이력은 `<state_dir>/dcm/history.jsonl`이다. 로그 기본 위치와 같은 폴더이며, 0700/0600 생성 규칙을 따른다.
- `--config`를 지정했으면 지금처럼 설정 파일 옆에 둔다. 설정별로 분리하고 테스트를 격리하기 위해서다.
- 옮겨 오기
  - 새 경로에 파일이 없고 예전 경로(`<config_dir>/dcm/history.jsonl`)에 있으면 예전 파일을 읽는다.
  - 새 경로에 처음 저장하는 데 성공하면 예전 파일을 지운다.
  - 실패하면 예전 파일을 그대로 둔다.

**OP-04 0.2.0**
- `Cargo.toml`의 버전을 0.2.0으로 바꾼다.
- `CHANGELOG.md`에 `## 0.2.0 — <날짜>`를 추가한다. 내용은 Added(Phase 2: 스택 관리, 리소스 화면, 통합 로그, m 메뉴, 레지스트리 인증, 볼륨 생성)와 Fixed(RV-01–07)이다.
- 태그를 만들고 푸시하는 것은 사용자가 승인한 뒤에 한다.

**i18n**
| 키 | en | ko |
| :--- | :--- | :--- |
| `TagsHubOnly` | `Tag listing supports Docker Hub only` | `태그 조회는 Docker Hub만 지원합니다` |
| `TagsInvalid` | `Invalid Docker Hub repository name` | `Docker Hub 저장소 이름이 올바르지 않습니다` |
| `TagsCurlMissing` | `curl is required to list Docker Hub tags` | `Docker Hub 태그를 조회하려면 curl이 필요합니다` |
| `TagsScope` | `Docker Hub, first 100 tags` | `Docker Hub, 처음 100개 태그` |
| `SettingsRoots` | `Stack roots ({n})` | `스택 루트 ({n})` |
| `RootsTitle` | `Stack roots` | `스택 루트` |
| `RootsKeys` | `a add  x remove  Esc close` | `a 추가  x 삭제  Esc 닫기` |
| `RootAdd` | `Path to add` | `추가할 경로` |
| `RootNotDir` | `Not a directory: {path}` | `디렉터리가 아닙니다: {path}` |
| `RootDuplicate` | `Already added: {path}` | `이미 추가된 경로입니다: {path}` |
| `RootRemoveAsk` | `Remove {path} from stack roots? Files are kept.` | `{path}를 스택 루트에서 뺄까요? 파일은 유지됩니다.` |

**수용 기준 (M13)**
- [ ] 단위 테스트
  - `hub_repo`: `nginx` → `library/nginx`, `org/app:1` → `org/app`, `ghcr.io/a/b` → HubOnly, `a/b/c`·`A/b`·`a?x` → Invalid.
  - `resort_due`의 경계값(4.9초와 5초, 1.9초와 2초).
  - `InventoryCmd::Roots` 재생.
  - 이력 옮겨 오기(tempdir).
- [ ] 화면 스냅샷: Roots 모달(en/ko).
- [ ] 수동
  - CPU 정렬 상태에서 j/k로 이동하는 동안 행 순서가 고정되고, 2초 동안 입력이 없으면 다시 정렬된다.
  - 루트를 추가하면 재시작 없이 down 스택이 나타난다.
- [ ] 버전 0.2.0, CHANGELOG 반영.

### 3.5 M14 — 구조화 이력 (FR-N05, RV-08)

**모델 (`src/history.rs`)**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Alert, Job, Connection, Shell, Resource, Other }

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    V2 { ts: i64, kind: Kind, key: Key, args: Vec<(String, String)> },
    Legacy(String),   // 예전 형식(JSON 문자열 한 줄)
}
```
- JSON Lines 형식은 `{"v":2,"ts":1765780000,"kind":"alert","key":"AlertOom","args":[["name","web"]]}`이다.
- 읽을 때 줄이 JSON 문자열이면 `Legacy`로, 객체이면 V2로 읽는다. 키 이름을 모르면 버린다. 이전 버전으로 내렸다가 다시 올린 경우를 위한 처리다.
- `define_keys!`가 `Key::name(self) -> &'static str`(`stringify!`)과 `Key::from_name(&str) -> Option<Key>`도 생성하도록 확장한다. `Key`에는 serde를 직접 구현하지 않고 이 두 함수를 쓴다.
- 표시
  - V2는 `"{local time %F %H:%M:%S}  " + trf(lang, key, args)`로 그린다.
  - Legacy는 원문 그대로 그린다.
  - 언어를 바꾸면 V2 항목은 즉시 새 언어로 보인다.
- `Operations::history(now, text)`를 `history(now, kind, key, args)`로 바꾼다. `ops.history(` 호출 지점을 모두 바꾸고, 자유 문자열(오류 메시지 등)은 `err`나 `name` 같은 인수에 넣는다.
- 지금 `format!("{name}  {text}")`처럼 조합하는 곳은 이력 전용 키(`Hist*`)를 새로 만든다. 예: `HistShell` = `{name}: {text}`. 새로 만든 키는 구현 기록에 목록으로 남긴다.
- **이력 창 필터**
  - `f`를 누르면 전체 → 알림 → 작업 → 연결 → 기타 순으로 바뀐다. Shell과 Resource는 기타로 묶는다.
  - 제목에 현재 필터 이름을 표시한다. Legacy 항목은 전체에서만 보인다.
  - 필터는 세션 상태이고 저장하지 않는다.

**i18n**
| 키 | en | ko |
| :--- | :--- | :--- |
| `HistAll` | `All` | `전체` |
| `HistAlerts` | `Alerts` | `알림` |
| `HistJobs` | `Jobs` | `작업` |
| `HistConnection` | `Connection` | `연결` |
| `HistOther` | `Other` | `기타` |
| `HistFilterKey` | `f filter: {name}` | `f 필터: {name}` |

**수용 기준 (M14)**
- [ ] 단위 테스트
  - V2와 Legacy가 섞인 파일을 왕복 저장한다.
  - 모르는 키가 있는 줄은 버린다.
  - `Key::from_name(k.name()) == Some(k)`가 `ALL` 전체에 대해 성립한다.
  - 필터 결과.
- [ ] 화면 스냅샷: 이력 창(알림 필터, en/ko).
- [ ] 수동: 영어로 이력을 쌓은 뒤 한국어로 바꾸면 V2 항목이 한국어로 보인다.

### 3.6 M15 — 재시작 루프, I/O 처리량, 목록 열 (FR-N01–N03)

**설정 추가 (`config.rs`)**
```toml
[alerts]
restart_loop_count = 3          # 허용값 0(끔), 3, 5, 10. 그 밖의 값은 nearest로 보정
restart_loop_window_secs = 300  # 허용값 60, 300, 600
command = []                    # M16. argv 배열
```
- 환경설정 모달에서 `restart_loop_count`와 `restart_loop_window_secs`를 ←/→로 바꿀 수 있게 한다.

**FR-N01 재시작 루프 (`app/operations.rs`, 순수)**
```rust
pub struct Operations {
    // 기존 필드 …
    deaths: HashMap<ContainerId, VecDeque<i64>>,  // 사용자가 요청하지 않은 die의 시각
    looping: HashSet<ContainerId>,
}
```
- `alert()`가 `ContainerDied`를 받았고 `expected`가 아니면 다음 순서로 처리한다.
  1. `deaths[id]`에 지금 시각을 넣고, window보다 오래된 시각은 지운다.
  2. 건수가 `count` 이상이고(`count > 0`) `looping`에 없으면 `looping`에 넣고 `AlertRestartLoop`를 반환한다. 이력은 `Kind::Alert`로 남긴다.
  3. 이미 `looping`이면 개별 die 알림을 억제한다. 이력에도 남기지 않는다.
  4. 둘 다 아니면 기존 die 알림을 낸다.
- OOM과 unhealthy는 지금 규칙을 그대로 따른다(30초 중복 억제).
- `Msg::Tick`에서 die 없이 window만큼 지난 컨테이너는 `looping`과 `deaths`에서 지운다. 따로 알리지 않는다.
- 컨테이너가 목록에서 사라지면(Inventory) 해당 항목도 지운다.
- `alert()`의 반환형을 `Option<Alert>`로 바꾼다.
  ```rust
  pub struct Alert { pub kind: AlertKind, pub id: ContainerId, pub name: String, pub project: Option<String>, pub exit_code: Option<i64>, pub count: Option<usize> }
  pub enum AlertKind { Oom, Died, Unhealthy, Recovered, RestartLoop }
  ```
  토스트 문구는 `update`에서 키로 만든다. M16의 훅도 같은 값을 쓴다.
- 배지: 컨테이너가 `looping`에 있으면 이름 뒤에 노란색 `↻N`을 붙인다. N은 window 안의 die 수이다. 폭 계산은 health 기호와 같은 방식으로 한다.

**FR-N02 I/O 처리량**
- `StatsHistory`에 `rate: Option<IoRate>`를 추가한다.
  ```rust
  #[derive(Clone, Copy, Default, Debug, PartialEq)]
  pub struct IoRate { pub net_rx: f64, pub net_tx: f64, pub blk_read: f64, pub blk_write: f64 } // bytes/s
  pub fn io_rate(prev: &StatsSample, cur: &StatsSample, dt_secs: f64) -> Option<IoRate>
  ```
- `dt_secs < 0.2`이면 None이다. 카운터 하나라도 감소하면(컨테이너 재시작) None이다.
- `StatsStore::push`는 컨테이너별 `(StatsSample, Instant)`를 내부에 보관해 dt를 계산한다. 이 값은 공유 스냅샷에 넣지 않는다.
- 표시(Stats 탭, 컨테이너): 기존 Net과 Block 줄을 아래 키로 바꾼다. 처리량이 None이면 `-`를 표시한다. 바이트는 `text::fmt_bytes(rate as u64)`로 표시한다.
- 표시(Stats 탭, 프로젝트): 소속 컨테이너의 처리량을 합친 Net과 Block 두 줄을 컨테이너 목록 위에 추가한다.

**FR-N03 목록**
- 폭이 160 이상이면 PORTS 오른쪽에 IMAGE 열(24칸)을 추가한다.
- 컨테이너 행에는 이미지 이름을 표시한다. 레지스트리 호스트와 `@digest`는 떼어 내고, 폭을 넘으면 `truncate_width`로 자른다. 프로젝트 행은 비워 둔다.
- 03-ui-spec §3.2 표에 IMAGE 행과 배지 규칙을 추가한다.

**i18n**
| 키 | en | ko |
| :--- | :--- | :--- |
| `AlertRestartLoop` | `{name} restarted {n} times in {min} min` | `{name}: {min}분 동안 {n}회 재시작` |
| `StatsNetRate` | `Net  {rin}/s in, {rout}/s out  (total {tin} / {tout})` | `네트워크  초당 수신 {rin}, 송신 {rout}  (누적 {tin} / {tout})` |
| `StatsBlockRate` | `Disk  {rin}/s read, {rout}/s write  (total {tin} / {tout})` | `디스크  초당 읽기 {rin}, 쓰기 {rout}  (누적 {tin} / {tout})` |
| `ListColImage` | `IMAGE` | `이미지` |
| `SettingsLoopCount` | `Restart loop alert` | `재시작 반복 알림` |
| `SettingsLoopWindow` | `Restart loop window` | `재시작 반복 판단 시간` |
| `ValueOff` | `off` | `끔` |
| `ValueTimes` | `{n} times` | `{n}회` |

`ValueOff`와 `ValueTimes`가 이미 비슷한 키로 있으면 그 키를 재사용하고 구현 기록에 남긴다.

**수용 기준 (M15)**
- [ ] 단위 테스트
  - 재시작 루프: count 3, window 300 기준으로 die 2회는 개별 알림, 3회째는 Loop 알림, 4회째는 억제, window가 지나면 해제된다. 사용자 Stop 뒤의 die는 세지 않는다. count 0이면 기능이 꺼진다.
  - `io_rate`: 정상 처리량, dt가 작을 때, 카운터가 감소할 때.
  - 이미지 이름 축약.
- [ ] 화면 스냅샷: 160×40 목록(IMAGE 열과 ↻ 배지), Stats 탭의 처리량.
- [ ] 수동: dcm-test의 crasher(`restart: always`라면)로 Loop 알림이 한 번만 뜬다. crasher의 재시작 정책이 다르면 임시 컨테이너로 검증하고 기록한다.

### 3.7 M16 — 알림 명령 훅 (FR-N04)

- 설정은 `alerts.command: Vec<String>`이다. 비어 있으면 기능이 꺼진다.
- 환경설정 화면에는 "설정됨"이나 "없음"만 읽기 전용으로 보여 준다. 명령 내용은 보여 주지 않는다. config.toml에서만 바꿀 수 있다.
- `update`가 `Alert`를 만들고 command가 비어 있지 않으면 `Effect::Hook(Alert)`를 추가한다. 재시작 루프로 억제된 die는 훅도 실행하지 않는다.
- 실행부
  ```rust
  Command::new(&argv[0]).args(&argv[1..])
      .env("DCM_EVENT", kind)            // oom | died | unhealthy | recovered | restart_loop
      .env("DCM_CONTAINER", name)
      .env("DCM_CONTAINER_ID", id)
      .env("DCM_PROJECT", project_or_empty)
      .env("DCM_EXIT_CODE", code_or_empty)
      .env("DCM_COUNT", count_or_empty)
      .env("DCM_MESSAGE", localized_text)
      .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
      .kill_on_drop(true)
  ```
  - 셸은 거치지 않는다.
  - 동시에 최대 4개(`Semaphore`)까지 실행한다. 넘치면 기다리지 않고 버린 뒤 `tracing::warn!`을 남긴다.
  - 시간 제한은 10초이고, 넘으면 종료한다.
  - 실패(실행 불가, 0이 아닌 종료 코드, 시간 초과)는 `tracing::warn!(status)`로 남긴다. 명령, 인수, 환경값은 로그에 남기지 않는다.
  - 실패하면 `Msg::HookFailed(String)`를 보낸다. `update`는 같은 토스트를 60초에 한 번만 띄운다.
- 일시 중단 중에 발생한 알림은 M11의 큐를 거쳐 재개한 뒤에 실행된다. 이 동작을 문서에 적는다.
- dcm이 실행 중일 때만 동작한다는 점을 사용자 설명서에 분명히 적는다. 예시를 함께 싣는다.
  - `command = ["notify-send", "dcm"]`
  - `command = ["curl", "-fsS", "-d", "@-", "https://ntfy.example/dcm"]`는 stdin이 null이라 동작하지 않는다. 대신 `["sh", "-c", "curl -fsS -d \"$DCM_MESSAGE\" https://ntfy.example/dcm"]`처럼 사용자가 직접 셸을 고르는 예시를 싣는다. 이때 셸 해석은 사용자 책임이라는 점도 적는다.

**i18n**
| 키 | en | ko |
| :--- | :--- | :--- |
| `SettingsHook` | `Alert command` | `알림 명령` |
| `ValueSet` | `set (edit config.toml)` | `설정됨 (config.toml에서 변경)` |
| `ValueUnset` | `not set` | `없음` |
| `HookFailed` | `Alert command failed: {err}` | `알림 명령 실패: {err}` |

**수용 기준 (M16)**
- [ ] 단위 테스트
  - `Alert`에서 환경변수 목록을 만드는 순수 함수 `hook_env(&Alert, lang) -> Vec<(&'static str, String)>`.
  - 훅 실패 토스트는 60초에 한 번만 뜬다.
- [ ] 통합 테스트(일반 `cargo test`): tempdir의 스크립트(`#!/bin/sh` + `env > out`)를 훅으로 실행해 변수를 확인한다. 실행 권한은 테스트에서 설정한다. 10초 시간 제한은 `sleep 30` 스크립트와 `tokio::time::pause`로 확인하거나, 테스트용 짧은 제한값을 주입해 확인한다.
- [ ] 수동: `notify-send`가 없으면 `["sh","-c","echo \"$DCM_EVENT $DCM_CONTAINER\" >> /tmp/dcm-hook.txt"]`로 oom 알림의 기록을 확인한다.

### 3.8 M17 — Compose 서비스 단위 Up과 Pull (FR-N06)

- 키: 목록과 상세 포커스에서 `U`는 서비스 Up, `P`는 서비스 Pull이다. 둘 다 지금 비어 있는 키이다(`src/input/keymap.rs` 확인함). m 메뉴와 도움말에도 추가한다.
- 대상은 Compose 소속이고 oneoff가 아닌 컨테이너 행이다. 다른 행에서는 `ToastSelectComposeContainer`를 띄운다.
- 요청은 `Op::Recreate` 서비스 경로(`src/app/operations.rs:175-210`)를 일반화한 `fn service_request(&self, id, op) -> Result<Request, String>`으로 만든다.
  - `target`은 `TreeSel::Project`이므로 프로젝트 잠금과 충돌 규칙은 그대로 적용된다.
  - `service`는 `Some(service)`, `op`는 `Op::Up` 또는 `Op::Pull`이다.
  - 기존 Recreate도 이 함수를 쓰도록 바꾼다.
- 실행 인수: `compose ... up -d -- <service>`, `compose ... pull -- <service>`이다. jobs.rs에 이미 `--` 처리가 있다.
- 확인창 규칙은 프로젝트 단위 Up·Pull과 같다. 확인창에는 `{project}/{service}`를 표시한다.

**i18n**
| 키 | en | ko |
| :--- | :--- | :--- |
| `ActServiceUp` | `Up service` | `서비스 Up` |
| `ActServicePull` | `Pull service` | `서비스 Pull` |
| `ToastSelectComposeContainer` | `Select a container of a Compose service` | `Compose 서비스의 컨테이너를 선택하세요` |

**수용 기준 (M17)**
- [ ] 단위 테스트: `service_request`(Standalone·oneoff 거부, 인수 끝이 `["up","-d","--",svc]`인지 확인, 프로젝트 작업 중 충돌).
- [ ] 통합 테스트(`--ignored`): dcm-test의 서비스 하나를 Up으로 재생성할 때 다른 서비스의 컨테이너 ID가 바뀌지 않는다.
- [ ] 도움말과 m 메뉴 스냅샷 갱신.

### 3.9 M18 — 배포, 설치, 원격 안내 (OP-05–07, FR-N07)

**OP-05 정적 바이너리**
1. 먼저 `cargo tree -e features`로 bollard 기본 기능이 TLS나 네이티브 의존성(`ring`, `aws-lc-sys`, `openssl-sys`)을 끌어오는지 확인한다.
   - dcm은 Unix 소켓만 쓴다. 따라서 그런 의존성이 있으면 bollard를 `default-features = false`와 필요한 최소 기능으로 바꾼다. 기능 이름은 bollard 0.22 문서에서 확인한다.
   - 02 §3.1 표와 구현 기록을 갱신한다.
2. release.yml의 matrix에 두 항목을 추가한다.
   - `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`. 둘 다 ubuntu-latest에서 `cargo-zigbuild`로 빌드한다.
   - 설치: `pip install ziglang`과 `cargo install cargo-zigbuild --locked`.
3. 기존 `x86_64-unknown-linux-gnu`와 macOS 2종은 그대로 둔다.
- 수용 기준
  - [ ] `file`에서 musl 바이너리가 `statically linked`로 나온다.
  - [ ] `docker run --rm -v $PWD:/w alpine /w/dcm --version`이 성공한다(x86_64).
  - [ ] aarch64는 qemu가 있으면 같은 방법으로, 없으면 빌드 성공만 기록한다.

**OP-06 `install.sh --download [TAG]`**
- 기존 빌드 모드가 기본값이다. 새 옵션은 빌드 모드와 함께 쓸 수 없다.
- 대상 판정
  - Linux x86_64 → `x86_64-unknown-linux-musl`
  - Linux aarch64·arm64 → `aarch64-unknown-linux-musl`
  - Darwin arm64 → `aarch64-apple-darwin`
  - Darwin x86_64 → `x86_64-apple-darwin`
  - 그 밖의 조합은 오류로 끝낸다.
- TAG를 생략하면 `https://api.github.com/repos/seraph92/docker-container-manager/releases/latest`에서 `tag_name`을 sed로 뽑는다.
- `mktemp -d`로 임시 폴더를 만들고 `trap`으로 정리한다. 그 폴더에 `dcm-${tag}-${target}.tar.gz`와 `SHA256SUMS.txt`를 받는다.
- 검증은 `sha256sum -c --ignore-missing`으로 하고, 없으면 `shasum -a 256`으로 한다. 실패하면 설치하지 않고 종료한다.
- 압축을 풀어 `install -m 0755`로 설치한다. curl이 없으면 안내 후 종료한다.
- 수용 기준
  - [ ] 실제 릴리스 태그로 설치에 성공한다.
  - [ ] 체크섬 파일을 조작하면 설치가 거부된다.
  - [ ] `shellcheck install.sh`를 통과한다.

**FR-N07 원격 Docker 안내 (구현 없음)**
- 사용자 설명서(en, ko)에 "원격 서버의 Docker 보기" 절을 추가한다.
  1. 권장 방법은 원격 서버에 ssh로 접속해 dcm을 실행하는 것이다(기본 설계).
  2. 대안은 소켓 포워딩이다.
     - 명령: `ssh -nNT -L /tmp/dcm-remote.sock:/var/run/docker.sock user@host` 뒤 `dcm --socket /tmp/dcm-remote.sock`.
     - 동작하는 것: 컨테이너 제어, 로그, 통계, Inspect, 셸.
     - 동작하지 않는 것: Compose 프로젝트 작업, YAML 보기와 편집, 스택 스캔. Compose 파일 경로가 원격 서버의 경로라서, 로컬에 없으면 기존 `files_ok = false` 규칙에 따라 작업이 차단된다.
     - 포워딩한 소켓 파일의 권한은 로컬 사용자에게만 열어 두라고 안내한다.
- 기본 지원(`ssh://` 컨텍스트)은 이번 범위에서 제외한다. 다음 조사 결과만 구현 기록에 남긴다.
  - bollard 0.22에 SSH 전송 방식이 있는지.
  - `ssh host docker system dial-stdio`를 bollard 커넥터에 연결할 수 있는지.
  - Compose 작업을 원격에서 실행하는 방법(`DOCKER_HOST=ssh://`).

**OP-07 0.3.0**
- 버전과 CHANGELOG(Added: FR-N01–N08, Changed: 이력 형식과 위치, Distribution: musl, install --download)를 정리한다.
- 태그와 릴리스는 사용자가 승인한 뒤에 만든다.

---

## 4. 마일스톤 요약

| 마일스톤 | 내용 | 주요 파일 | 의존 |
| :--- | :--- | :--- | :--- |
| M10 | 효과 실행부 분리, Unregister와 이력 저장 비차단, CI 통합·감사 job | `app/mod.rs`, `app/effects.rs`(신규), `history.rs`, `.github/workflows/ci.yml`, `.cargo/audit.toml` | – |
| M11 | 일시 중단 중 메시지 보존 | `app/effects.rs` | M10 |
| M12 | 편집기 후보, 검증 오류 창, diff 배포 확인 | `stacks.rs`, `diff.rs`(신규), `app/operations.rs`, `ui/modal.rs` | M10 |
| M13 | 태그 검증, 정렬 안정화, 스택 루트 설정, 이력 위치, **0.2.0** | `docker/resources.rs`, `app/tree.rs`, `app/settings.rs`, `docker/inventory.rs`, `main.rs` | M10 |
| M14 | 구조화 이력과 필터 | `history.rs`, `i18n/mod.rs`, `app/operations.rs`, `ui/modal.rs` | M10, M13 |
| M15 | 재시작 루프, I/O 처리량, IMAGE 열 | `app/operations.rs`, `docker/stats.rs`, `ui/list.rs`, `ui/detail.rs`, `config.rs` | M14 |
| M16 | 알림 명령 훅 | `app/effects.rs`, `config.rs`, `app/settings.rs` | M11, M15 |
| M17 | 서비스 단위 Up·Pull | `app/operations.rs`, `input/keymap.rs`, `ui/footer.rs`, `app/tools.rs` | M10 |
| M18 | musl 릴리스, `install.sh --download`, 원격 안내, **0.3.0** | `release.yml`, `install.sh`, `docs/user-manual*.md`, `Cargo.toml` | 전체 |

각 마일스톤의 완료 조건은 04 §1.4와 같다. build, fmt, clippy, test, `i18n_ko_complete`가 통과해야 하고, 새 순수 함수에는 단위 테스트가 있어야 한다. Docker와 관련된 변경이 있는 마일스톤(M13, M15, M17)은 `cargo test -- --ignored`도 다시 실행한다.

---

## 5. 다른 문서 갱신 목록

| 마일스톤 | 갱신 대상 |
| :--- | :--- |
| M10 | 02 §6.1 메인 루프(Runtime/effects 구조, 이력 writer), 02 §3.2 모듈 구조, 04 §4.4 CI 통합 테스트 |
| M11 | 02 §7.3 셸 실행 절차(일시 중단 중 큐) |
| M12 | 02 §12 편집 흐름, 03 §3.7 확인 모달(Deploy/EditError), 03 §10 키 목록, 사용자 설명서(VISUAL/EDITOR 규칙) |
| M13 | 03 §3.10 환경설정(스택 루트), 03 §4.2 정렬 규칙(5초·2초), 02 §8.2 경로 규칙(이력 위치), 사용자 설명서 |
| M14 | 02 §4.3 상태(이력 모델), 03 §3.9 이력 모달(f 필터) |
| M15 | 02 §8.2 설정 스키마(`[alerts]`), 02 §6.5 알림 규칙, 03 §3.2 목록 열, 03 §3.3 Stats 탭 |
| M16 | 02 §6.5, 02 §11 보안 고려(훅은 사용자 설정 명령, 셸 없음, 로그 비노출), 사용자 설명서 |
| M17 | 03 §4.2 키맵, 03 §6 푸터와 m 메뉴, 도움말 |
| M18 | README(설치 방법), 사용자 설명서(원격 안내), 02 §3.1(bollard 기능 변경 시) |
| 모두 | 01에 §4.11 "Phase 3"을 추가하고 FR-N01–N08을 옮긴다. 04 §6 추적표에 FR-N, RV, OP를 추가한다 |

---

## 6. 결정 사항과 남은 질문

**이 문서에서 정한 것** (문서가 열어 둔 부분에서 가장 단순한 쪽을 골랐다)
- diff는 직접 구현한다(LCS, 4백만 셀 상한). 새 의존성을 피하기 위해서다.
- 알림 훅은 HTTP 클라이언트 없이 argv 명령만 지원한다. 웹훅은 사용자가 curl 같은 명령으로 구성한다.
- 원격 Docker 기본 지원은 조사만 하고 구현하지 않는다.
- 편집기 값은 공백으로만 나누고 따옴표는 해석하지 않는다.

**사용자 승인 (2026-12-15, 기본값대로)**
1. 0.2.0 릴리스는 M13이 끝난 뒤에 한다.
2. CI 통합 테스트는 주 1회 schedule, 수동 실행, `integration` 라벨이 붙은 PR에서 실행한다.
3. 서비스 단위 Up은 `U`, Pull은 `P`로 배정한다.
