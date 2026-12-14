# 03. UI 명세 — 화면, 키맵, 마우스, 다국어

| 항목 | 내용 |
| :--- | :--- |
| 문서 단계 | 설계 (Design) |
| 관련 문서 | `docs/02-design.md` (Action, HitMap, 상태 정의) |
| 표기 | 와이어프레임은 영어(en) 기준이다. 실제 문구는 모두 i18n 키로 출력한다 (10절) |

---

## 1. 화면 구성 요소

| 영역 | 높이 | 내용 |
| :--- | :--- | :--- |
| 요약 바 (Summary) | 1줄 | 앱 이름, Docker 버전, 프로젝트 수, 실행/전체 컨테이너, CPU·MEM 합계, 알림 배지 (FR-O01) |
| 본문 | 나머지 | 목록 패널(List)과 상세 패널(Detail) |
| 상태줄 (Status) | 1줄 | 토스트, 연결 상태, 필터/검색 입력란 |
| 푸터 (Footer) | 1줄 | 현재 맥락의 단축키 안내. 항목을 클릭하면 실행된다 (FR-U06) |

---

## 2. 레이아웃 규칙 (`ui/layout.rs`)

| 터미널 크기 | 배치 |
| :--- | :--- |
| 폭 < 80 또는 높이 < 24 | `ui.too_small` 안내만 표시 (현재 크기와 필요한 크기) |
| 폭 80~119 | **위아래 분할**: 목록 위쪽 45%, 상세 아래쪽 55% |
| 폭 ≥ 120 | **좌우 분할**: 목록 왼쪽 50%, 상세 오른쪽 50% |
| 확대 모드 (`z`) | 상세 패널이 본문 전체를 차지한다 (요약 바, 상태줄, 푸터는 유지) |

- 포커스가 있는 패널은 테두리를 강조색으로 그리고 제목 앞에 `▶`를 붙인다.
- 모달은 화면 중앙에 그린다. 크기는 폭 `min(80, 화면폭-4)`, 높이 `min(내용, 화면높이-4)`이다. 도움말과 Jobs 모달은 화면의 90%를 쓴다.

---

## 3. 와이어프레임

### 3.1 메인 화면 (120×30, 좌우 분할)

```
 dcm  Docker 29.10.2 │ Projects 3 │ Running 5/7 │ CPU 12.4% (16 cores) │ MEM 1.2GiB / 31.3GiB │ ⚠ 1
┌▶ Projects ─────────────────────────────────────────────┐┌ Detail ─────────────────────────────────────────────┐
│ NAME                      STATE       CPU     MEM       ││ [Info] Logs  Stats  Procs                          │
│▾ demo-stack               1/1       0.5%   120.5MiB    ││ Name     sample-api                                │
│  ● sample-api             Up 2 hours 0.5%   120.5MiB    ││ Image    demo-stack-sample-api:latest              │
│▾ media                    2/3      11.2%   980.1MiB    ││ Status   Up 2 hours                                │
│  ● jellyfin               Up 5 days  10.9%  870.0MiB    ││ Ports    0.0.0.0:8080→80/tcp                       │
│  ● redis ✓                Up 5 days   0.3%  110.1MiB    ││ Project  demo-stack / service sample-api           │
│  ○ worker                 Exited (1)    -          -    ││ Restart  unless-stopped (0)                        │
│▸ old-stack (down)          0/0                          ││ ── Mounts ──                                       │
│▾ Standalone                                             ││ bind  /srv/data → /data  rw                │
│  ● portainer-agent        Up 1 day    0.0%   12.0MiB    ││ ── Env ── (v: reveal)                              │
│                                                         ││ TZ=Asia/Seoul                                      │
│                                                         ││ DB_PASSWORD=••••••                                 │
└─────────────────────────────────────────────────────────┘└────────────────────────────────────────────────────┘
 ✔ Restarted sample-api (1.2s)
 s Start  S Stop  r Restart  e Shell  ⏎ Logs  K Kill  / Filter  o Sort  , Settings  ? Help  q Quit
```

### 3.2 목록 행 형식 (`ui/list.rs`)

| 열 | 프로젝트 행 | 컨테이너 행 | 폭 |
| :--- | :--- | :--- | :--- |
| 들여쓰기 + 기호 | `▾`/`▸` | 2칸 + 상태 기호 | – |
| NAME | 프로젝트 이름 (ghost는 뒤에 `(down)`) | 컨테이너 이름. 서비스명과 다르면 `name [service]`. oneoff는 `(run)` 접미 | 나머지 폭 (최소 12) |
| STATE | `실행 수/전체` | `status_text` 원문 (번역 안 함, FR-S05) | 14 |
| CPU | 합계 | `docker stats` 방식 `%` (1자리), 미실행·stats 꺼짐이면 `-` | 7 |
| MEM | 합계 | 사용량 (`120.5MiB` 형식) | 10 |
| PORTS | – | 폭 ≥ 140일 때만 표시. 첫 매핑 + `+N` | 18 |

- **상태 기호**: `●` running(초록), `◐` restarting/paused/created(노랑), `○` exited(회색), `✕` dead(빨강). health는 이름 뒤에 `✓` healthy(초록), `✗` unhealthy(빨강), `…` starting을 붙인다.
- 작업이 진행 중인 행은 상태 기호 대신 스피너(`⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`, 100ms마다 바뀜)를 표시한다.
- 연결이 끊겼을 때는 모든 행을 dim으로 표시한다.
- 이름이 열 폭을 넘으면 `text::truncate_width`로 **표시 폭 기준**으로 자르고 끝에 `…`를 붙인다 (NFR-12).
- 바이트 단위: `B, KiB, MiB, GiB, TiB`, 소수 1자리 (`text::fmt_bytes`)

### 3.3 상세 패널 탭

| 탭 | 대상 | 내용 |
| :--- | :--- | :--- |
| Info | 컨테이너 | 02-design 4.1의 `ContainerDetail` 항목. 섹션 순서: 기본 정보 → Ports → Mounts → Networks → Env → Labels(접힘, `L`로 펼침). 스크롤 가능 |
| Info | 프로젝트 | working_dir, config_files(없는 파일은 빨강 `missing`), 서비스 표(서비스, 컨테이너, 상태, CPU, MEM), compose 사용 가능 여부 |
| Logs | 컨테이너 | 3.4 |
| Stats | 컨테이너 | CPU sparkline, MEM sparkline (최근 2분), 현재값: CPU%, MEM 사용/한도(%), NET rx/tx, BLOCK read/write, PIDs |
| Stats | 프로젝트 | 소속 컨테이너 합계 sparkline + 컨테이너별 표 |
| Procs | 컨테이너 | `top` 결과 표. 첫 줄은 titles. 2초마다 갱신. 실행 중이 아니면 `procs.not_running` |
| YAML | 프로젝트 | 파일별 `── <path> ──` 구분선과 내용. 줄 번호 표시. 스크롤 가능 |

탭 헤더는 `[Info] Logs  Stats  Procs` 형식이다. 활성 탭은 `[ ]`와 굵게, 숫자키 `1`~`5`는 탭 순서대로 대응한다.

### 3.4 로그 뷰 (확대 모드, 100×30 예시)

```
 dcm  Docker 29.10.2 │ Projects 3 │ Running 5/7 │ CPU 12.4% (16 cores) │ MEM 1.2GiB / 31.3GiB
┌▶ Logs: sample-api ─────────────────────────────────────────── FOLLOW │ wrap │ ts │ 10000/10000 ┐
│2026-12-14T02:11:03Z INFO  server listening on :80                                              │
│2026-12-14T02:11:04Z WARN  cache miss ratio high                                                │
│2026-12-14T02:11:09Z ERROR connection refused (db:5432)        ← stderr: 빨강 계열               │
│...                                                                                             │
└───────────────────────────────────────────────────────────────────────────────────────────────┘
 /connection█                                                              match 3/12
 j/k Scroll  G Follow  / Search  n/N Next/Prev  t Time  w Wrap  s Save  x Clear  z Zoom  Esc Back
```

- **제목 오른쪽 표시**
  - `FOLLOW`(초록) 또는 `PAUSED +N`(노랑, 일시정지 뒤 새로 들어온 줄 수)
  - `wrap`과 `ts`는 켜졌을 때만 표시
  - `현재 버퍼 줄 수/최대`
- **세션 상태 문구**: Loading → `logs.loading`, Ended → 마지막 줄 아래 `── logs.ended ──`
- **stderr 구분 (FR-G04)**: stderr 줄은 왼쪽 여백에 빨간 `▌`를 그린다. ANSI 렌더 모드에서는 원래 색을 유지하고 여백 표시만 추가한다. Console(TTY) 줄은 구분하지 않는다.
- **ANSI (FR-G05)**: `config.logs.ansi = render`면 `styled`를 `ansi-to-tui`로 변환한다. 화면에 보이는 줄만 변환한다. `strip`이면 `plain`을 쓴다.
- **검색 하이라이트**: 매치가 있는 줄은 ANSI 색을 무시하고 `plain`으로 그린다. 매치 구간은 반전색, 현재 매치는 노랑 배경이다.
- **줄바꿈 (wrap)**
  - 켜짐: 한 논리 줄이 화면에서 `ceil(표시폭 / 영역폭)`줄을 차지한다. 스크롤 단위는 논리 줄이다. FOLLOW 상태에서는 아래에서부터 높이를 누적해서 화면을 채운다.
  - 꺼짐: `←`/`→`(또는 `h`/`l`)로 가로 스크롤한다 (8칸 단위).
- **타임스탬프 표시 (t)**: `ts`를 로컬 시각 `YYYY-MM-DD HH:MM:SS`로 앞에 붙인다. `ts`가 없는 줄은 같은 폭의 공백으로 채운다.

### 3.5 로그 버퍼와 검색 (`logbuf.rs`)

```rust
pub struct LogBuffer { lines: VecDeque<LogLine>, cap: usize, next_seq: u64 }
pub struct SearchState { query: String, case_sensitive: bool, matches: VecDeque<u64 /*seq*/>, current: Option<usize> }
```
- `push`: `seq = next_seq++`를 매긴다. `cap`을 넘으면 앞에서부터 버리고, `matches`에서도 버려진 seq를 지운다.
- 검색은 **스마트 케이스**다. 질의에 대문자가 있으면 대소문자를 구분하고, 없으면 구분하지 않는다. 부분 문자열로 `plain`과 비교한다. 정규식은 Phase 2다.
- 검색을 확정(Enter)하면 전체 버퍼를 한 번 훑어 `matches`를 만든다. 이후 새 줄이 오면 그 줄만 검사해서 추가한다.
- `n`/`N`: 다음/이전 매치로 이동해서 그 줄을 화면 중앙에 둔다. FOLLOW는 해제한다. 끝에 닿으면 처음으로 돌아가고 토스트 `search.wrapped`를 띄운다.
- 매치가 없으면 상태줄에 `search.no_match`를 표시한다.
- 화면 지우기(`x`, FR-G10): 버퍼를 비우고 검색 결과를 초기화한다. 스트림은 유지한다.

### 3.6 로그 저장 모달 (FR-G09)

```
┌ Save logs ─────────────────────────────────────────┐
│ Container: sample-api                              │
│ Source:   (●) Buffer (2,431 lines)  ( ) Full log   │
│ Path:     ~/dcm-logs/sample-api-20261214-111203.log│
│ Timestamps: [x]                                    │
│                                                    │
│                [ Save ]   [ Cancel ]               │
└────────────────────────────────────────────────────┘
```
- 경로는 텍스트 입력이다. `Tab`으로 필드를 옮기고, `Space`로 라디오/체크 값을 바꾼다.
- 기본 경로: `{save_dir}/{컨테이너명}-{YYYYmmdd-HHMMSS}.log`
- 파일이 이미 있으면 저장 버튼 문구가 `Overwrite`로 바뀐다.
- 저장되는 내용은 `plain` 텍스트다. Timestamps를 체크하면 RFC3339 타임스탬프를 줄 앞에 붙인다.
- Full log는 `logs(follow=false, tail=all, timestamps)`를 파일로 바로 스트리밍한다. 별도 태스크에서 돌고, 완료되면 `Msg::LogSaved`를 보낸다.

### 3.7 확인 모달 (FR-C04)

```
┌ Stop project ────────────────────────────────────┐
│ Stop all containers in project "media"?          │
│ (3 containers: jellyfin, redis, worker)          │
│                                                  │
│                    [ Stop ]   [ Cancel ]         │
└──────────────────────────────────────────────────┘
```
- 버튼이 2개일 때 `←`/`→`/`Tab`으로 옮기고 `Enter`로 실행한다. `y`는 확정, `n`과 `Esc`는 취소다.
- 기본 포커스 버튼: Kill, Down은 **Cancel**이고 나머지는 확정 버튼이다.
- 본문에 대상 컨테이너가 5개를 넘으면 `외 N개`로 줄인다.

### 3.8 Jobs 모달 (FR-C05, FR-C06)

```
┌ Operations ─────────────────────────────────────────────────────────────────────┐
│ ⠹ 11:20:31  compose pull       media            running  12s                    │
│ ✔ 11:18:02  restart            sample-api       ok       1.2s                   │
│ ✖ 11:15:40  compose up -d      old-stack        failed   exit 1                 │
├─────────────────────────────────────────────────────────────────────────────────┤
│ $ docker compose --ansi never --progress plain -p media --project-directory … pull│
│ jellyfin Pulling                                                                │
│ jellyfin Pulled                                                                 │
└─────────────────────────────────────────────────────────────────────────────────┘
 j/k Select  PgUp/PgDn Scroll output  c Cancel job  Esc Close
```
- 위쪽은 작업 목록(최신이 위), 아래쪽은 선택한 작업의 출력이다. 실행 중인 작업을 선택하면 출력이 실시간으로 따라간다.
- 출력 첫 줄은 실행한 명령줄이다 (compose 작업만).

### 3.9 작업 이력 모달 (FR-H01, FR-H02)

```
┌ History ─────────────────────────────────────────────────────┐
│ 11:21:05  ⚠  worker       Container died (exit 1)            │
│ 11:18:03  ✔  sample-api   Restarted                          │
│ 11:15:41  ✖  old-stack    compose up -d failed (exit 1)      │
│ 11:02:10  ℹ  dcm          Connected to Docker 29.10.2        │
└──────────────────────────────────────────────────────────────┘
```
- 최신 항목이 위에 온다. 최대 500개이며 세션 동안만 유지한다.
- 모달을 열면 `unseen_alerts = 0`으로 초기화한다.

### 3.10 환경설정 모달 (FR-S02, FR-S06, FR-U08)

```
┌ Settings ────────────────────────────────────────────────────┐
│ ▶ Language              ◀ English ▶                          │
│   Mouse support         ◀ On ▶                               │
│   Refresh interval      ◀ 10 s ▶                             │
│   Resource stats        ◀ On ▶                               │
│   Log tail lines        ◀ 500 ▶                              │
│   Log buffer lines      ◀ 10000 ▶                            │
│   Log timestamps        ◀ Off ▶                              │
│   Log wrap              ◀ On ▶                               │
│   Log colors            ◀ Render ▶                           │
│   Shell                 ◀ bash → sh ▶                        │
│   Pass TERM to shell    ◀ On ▶                               │
│   Mask secrets          ◀ On ▶                               │
│   Show one-off          ◀ On ▶                               │
│                                                              │
│   [ Reset to defaults ]                       [ Close ]      │
│ Saved to ~/.config/dcm/config.toml                           │
└──────────────────────────────────────────────────────────────┘
```

| 항목 | 값 순환 목록 | 설정 키 |
| :--- | :--- | :--- |
| Language | `English`, `한국어` | `general.language` |
| Mouse support | On, Off | `general.mouse` |
| Refresh interval | 5, 10, 30, 60 s | `refresh.resync_interval_secs` |
| Resource stats | On, Off | `refresh.stats_enabled` |
| Log tail lines | 100, 500, 1000, 5000 | `logs.tail_lines` |
| Log buffer lines | 5000, 10000, 50000 | `logs.buffer_lines` |
| Log timestamps | Off, On | `logs.timestamps` |
| Log wrap | On, Off | `logs.wrap` |
| Log colors | Render, Strip | `logs.ansi` |
| Shell | `bash → sh`, `sh`, `ash → sh`, `zsh → bash → sh` (설정 파일에 다른 값이 있으면 그 값을 첫 항목 `custom`으로 추가) | `shell.candidates` |
| Pass TERM to shell | On, Off | `shell.pass_term` |
| Mask secrets | On, Off | `security.mask_env` |
| Show one-off | On, Off | `ui.show_oneoff` |

- `j`/`k`로 항목을 옮기고, `←`/`→`/`h`/`l`/`Enter`/`Space`로 값을 바꾼다.
- **값을 바꾸면 즉시 적용되고 즉시 저장된다.** 마지막 줄에 `settings.saved` 또는 저장 실패 메시지를 표시한다.
- Language는 적용 즉시 모든 화면 문구를 새 언어로 다시 그린다 (FR-S02). 언어 이름은 **항상 그 언어 자체로** 표시한다 (`English`, `한국어`). 그래야 잘못 바꿔도 되돌릴 수 있다 (R8).
- Mouse를 끄면 즉시 `DisableMouseCapture`를 한다. 마우스로 이 항목을 껐을 때도 마찬가지다.
- Log buffer lines를 바꾸면 다음에 여는 로그 세션부터 적용한다.
- Reset to defaults는 확인 모달을 거쳐 기본값으로 되돌리고 저장한다.

### 3.11 도움말 모달
- 4절 키맵 표를 맥락별 섹션으로 보여준다 (현재 언어로).
- 마지막에 다음을 표시한다.
  - 마우스 안내: `help.mouse_select_tip` ("텍스트를 선택하려면 Shift+드래그, 또는 M으로 마우스 끄기")
  - 설정 파일 경로
  - 로그 파일 경로
- `j`/`k`로 스크롤하고 `Esc`나 `?`로 닫는다.

### 3.12 상태줄 (`ui/statusline.rs`)

| 우선순위 | 내용 |
| :--- | :--- |
| 1 | 텍스트 입력 중: `/` 필터 또는 검색 입력란 (커서 표시), 오른쪽에 매치 수 |
| 2 | 연결 끊김: `⚠ Disconnected from Docker — retrying in 4s` (빨강) |
| 3 | 토스트 (성공 초록 ✔, 오류 빨강 ✖, 경고 노랑 ⚠, 정보 기본색 ℹ) |
| 4 | 비어 있음. 필터가 적용 중이면 `Filter: <text> (Esc to clear)` |

---

## 4. 키맵 (`input/keymap.rs`)

키맵은 **맥락(InputContext)** 별로 정의한다. 맥락은 다음 순서로 정한다.
1. 텍스트 입력 모드
2. 최상단 모달
3. 포커스된 패널과 탭

### 4.1 전역 (텍스트 입력과 모달이 아닐 때)

| 키 | Action | 설명 |
| :--- | :--- | :--- |
| `q` | Quit | 종료 (실행 중 작업이 있으면 확인) |
| `Ctrl+C` | ForceQuit | 확인 없이 즉시 종료 (모든 맥락에서 동작, 텍스트 입력 중 포함) |
| `?`, `F1` | OpenHelp | 도움말 |
| `,`, `F2` | OpenSettings | 환경설정 |
| `H` | OpenHistory | 작업 이력 |
| `J` | OpenJobs | 작업(Operations) 목록 |
| `M` | ToggleMouse | 마우스 캡처 켜기/끄기 (저장됨) |
| `Tab` | FocusNext | 목록 ↔ 상세 포커스 전환 |
| `z` | ToggleZoom | 상세 패널 확대 |
| `1`~`5` | SwitchTab | 상세 탭 직접 선택 (존재하는 탭만) |
| `[` / `]` | PrevTab / NextTab | 상세 탭 이동 |
| `Esc` | Back | 02-design 6.2의 Back 규칙 |

### 4.2 목록 포커스

| 키 | Action | 대상 | 설명 |
| :--- | :--- | :--- | :--- |
| `j`, `↓` | Down | – | 다음 행 |
| `k`, `↑` | Up | – | 이전 행 |
| `g`, `Home` / `G`, `End` | Top / Bottom | – | |
| `PgUp` / `PgDn`, `Ctrl+u` / `Ctrl+d` | PageUp / PageDown, HalfPage | – | |
| `l`, `→` | Expand | 프로젝트 | 펼치기. 이미 펼쳐져 있으면 첫 자식으로 이동 |
| `h`, `←` | Collapse | 둘 다 | 프로젝트면 접기, 컨테이너면 부모 프로젝트로 이동 |
| `Space` | ToggleExpand | 프로젝트 | |
| `Enter` | OpenLogs / ToggleExpand | 컨테이너 / 프로젝트 | |
| `/` | StartFilter | – | 필터 입력 |
| `o` | CycleSort | – | 이름 → 상태 → CPU → MEM 순환 (설정에 저장) |
| `s` | Start | 둘 다 | |
| `S` | Stop | 둘 다 | |
| `r` | Restart | 둘 다 | |
| `K` | Kill | 컨테이너 | |
| `u` | ComposeUp | 프로젝트 | |
| `D` | ComposeDown | 프로젝트 | |
| `p` | ComposePull | 프로젝트 | |
| `e` | Shell | 컨테이너 | |
| `i` | SwitchTab(Info) | – | |
| `y` | SwitchTab(Yaml) | 프로젝트 | |

정렬 규칙:
- 프로젝트 간 정렬은 이름순 또는 합계 기준이다. Standalone은 항상 맨 끝이다.
- 컨테이너 정렬은 같은 프로젝트 안에서만 한다.
- 상태 정렬은 `ContainerState`의 `Ord` 순서를 따른다. CPU/MEM은 내림차순이다.

### 4.3 상세 포커스 — 탭 공통 (Info, Stats, Procs, YAML)

| 키 | 설명 |
| :--- | :--- |
| `j`/`k`, `↑`/`↓`, `PgUp`/`PgDn`, `g`/`G` | 스크롤 |
| `v` | (Info) 환경변수 값 보이기/가리기 |
| `L` | (Info) Labels 섹션 펼치기/접기 |
| 목록 제어 키 (`s S r K u D p e`) | 목록에서 선택된 대상에 똑같이 동작한다 |

### 4.4 상세 포커스 — Logs 탭

| 키 | Action | 설명 |
| :--- | :--- | :--- |
| `j`/`k`, `↑`/`↓` | Down/Up | 1줄 스크롤 (위로 가면 FOLLOW 해제) |
| `Ctrl+u`/`Ctrl+d`, `PgUp`/`PgDn` | Half/PageUp/Down | |
| `g` | Top | 맨 위 (FOLLOW 해제) |
| `G`, `End` | Bottom | 맨 아래 + FOLLOW |
| `f` | ToggleFollow | |
| `/` | StartSearch | 검색 입력 |
| `n` / `N` | SearchNext / SearchPrev | |
| `t` | ToggleTimestamps | |
| `w` | ToggleWrap | |
| `h`/`l`, `←`/`→` | Left/Right | wrap이 꺼졌을 때 가로 스크롤 |
| `s` | SaveLog | 로그 저장 모달 (**Logs 탭에서는 `s`가 Start가 아니다**) |
| `x` | ClearLog | 화면 버퍼 지우기 |
| `e` | Shell | |

> Logs 탭에 포커스가 있을 때 `s`/`S`/`r` 등 제어 키는 다음과 같이 처리한다.
> - `s`는 저장에 쓰인다.
> - `S`, `r`, `K`는 컨테이너 제어로 동작한다.
> - Start는 목록으로 포커스를 옮긴 뒤 쓴다.
> - 푸터에도 이 맥락에서는 `Start`를 표시하지 않는다.

### 4.5 텍스트 입력 모드 (필터, 검색, 로그 저장 경로)

| 키 | 동작 |
| :--- | :--- |
| 문자 | 커서 위치에 삽입 (한글 입력 가능, 커서 위치는 표시 폭으로 계산) |
| `Backspace` | 커서 앞 문자 삭제 |
| `←`/`→`, `Home`/`End` | 커서 이동 |
| `Enter` | 확정: 필터는 그대로 유지, 검색은 매치 계산 후 첫 매치로 이동 |
| `Esc` | 취소: 필터는 비우고, 검색은 직전 질의로 되돌린다 |

필터는 **입력할 때마다 즉시** 적용된다 (FR-L07).

### 4.6 모달 공통

| 키 | 동작 |
| :--- | :--- |
| `Esc` | 닫기 (확인 모달이면 취소) |
| `j`/`k`, `↑`/`↓` | 항목 이동 / 스크롤 |
| `Tab`, `←`/`→` | 버튼 이동 (설정 모달에서 `←`/`→`는 값 변경) |
| `Enter` | 선택 / 확정 |

---

## 5. 마우스 (`input/mouse.rs`, `ui/hitmap.rs`)

### 5.1 HitMap

```rust
pub struct HitMap { entries: Vec<(Rect, HitTarget)>, modal_layer_from: Option<usize> }
pub enum HitTarget {
    Panel(Focus),                         // 패널 빈 곳을 클릭하면 포커스 이동
    ListRow(TreeSel),
    ListToggle(ProjectKey),               // ▾/▸ 기호 칸
    DetailTab(DetailTab),
    DetailScroll,                         // 상세 패널 본문 (휠 대상)
    Footer(Action),
    SummaryAlerts,                        // 요약 바의 ⚠ 배지
    ModalBackdrop,                        // 모달 바깥: 클릭을 흡수하고 아무 것도 하지 않음
    ModalScroll,
    DialogButton(usize),
    SettingsRow(usize),
    SettingsArrow { index: usize, delta: i8 },   // ◀ = -1, ▶ = +1
    JobRow(usize),
    SaveLogField(usize),
}
```
- `draw()`는 프레임마다 `HitMap`을 비우고 다시 채운다. 위젯을 그리는 함수가 자기 영역을 등록한다 (**M1부터 반드시** 등록한다. 마우스 처리는 M7에서 붙인다).
- 조회는 **나중에 등록된 항목부터** 한다 (위에 그려진 것이 우선).
- 모달이 열려 있으면 `modal_layer_from` 이후 항목만 조회한다. 모달은 먼저 `ModalBackdrop`(전체 화면)을 등록한다.
- 목록 행 영역은 스크롤 오프셋을 반영한 **실제로 보이는 행**만 등록한다.
- 푸터 항목의 위치는 문자열의 표시 폭(`unicode-width`)을 누적해서 계산한다.

### 5.2 동작 매핑

| 입력 | 위치 | Action |
| :--- | :--- | :--- |
| 왼쪽 클릭 | `ListRow(sel)` | `Select(sel)` + `Focus(List)` |
| 왼쪽 클릭 | `ListToggle(key)` | `ToggleExpand(key)` |
| 더블클릭 | `ListRow(Project)` | `ToggleExpand` |
| 더블클릭 | `ListRow(Container)` | `Select` → `OpenLogs` |
| 왼쪽 클릭 | `DetailTab(t)` | `SwitchTab(t)` + `Focus(Detail)` |
| 왼쪽 클릭 | `Panel(f)`, `DetailScroll` | `Focus(f)` |
| 왼쪽 클릭 | `Footer(a)` | `a` (키 입력과 같은 경로, 확인 모달 포함) |
| 왼쪽 클릭 | `SummaryAlerts` | `OpenHistory` |
| 왼쪽 클릭 | `DialogButton(i)` | `DialogButton(i)` (즉시 실행) |
| 왼쪽 클릭 | `SettingsRow(i)` | `SettingsSelect(i)` |
| 왼쪽 클릭 | `SettingsArrow{i,d}` | `SettingsChange{i,d}` |
| 왼쪽 클릭 | `JobRow(i)` | 작업 선택 |
| 왼쪽 클릭 | `ModalBackdrop` | 무시 (실수로 닫히는 것 방지) |
| 휠 위/아래 | 목록 | `Up`/`Down` (선택 1행 이동) |
| 휠 위/아래 | `DetailScroll`(Logs) | 3줄 스크롤. 위로 가면 FOLLOW 해제, 바닥에 닿으면 FOLLOW 재개 |
| 휠 위/아래 | `DetailScroll`(기타 탭), `ModalScroll` | 3줄 스크롤 |
| 오른쪽/가운데 클릭, 드래그 | – | Phase 1에서는 무시 |

- **더블클릭 판정**: 이전 왼쪽 `Down` 이벤트와 **같은 칸(col, row)**이고 **400ms 이내**면 더블클릭이다. 더블클릭이면 첫 클릭의 Action은 이미 실행된 상태이고, 두 번째 클릭에서 더블클릭 Action을 실행한다.
- 휠 이벤트는 커서 아래 영역에 적용한다. 포커스는 바꾸지 않는다.
- 모든 마우스 처리는 `mouse_enabled == true`일 때만 한다. 캡처를 해제하면 이벤트 자체가 오지 않는다.

---

## 6. 푸터 (`ui/footer.rs`)

맥락별 항목 목록이다. 형식은 `키 라벨`이고 항목 사이는 공백 2칸이다. 폭이 모자라면 **오른쪽부터** 빼되, `? Help`와 `q Quit`은 항상 남긴다.

| 맥락 | 항목 (왼쪽부터 우선순위 순) |
| :--- | :--- |
| 목록 / 컨테이너 선택 | `s Start` `S Stop` `r Restart` `e Shell` `⏎ Logs`(Enter) `K Kill` `/ Filter` `o Sort` `, Settings` `? Help` `q Quit` |
| 목록 / 프로젝트 선택 | `s Start` `S Stop` `r Restart` `u Up` `D Down` `p Pull` `y YAML` `/ Filter` `, Settings` `? Help` `q Quit` |
| 상세 / Logs | `G Follow` `/ Search` `n/N Next` `t Time` `w Wrap` `s Save` `x Clear` `z Zoom` `Esc Back` `? Help` |
| 상세 / 기타 탭 | `Tab List` `[ ] Tab` `z Zoom` `v Reveal`(Info) `? Help` `q Quit` |
| 모달 | 각 모달 하단 안내를 쓴다 (3절 와이어프레임) |

- 현재 실행할 수 없는 항목(예: 실행 중이 아닌 컨테이너의 `e Shell`)은 dim으로 표시한다. 클릭하면 사유 토스트를 띄운다.
- 각 항목은 `HitTarget::Footer(Action)`으로 등록한다.

---

## 7. 테마 (`ui/theme.rs`)

| 용도 | 색 (256색) | NO_COLOR일 때 |
| :--- | :--- | :--- |
| running / 성공 | Green | 기호만 (`●`, `✔`) |
| paused / restarting / 경고 | Yellow | 기호만 (`◐`, `⚠`) |
| exited / 비활성 | DarkGray | 기호 `○` |
| dead / unhealthy / 오류 | Red | 기호 `✕`, `✖` |
| 포커스 테두리 | Cyan | 굵은 테두리 (`BorderType::Thick`) |
| 선택 행 | 반전 (`Modifier::REVERSED`) | 반전 |
| 검색 매치 / 현재 매치 | 반전 / Yellow 배경 + Black | 반전 / 반전 + 밑줄 |

- 환경변수 `NO_COLOR`가 있으면(값과 상관없이) 색을 쓰지 않는다 (NFR-09). 로그 ANSI도 strip으로 처리한다.
- 배경색은 지정하지 않는다 (터미널 기본 배경 유지).

---

## 8. 한글 표시 (NFR-12)

- 폭을 계산하는 모든 곳에서 `unicode-width`의 `UnicodeWidthStr::width`를 쓴다. 다음 함수는 `text.rs`에 둔다.
  - `truncate_width(s: &str, max: usize) -> Cow<str>`: 폭 초과 시 `…`(폭 1)를 포함해 `max` 이하로 자른다. 2칸 문자가 경계에 걸치면 그 문자를 빼고 공백 1칸을 채운다.
  - `pad_width(s, w)`: 오른쪽을 공백으로 채운다.
- 영어 라벨 기준 고정 폭 열(STATE 14 등)은 한국어 라벨에도 그대로 쓴다. 열 **헤더**가 넘치면 자른다.
- 80×24 레이아웃 스냅샷 테스트를 **en과 ko 두 언어 모두** 둔다 (04-implementation-plan 4.3절).

---

## 9. 메시지 형식
- 숫자·시간 표기는 언어와 상관없이 같게 한다 (`1.2s`, `120.5MiB`, `11:20:31`).
- 매개변수가 있는 문구는 `{name}` 자리표시자를 쓴다. `trf(Key, &[("name", value)])`로 바꿔 넣는다.
- Docker가 준 원문(상태 문자열, 에러 원문, 로그, compose 출력)은 번역하지 않는다 (FR-S05).

---

## 10. 다국어 키 목록 (`i18n/`)

### 10.1 구조

```rust
define_keys! {            // enum Key { ... } 와 const ALL: &[Key] 를 함께 생성
    AppName, SumProjects, ...
}
pub enum Lang { En, Ko }
pub fn tr(lang: Lang, key: Key) -> &'static str {
    match lang { Lang::Ko => ko::get(key).unwrap_or_else(|| en::get(key)), Lang::En => en::get(key) }
}
// en::get: match key { ... }  — 모든 키를 빠짐없이 매치한다 (누락 시 컴파일 에러)
// ko::get: match key { ...; _ => None } — 누락되면 영어로 대체 (FR-S04)
```
- 테스트 `i18n_ko_complete`: `ALL`의 모든 키에 대해 `ko::get(key).is_some()`인지 확인한다. Phase 1 릴리스 조건이다.
- 테스트 `i18n_placeholders_match`: 같은 키의 en/ko 문자열에 `{…}` 자리표시자 집합이 같은지 확인한다.

### 10.2 키 목록 (Phase 1)

> 키 이름은 `snake.dot` 표기를 그대로 쓴다. enum 이름은 이를 PascalCase로 바꾼 것이다 (예: `sum.projects` → `SumProjects`). 아래 목록에 없는 문구가 필요해지면 같은 규칙으로 키를 추가하고, en/ko를 **둘 다** 채운다.

**요약 바 / 공통**

| 키 | en | ko |
| :--- | :--- | :--- |
| `sum.projects` | Projects {n} | 프로젝트 {n} |
| `sum.running` | Running {r}/{t} | 실행 {r}/{t} |
| `sum.cpu` | CPU {pct} ({cores} cores) | CPU {pct} ({cores}코어) |
| `sum.mem` | MEM {used} / {total} | 메모리 {used} / {total} |
| `common.ok` | OK | 확인 |
| `common.cancel` | Cancel | 취소 |
| `common.close` | Close | 닫기 |
| `common.yes` | Yes | 예 |
| `common.no` | No | 아니요 |
| `common.on` | On | 켜짐 |
| `common.off` | Off | 꺼짐 |
| `common.none` | (none) | (없음) |

**목록**

| 키 | en | ko |
| :--- | :--- | :--- |
| `list.title` | Projects | 프로젝트 |
| `list.col_name` | NAME | 이름 |
| `list.col_state` | STATE | 상태 |
| `list.col_cpu` | CPU | CPU |
| `list.col_mem` | MEM | 메모리 |
| `list.col_ports` | PORTS | 포트 |
| `list.standalone` | Standalone | 단독 컨테이너 |
| `list.down` | (down) | (내려감) |
| `list.oneoff` | (run) | (일회성) |
| `list.empty` | No containers | 컨테이너가 없습니다 |
| `list.no_match` | No match for "{q}" | "{q}"와 일치하는 항목 없음 |
| `list.sort` | Sort: {key} | 정렬: {key} |
| `sort.name` | name | 이름 |
| `sort.status` | status | 상태 |
| `sort.cpu` | CPU | CPU |
| `sort.mem` | memory | 메모리 |

**상세 탭**

| 키 | en | ko |
| :--- | :--- | :--- |
| `detail.title` | Detail | 상세 |
| `tab.info` | Info | 정보 |
| `tab.logs` | Logs | 로그 |
| `tab.stats` | Stats | 리소스 |
| `tab.procs` | Procs | 프로세스 |
| `tab.yaml` | YAML | YAML |
| `info.name` | Name | 이름 |
| `info.image` | Image | 이미지 |
| `info.status` | Status | 상태 |
| `info.created` | Created | 생성 |
| `info.started` | Started | 시작 |
| `info.restart` | Restart policy | 재시작 정책 |
| `info.command` | Command | 명령 |
| `info.workdir` | Working dir | 작업 디렉터리 |
| `info.user` | User | 사용자 |
| `info.project` | Project | 프로젝트 |
| `info.service` | Service | 서비스 |
| `info.ports` | Ports | 포트 |
| `info.mounts` | Mounts | 마운트 |
| `info.networks` | Networks | 네트워크 |
| `info.env` | Environment | 환경변수 |
| `info.env_hint` | (v: reveal) | (v: 값 보기) |
| `info.labels` | Labels | 라벨 |
| `info.labels_hint` | (L: expand) | (L: 펼치기) |
| `info.loading` | Loading… | 불러오는 중… |
| `info.error` | Failed to load details: {err} | 상세 정보를 불러오지 못했습니다: {err} |
| `proj.workdir` | Directory | 디렉터리 |
| `proj.files` | Compose files | Compose 파일 |
| `proj.missing` | missing | 없음 |
| `proj.services` | Services | 서비스 |
| `proj.compose_ok` | Compose actions available | Compose 작업 가능 |
| `proj.compose_unavailable` | Compose actions unavailable: {reason} | Compose 작업 불가: {reason} |
| `stats.cpu` | CPU | CPU |
| `stats.mem` | Memory | 메모리 |
| `stats.net` | Network rx / tx | 네트워크 수신 / 송신 |
| `stats.block` | Block read / write | 디스크 읽기 / 쓰기 |
| `stats.pids` | PIDs | 프로세스 수 |
| `stats.disabled` | Resource stats are disabled in settings | 설정에서 리소스 통계가 꺼져 있습니다 |
| `stats.not_running` | Container is not running | 컨테이너가 실행 중이 아닙니다 |
| `procs.not_running` | Container is not running | 컨테이너가 실행 중이 아닙니다 |
| `yaml.read_error` | Cannot read {path}: {err} | {path} 파일을 읽을 수 없습니다: {err} |
| `yaml.truncated` | (truncated at 1 MiB) | (1 MiB에서 잘림) |

**로그**

| 키 | en | ko |
| :--- | :--- | :--- |
| `logs.title` | Logs: {name} | 로그: {name} |
| `logs.follow` | FOLLOW | 따라가기 |
| `logs.paused` | PAUSED +{n} | 일시정지 +{n} |
| `logs.loading` | Loading logs… | 로그를 불러오는 중… |
| `logs.ended` | stream ended | 스트림 종료 |
| `logs.reconnected` | restarted | 재시작됨 |
| `logs.cleared` | Log view cleared | 로그 화면을 지웠습니다 |
| `search.prompt` | Search | 검색 |
| `search.matches` | match {i}/{n} | 일치 {i}/{n} |
| `search.no_match` | No match | 일치 항목 없음 |
| `search.wrapped` | Search wrapped | 처음부터 다시 검색 |
| `filter.prompt` | Filter | 필터 |
| `filter.active` | Filter: {q} (Esc to clear) | 필터: {q} (Esc로 해제) |
| `save.title` | Save logs | 로그 저장 |
| `save.container` | Container | 컨테이너 |
| `save.source` | Source | 범위 |
| `save.buffer` | Buffer ({n} lines) | 화면 버퍼 ({n}줄) |
| `save.full` | Full log | 전체 로그 |
| `save.path` | Path | 경로 |
| `save.timestamps` | Timestamps | 타임스탬프 |
| `save.save` | Save | 저장 |
| `save.overwrite` | Overwrite | 덮어쓰기 |
| `save.done` | Saved logs to {path} | 로그를 {path}에 저장했습니다 |
| `save.failed` | Failed to save logs: {err} | 로그 저장 실패: {err} |

**작업 / 확인**

| 키 | en | ko |
| :--- | :--- | :--- |
| `op.start` | Start | 시작 |
| `op.stop` | Stop | 중지 |
| `op.restart` | Restart | 재시작 |
| `op.kill` | Kill | 강제 종료 |
| `op.up` | Up | 올리기 |
| `op.down` | Down | 내리기 |
| `op.pull` | Pull | 이미지 받기 |
| `op.shell` | Shell | 셸 |
| `confirm.stop_container` | Stop container "{name}"? | 컨테이너 "{name}"을(를) 중지할까요? |
| `confirm.restart_container` | Restart container "{name}"? | 컨테이너 "{name}"을(를) 재시작할까요? |
| `confirm.kill_container` | Force kill container "{name}"? Unsaved data may be lost. | 컨테이너 "{name}"을(를) 강제 종료할까요? 저장되지 않은 데이터가 손실될 수 있습니다. |
| `confirm.project_op` | {op} all containers in project "{name}"? | 프로젝트 "{name}"의 모든 컨테이너를 {op}할까요? |
| `confirm.project_list` | ({n} containers: {list}) | (컨테이너 {n}개: {list}) |
| `confirm.more` | and {n} more | 외 {n}개 |
| `confirm.down` | Run "docker compose down" for "{name}"? Containers and networks will be removed (volumes are kept). | "{name}"에 "docker compose down"을 실행할까요? 컨테이너와 네트워크가 삭제됩니다(볼륨은 유지). |
| `confirm.up` | Run "docker compose up -d" for "{name}"? | "{name}"에 "docker compose up -d"를 실행할까요? |
| `confirm.pull` | Pull latest images for "{name}"? Running containers are not restarted. | "{name}"의 최신 이미지를 받을까요? 실행 중인 컨테이너는 재시작되지 않습니다. |
| `confirm.quit_jobs` | {n} operation(s) still running. Quit and cancel them? | 실행 중인 작업이 {n}개 있습니다. 종료하고 작업을 취소할까요? |
| `confirm.reset_settings` | Reset all settings to defaults? | 모든 설정을 기본값으로 되돌릴까요? |
| `job.title` | Operations | 작업 |
| `job.running` | running | 실행 중 |
| `job.ok` | ok | 완료 |
| `job.failed` | failed | 실패 |
| `job.cancelled` | cancelled | 취소됨 |
| `job.busy` | Another operation is running on {name} | {name}에서 다른 작업이 실행 중입니다 |
| `job.done` | {op} {name} ({dur}) | {name} {op} 완료 ({dur}) |
| `job.fail` | {op} {name} failed: {err} — J: show output | {name} {op} 실패: {err} — J: 출력 보기 |
| `job.cancel_hint` | c Cancel job | c 작업 취소 |

**토스트 / 상태**

| 키 | en | ko |
| :--- | :--- | :--- |
| `toast.select_container` | Select a container | 컨테이너를 선택하세요 |
| `toast.select_project` | Select a compose project | Compose 프로젝트를 선택하세요 |
| `toast.not_running` | Container is not running | 컨테이너가 실행 중이 아닙니다 |
| `toast.compose_unavailable` | docker compose is not available | docker compose를 사용할 수 없습니다 |
| `toast.docker_cli_missing` | docker CLI not found in PATH | PATH에서 docker CLI를 찾을 수 없습니다 |
| `toast.files_missing` | Compose files not found: {path} | Compose 파일이 없습니다: {path} |
| `toast.ghost_only_up` | Project is down — only Up is available | 내려간 프로젝트입니다 — 올리기만 가능합니다 |
| `toast.container_gone` | Container no longer exists | 컨테이너가 더 이상 존재하지 않습니다 |
| `toast.disconnected` | Not connected to Docker | Docker에 연결되어 있지 않습니다 |
| `toast.mouse_on` | Mouse enabled | 마우스 켜짐 |
| `toast.mouse_off` | Mouse disabled — terminal text selection available | 마우스 꺼짐 — 터미널 텍스트 선택 가능 |
| `conn.connecting` | Connecting to Docker… | Docker에 연결 중… |
| `conn.retrying` | Disconnected from Docker — retrying in {s}s | Docker 연결 끊김 — {s}초 후 재시도 |
| `conn.connected` | Connected to Docker {ver} | Docker {ver}에 연결됨 |

**알림 / 이력**

| 키 | en | ko |
| :--- | :--- | :--- |
| `history.title` | History | 작업 이력 |
| `history.empty` | No activity yet | 아직 기록이 없습니다 |
| `alert.died` | {name} died (exit {code}) | {name} 비정상 종료 (exit {code}) |
| `alert.oom` | {name} was killed: out of memory | {name}이(가) 메모리 부족으로 종료됨 |
| `alert.unhealthy` | {name} is unhealthy | {name} 상태 이상(unhealthy) |
| `alert.recovered` | {name} is healthy again | {name} 정상(healthy)으로 복구됨 |

**셸**

| 키 | en | ko |
| :--- | :--- | :--- |
| `shell.banner` | [dcm] {name}: type "exit" to return to dcm | [dcm] {name}: "exit"를 입력하면 dcm으로 돌아갑니다 |
| `shell.press_enter` | [dcm] Press Enter to return | [dcm] Enter를 누르면 돌아갑니다 |
| `shell.exited` | Shell exited ({code}) | 셸 종료 ({code}) |
| `shell.failed` | Failed to start shell: {err} | 셸 실행 실패: {err} |

**설정**

| 키 | en | ko |
| :--- | :--- | :--- |
| `settings.title` | Settings | 환경설정 |
| `settings.language` | Language | 언어 |
| `settings.mouse` | Mouse support | 마우스 지원 |
| `settings.refresh` | Refresh interval | 새로고침 주기 |
| `settings.stats` | Resource stats | 리소스 통계 |
| `settings.log_tail` | Log tail lines | 초기 로그 줄 수 |
| `settings.log_buffer` | Log buffer lines | 로그 버퍼 줄 수 |
| `settings.log_ts` | Log timestamps | 로그 타임스탬프 |
| `settings.log_wrap` | Log wrap | 로그 줄바꿈 |
| `settings.log_ansi` | Log colors | 로그 색상 |
| `settings.ansi_render` | Render | 표시 |
| `settings.ansi_strip` | Strip | 제거 |
| `settings.shell` | Shell | 셸 |
| `settings.shell_custom` | custom: {list} | 사용자 지정: {list} |
| `settings.pass_term` | Pass TERM to shell | 셸에 TERM 전달 |
| `settings.mask` | Mask secrets | 비밀값 가리기 |
| `settings.oneoff` | Show one-off containers | 일회성 컨테이너 표시 |
| `settings.reset` | Reset to defaults | 기본값으로 초기화 |
| `settings.saved` | Saved to {path} | {path}에 저장됨 |
| `settings.save_failed` | Failed to save settings: {err} | 설정 저장 실패: {err} |
| `config.parse_error` | Config file is invalid, using defaults: {err} | 설정 파일 오류로 기본값을 사용합니다: {err} |
| `config.adjusted` | Some config values were adjusted (see log) | 일부 설정 값이 보정되었습니다 (로그 참고) |
| `lang.en` | English | English |
| `lang.ko` | 한국어 | 한국어 |

**도움말 / 기타**

| 키 | en | ko |
| :--- | :--- | :--- |
| `help.title` | Help | 도움말 |
| `help.global` | Global | 전역 |
| `help.list` | Project list | 프로젝트 목록 |
| `help.logs` | Log view | 로그 보기 |
| `help.detail` | Detail panel | 상세 패널 |
| `help.mouse` | Mouse | 마우스 |
| `help.mouse_select_tip` | To select text: Shift+drag, or press M to disable mouse | 텍스트 선택: Shift+드래그, 또는 M으로 마우스 끄기 |
| `help.config_path` | Config file: {path} | 설정 파일: {path} |
| `help.log_path` | Log file: {path} | 로그 파일: {path} |
| `ui.too_small` | Terminal too small: {w}×{h} (need 80×24) | 터미널이 너무 작습니다: {w}×{h} (80×24 이상 필요) |
| `act.*` | 푸터·도움말의 액션 라벨: `act.start` Start/시작, `act.stop` Stop/중지, `act.restart` Restart/재시작, `act.kill` Kill/강제종료, `act.shell` Shell/셸, `act.logs` Logs/로그, `act.filter` Filter/필터, `act.sort` Sort/정렬, `act.settings` Settings/설정, `act.help` Help/도움말, `act.quit` Quit/종료, `act.up` Up/올리기, `act.down` Down/내리기, `act.pull` Pull/받기, `act.yaml` YAML/YAML, `act.follow` Follow/따라가기, `act.search` Search/검색, `act.next` Next/다음, `act.time` Time/시간, `act.wrap` Wrap/줄바꿈, `act.save` Save/저장, `act.clear` Clear/지우기, `act.zoom` Zoom/확대, `act.back` Back/뒤로, `act.list` List/목록, `act.tab` Tab/탭, `act.reveal` Reveal/값 보기 | |

### 10.3 시작 전 메시지 (stderr, TUI 진입 전)

| 키 | en | ko |
| :--- | :--- | :--- |
| `start.socket_missing` | Docker socket not found at {path}. Is the Docker daemon running? | Docker 소켓 {path}이(가) 없습니다. Docker 데몬이 실행 중인지 확인하세요. |
| `start.permission` | Permission denied on {path}. Run: sudo usermod -aG docker $USER (then log in again) | {path} 접근 권한이 없습니다. sudo usermod -aG docker $USER 실행 후 다시 로그인하세요. |
| `start.unsupported_host` | Remote Docker hosts are not supported (DOCKER_HOST={host}) | 원격 Docker 호스트는 지원하지 않습니다 (DOCKER_HOST={host}) |
| `start.other` | Failed to connect to Docker: {err} (try --log-level debug) | Docker 연결 실패: {err} (--log-level debug로 자세히 확인) |
