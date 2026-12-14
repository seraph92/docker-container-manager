# 04. 구현 계획서 — Codex 작업 지침, 마일스톤, 테스트

| 항목 | 내용 |
| :--- | :--- |
| 문서 단계 | 설계 (Design) — 구현 인계 |
| 대상 | 구현 담당 Codex |
| 입력 | `01-analysis.md`, `02-design.md`, `03-ui-spec.md` |

---

## 1. Codex 작업 지침

### 1.1 문서 우선순위
1. 문서끼리 충돌하면 다음 순서를 따른다: `03-ui-spec.md`(화면·키·문구) > `02-design.md`(구조·동작) > `01-analysis.md`(요구사항 배경).
2. 문서에 없는 세부 사항은 가장 단순하게 구현하고, 아래 1.3의 편차 기록에 남긴다.
3. "**반드시**"로 표시된 결정은 바꾸지 않는다. 다음이 그런 결정이다.
   - `EventStream` 금지와 InputThread 사용
   - 단방향 데이터 흐름 (`update`는 I/O 없음)
   - 프로젝트 작업은 Compose CLI, 컨테이너 작업은 Engine API
   - HitMap을 M1부터 등록
   - 모든 종료 경로에서 터미널 복구

### 1.2 코드 규칙
- `cargo fmt`와 `cargo clippy --all-targets -- -D warnings`를 통과해야 한다.
- 테스트 코드가 아닌 곳에서 `unwrap()`/`expect()`는 "논리적으로 불가능한 경우"에만 쓰고 주석으로 사유를 남긴다.
- **화면에 보이는 문자열은 모두 i18n 키**로 출력한다. 하드코딩된 영어 문구는 리뷰에서 반려한다. 예외는 앱 이름 `dcm`, 기호, 숫자 단위뿐이다.
- bollard 타입은 `src/docker/` 밖으로 내보내지 않는다.
- stdout/stderr에 직접 출력하는 것은 금지한다. 예외는 TUI 진입 전 시작 에러와 셸 진입 안내 문구뿐이다.
- 새 의존성을 추가하면 `02-design.md` 3.1 표에 행을 추가한다.

### 1.3 편차 기록
설계와 다르게 구현한 내용은 `docs/05-implementation-notes.md`에 다음 형식으로 남긴다.

```
## <날짜> <마일스톤> <요약>
- 설계 위치: 02-design.md 5.5
- 변경 내용:
- 이유:
```

### 1.4 각 마일스톤의 완료 조건 (Definition of Done)
- 해당 마일스톤의 수용 기준(AC)을 모두 만족한다.
- `cargo build --release`, fmt, clippy, `cargo test`가 통과한다.
- 새로 만든 순수 함수에는 단위 테스트가 있다.
- 새로 추가한 i18n 키는 en/ko를 모두 채웠다 (`i18n_ko_complete` 테스트 통과).
- 수동 검증이 필요한 AC는 확인한 결과를 `docs/05-implementation-notes.md`의 "검증 기록"에 남긴다.

---

## 2. 마일스톤

순서대로 진행한다. 각 마일스톤이 끝나면 앱은 실행 가능한 상태여야 한다.

### M0. 뼈대 — 터미널, 설정, 다국어, 입력 스레드
**범위**
- `Cargo.toml` (02-design 3.1), 모듈 골격 (3.2)
- `cli.rs`, `config.rs` (로드/검증/원자적 저장), 로깅 (8.3)
- `i18n` 골격: `define_keys!`, `tr`, `trf`. 우선 M0에 필요한 키만 넣는다.
- `terminal.rs`: enter, leave, panic hook, Guard
- `input/mod.rs`: InputThread (Pause/Resume까지 이 단계에서 완성)
- `app/` 루프 골격: 빈 화면에 요약 바·상태줄·푸터 자리 표시, `q`/`Ctrl+C` 종료
- `ui/hitmap.rs`의 자료구조, 크기 부족 안내 화면

**AC**
1. `dcm --version`이 버전을 출력한다.
2. `dcm`을 실행한 뒤 `q`를 누르면 종료되고, 터미널이 원래 상태로 돌아온다 (프롬프트 정상, 입력 에코 정상).
3. `DCM_DEBUG_PANIC=1 dcm`: 패닉 메시지가 정상 터미널에 출력되고, 마우스나 raw mode가 남지 않는다.
4. 다른 터미널에서 `kill -TERM <pid>`를 보내면 정상 종료되고 터미널이 복구된다.
5. 창 크기를 79×24로 줄이면 크기 부족 안내가 나오고, 다시 키우면 원래 화면으로 돌아온다.
6. 설정 파일이 없으면 파일을 만들지 않는다. 문법이 틀린 파일이면 기본값으로 실행되고 토스트가 뜬다.
7. 단위 테스트: config 검증/보정, 원자적 저장(tempfile), `trf` 자리표시자 치환, i18n 완전성 테스트 2종.

### M1. Docker 연결과 목록
**범위**
- `DockerApi` trait, `BollardDocker` (연결, 협상, list, events, ping, engine_info)
- 시작 에러 메시지 (02-design 5.2)
- `convert.rs`, `group.rs`, Inventory worker (이벤트, 디바운스, 주기 재조회, 재연결)
- `app/tree.rs`: 평탄화, 펼침/접기, 선택 유지, 필터, 정렬 (CPU/MEM 정렬은 M2에서 값이 생긴다)
- `ui/list.rs`, `ui/summary.rs`(CPU/MEM 제외), 상태줄의 연결 상태
- ghost 프로젝트 (FR-L10)
- **HitMap 등록**: 목록 행, 토글, 패널, 푸터

**AC**
1. 테스트 환경에서 `demo-stack` 프로젝트 아래에 `sample-api`가 보인다.
2. `docker run -d --name t1 alpine sleep 600`을 실행하면 1초 안에 Standalone 그룹에 `t1`이 나타난다. `docker rm -f t1`을 하면 1초 안에 사라진다.
3. `docker stop sample-api`를 하면 상태가 Exited로 바뀌고 요약 바의 실행 수가 갱신된다.
4. `sudo systemctl restart docker` 중에는 끊김 배너가 뜨고, 데몬이 복구된 뒤 30초 안에 자동으로 재연결된다.
5. 소켓 권한 오류(`--socket /root/x.sock` 등)와 `DOCKER_HOST=tcp://x`일 때 각각 해당 시작 메시지가 출력되고 종료 코드 1로 끝난다.
6. 필터 `/sample`를 입력하면 일치하는 항목만 남고, `Esc`를 누르면 해제된다.
7. 프로젝트를 `docker compose down`한 뒤 목록에 `(down)`으로 남는다.
8. 단위 테스트: `group()` (oneoff, 다중 config_files, 파일 없음, ghost 병합), events 변환, 트리 평탄화·선택 유지·필터, 목록 행 렌더 스냅샷 (80×24, en/ko).

### M2. 리소스 모니터링
**범위**
- StatsSupervisor, StatsStore, `compute()`
- 목록의 CPU/MEM 열, 프로젝트 합계, 요약 바 합계 (FR-O01 완성)
- 상세 패널 틀 (탭 헤더, 탭 전환, 확대 `z`, 포커스 전환)
- Stats 탭 (sparkline, 수치)
- 설정 `stats_enabled` 반영

**AC**
1. 부하 컨테이너(`docker run -d --name burn alpine sh -c 'while :; do :; done'`)의 CPU%가 같은 시점 `docker stats --no-stream` 값과 **±5%p** 이내로 맞는다.
2. 메모리 사용량이 `docker stats` 값과 **±5%** 이내로 맞는다 (cgroup v2 계산식).
3. 컨테이너를 중지하면 stats 태스크가 정리된다. 컨테이너를 10번 시작/중지한 뒤에도 태스크 수가 늘어나지 않는다 (debug 로그로 확인).
4. 단위 테스트: `compute()`를 `tests/fixtures/stats/*.json`(실제 응답 캡처 — 첫 샘플, 일반, `inactive_file` 있음/없음, limit 0)으로 검증한다.

### M3. 제어, 작업, 이력, 알림
**범위**
- Engine 작업 (start/stop/restart/kill), Compose 작업 (start/stop/restart/up/down/pull)
- `compose.rs` 명령 빌더, JobRunner, 잠금, 취소
- 확인 모달, Jobs 모달, History 모달
- 토스트, 행 스피너, `expected_stops`, 알림 규칙 (02-design 6.5)
- CLI 사용 가능 여부 확인 (5.8), 사전 조건별 비활성화·사유 토스트
- 푸터 맥락별 항목 (03-ui-spec 6), 실행 불가 항목 dim

**AC**
1. 컨테이너 Stop을 누르면 확인 모달이 뜨고, 확정하면 스피너가 돈다. 끝나면 상태가 갱신되고 성공 토스트와 이력이 남는다.
2. 프로젝트 Restart를 하면 Jobs 모달에 compose 명령줄과 출력이 실시간으로 표시되고, 끝나면 종료 코드로 성공/실패가 판정된다.
3. Pull을 실행하는 도중 같은 프로젝트에서 Stop을 누르면 `job.busy` 토스트가 뜨고 거부된다.
4. 실행 중인 Pull을 Jobs 모달에서 `c`로 취소하면 `Cancelled`가 된다.
5. compose 파일을 옮겨 둔 프로젝트는 프로젝트 작업이 비활성화되고, 이유가 토스트로 표시된다. 컨테이너 작업은 계속 쓸 수 있다.
6. 사용자가 Stop한 컨테이너에는 die 알림이 뜨지 않는다. 테스트 스택의 `crasher` 서비스가 스스로 죽으면 알림이 뜨고, 요약 바 배지가 증가한다.
7. `oom` 서비스에서 OOM 알림이 뜬다.
8. `q`를 누를 때 실행 중인 작업이 있으면 확인 모달이 뜬다.
9. 단위 테스트: compose 명령 빌더 (파일 0/1/2개, `--socket` 지정), 잠금 판정, 알림 규칙 (expected_stops 60초, 30초 중복 억제), 확인 모달 기본 버튼.

### M4. 로그 뷰
**범위**
- LogWorker, LineAssembler, `sanitize_ansi`, LogBuffer, 검색
- 로그 탭 UI (FOLLOW/PAUSED, wrap, 가로 스크롤, 타임스탬프, stderr 표시, ANSI 렌더/제거)
- 로그 저장 모달 (Buffer/Full), 화면 지우기
- 세션 번호로 묵은 배치 버리기, 30초 버퍼 보관, 자동 재연결

**AC**
1. `logger` 서비스 로그가 실시간으로 표시된다. 위로 스크롤하면 `PAUSED +N`으로 바뀌고, `G`를 누르면 FOLLOW로 돌아온다.
2. 다른 컨테이너를 선택하면 이전 스트림이 끝나고(debug 로그), 새 컨테이너의 로그만 표시된다 (섞이지 않음).
3. `/err` 검색 뒤 `n`/`N`으로 이동하면 매치가 하이라이트되고 `match i/n`이 표시된다.
4. `tty` 서비스(TTY 모드)와 `ansi` 서비스(색상 출력) 로그가 화면을 깨뜨리지 않는다. `ansi` 설정을 strip으로 바꾸면 색이 사라진다.
5. `yes | head -c 50M` 수준의 고속 로그 컨테이너를 열어도 키 입력이 계속 반응한다. 버퍼는 상한을 지킨다.
6. 로그를 저장하면 파일이 `0600` 권한으로 만들어지고 내용이 plain 텍스트다.
7. 컨테이너를 재시작하면 `── restarted ──` 구분선 뒤로 로그가 이어진다 (중복 줄 없음).
8. 3분 넘게 follow해도 스트림이 끊기지 않는다 (bollard 타임아웃 확인, 02-design 5.2).
9. 단위 테스트: LineAssembler (청크 경계, `\r`, 16 KiB 자르기, 끝 조각 처리), `sanitize_ansi` (SGR 보존, 커서 이동 제거, 탭), LogBuffer (cap, seq, 매치 정리), 스마트 케이스 검색, wrap 높이 계산.

### M5. 상세 탭 (Info, Procs, YAML)
**범위**
- DetailFetcher (inspect, top 2초 주기, YAML 읽기), LRU 캐시
- Info 탭 (컨테이너/프로젝트), 환경변수 마스킹·`v` 토글, Labels 펼치기
- Procs 탭, YAML 탭

**AC**
1. 컨테이너 Info 탭에 포트, 마운트, 네트워크, 환경변수가 표시된다. 키에 `PASSWORD`가 들어간 값은 `••••••`로 가려지고, `v`를 누르면 보인다. 다른 항목을 선택하면 다시 가려진다.
2. Procs 탭이 2초마다 갱신된다. 탭을 벗어나면 top 요청이 멈춘다 (debug 로그).
3. `demo-stack` 프로젝트의 YAML 탭에 `/srv/demo-stack/docker-compose.yml` 내용이 줄 번호와 함께 표시된다.
4. 단위 테스트: 마스킹 패턴 판정, env 분리(값에 `=` 포함), YAML 1 MiB 자르기.

### M6. 셸 진입
**범위**
- `shell.rs`, `Effect::RunShell` 실행 절차 (02-design 7.3)

**AC**
1. `bash` 서비스에서 `e`를 누르면 bash에 들어간다. `exit`하면 TUI가 손상 없이 복구된다 (화면 전체 다시 그림, 키 입력 정상).
2. `logger`(alpine) 서비스에서는 `sh`로 들어간다.
3. `noshell`(pause 이미지) 서비스에서는 docker 오류 메시지와 `Press Enter to return`이 보이고, Enter를 누르면 TUI로 돌아와서 실패가 이력에 남는다.
4. 셸 안에서 입력한 키가 하나도 빠지지 않는다. 빠르게 `ls -la /`를 10번 타이핑해도 그대로 입력된다. 셸에서 돌아온 직후 dcm이 의도치 않은 동작을 하지 않는다.
5. 마우스가 켜진 상태에서 셸에 들어가 마우스를 움직여도 셸에 이스케이프 문자열이 찍히지 않는다.
6. SSH 세션(`ssh localhost`)에서도 1~5가 성립한다.

### M7. 마우스
**범위**
- `input/mouse.rs`: hit-test, 더블클릭, 휠
- 모든 모달·탭·푸터·설정 항목의 HitMap 등록 점검
- `M` 토글, `--no-mouse`

**AC**
1. 03-ui-spec 5.2 표의 모든 행이 동작한다.
2. 목록을 스크롤한 상태에서 클릭해도 올바른 행이 선택된다. 한글 이름의 컨테이너에서도 마찬가지다.
3. 모달이 열려 있을 때 모달 바깥을 클릭해도 아무 일도 일어나지 않는다.
4. `M`으로 마우스를 끄면 터미널 텍스트를 드래그로 선택할 수 있다. 다시 켜면 클릭이 동작하고, 이 상태가 재실행 후에도 유지된다.
5. tmux 안에서 실행해도 크래시 없이 동작한다 (마우스 동작 여부는 tmux 설정에 따라 다름 — 결과만 기록).
6. 단위 테스트: HitMap 조회 우선순위, 모달 레이어 제한, 더블클릭 판정(시간·위치), 휠 → Action 매핑.

### M8. 환경설정 화면, 한국어 완성, 도움말
**범위**
- 설정 모달 (즉시 적용·저장, 초기화), 도움말 모달
- 한국어 문구 전체 (03-ui-spec 10.2), 시작 메시지 다국어
- 좁은 레이아웃(위아래 분할), NO_COLOR

**AC**
1. 첫 실행은 영어로 표시된다. 설정에서 `한국어`로 바꾸면 즉시 모든 문구가 바뀐다. 재실행 후에도 한국어가 유지된다 (분석서 9절 7번).
2. 설정 파일에 `language = "ko"`가 저장되어 있다. 설정 파일을 지우면 다시 영어로 돌아간다.
3. 한국어로 80×24, 100×30, 140×40 화면에서 표 정렬이 깨지지 않는다 (스냅샷 테스트).
4. `NO_COLOR=1 dcm` 실행 시 색 없이도 상태 기호로 구분할 수 있다.
5. `i18n_ko_complete` 테스트가 통과한다.

### M9. 안정화와 마무리
**범위**
- worker 재시작 감시 (02-design 9절), 성능 점검 (10절)
- `README.md` (설치·빌드·키맵 요약·설정 예시·문제 해결)
- 전체 수동 테스트 체크리스트 (5절) 수행

**AC**
1. 테스트 스택 30개 컨테이너(`docker compose up -d --scale logger=25`)에서 유휴 CPU가 10절 예산 안에 들어간다.
2. 분석서 9절의 수용 기준 1~8번이 모두 충족된다.
3. 5절 체크리스트의 모든 항목을 통과한다.

---

## 3. 테스트 스택 (`tests/fixtures/compose/dcm-test/compose.yml`)

```yaml
name: dcm-test
services:
  logger:            # stdout/stderr 구분, 고속 스크롤 (FR-G01~G04)
    image: alpine:3
    command: sh -c 'i=0; while :; do echo "out $$i"; echo "err $$i" >&2; i=$$((i+1)); sleep 0.2; done'
  tty:               # TTY 모드 로그 (Console 스트림)
    image: alpine:3
    tty: true
    command: sh -c 'i=0; while :; do printf "tty %d\r\n" $$i; i=$$((i+1)); sleep 1; done'
  ansi:              # ANSI 색상 (FR-G05)
    image: alpine:3
    command: sh -c 'while :; do printf "\033[31mred\033[0m \033[1;32mbold green\033[0m \033[2Kclear-line\n"; sleep 1; done'
  bash:              # bash 셸 진입 (FR-E01)
    image: debian:stable-slim
    command: sleep infinity
    environment:
      DB_PASSWORD: should-be-masked
      PLAIN_VALUE: visible
  noshell:           # 셸 없는 이미지 (FR-E04)
    image: registry.k8s.io/pause:3.10
  crasher:           # 비정상 종료 알림 (FR-H02)
    image: alpine:3
    command: sh -c 'sleep 15; exit 3'
    restart: "no"
  oom:               # OOM 알림
    image: alpine:3
    command: sh -c 'sleep 20; tail /dev/zero'
    mem_limit: 32m
    restart: "no"
  health:            # healthy ↔ unhealthy 전환
    image: alpine:3
    command: sh -c 'while :; do touch /tmp/ok; sleep 30; rm -f /tmp/ok; sleep 30; done'
    healthcheck:
      test: ["CMD", "test", "-f", "/tmp/ok"]
      interval: 5s
      retries: 1
  burn:              # CPU 부하 (M2 AC1) — 필요할 때만: docker compose --profile load up -d
    image: alpine:3
    command: sh -c 'while :; do :; done'
    profiles: ["load"]
```

실행: `docker compose -f tests/fixtures/compose/dcm-test/compose.yml up -d`, 정리: `... down`

---

## 4. 테스트 전략

### 4.1 단위 테스트 (`cargo test`, Docker 불필요)
| 대상 | 방법 |
| :--- | :--- |
| 순수 함수 (`group`, `compute`, LineAssembler, `sanitize_ansi`, LogBuffer, 검색, `truncate_width`, compose 명령 빌더, 설정 검증, 알림 규칙) | 일반 테스트 + fixture |
| `update()` | `AppState`를 만들어 `Msg`를 넣고, 상태와 반환된 `Effect`를 검증한다. 예: Stop → Confirm 모달 → DialogConfirm → `Effect::Job(Run(Engine Stop))` |
| keymap / mouse | `(맥락, 입력) → Action` 표 기반 테스트 |
| i18n | 완전성, 자리표시자 일치 |

### 4.2 Worker 테스트 (`FakeDocker`)
- `FakeDocker`는 `DockerApi`를 구현한다. 응답과 스트림을 `tokio::sync::mpsc`로 주입한다.
- 검증 항목:
  - Inventory 디바운스: 이벤트 10개를 연속으로 보내면 재조회가 1회만 일어난다.
  - 재연결 백오프: `tokio::time::pause()`로 시간을 진행시켜 확인한다.
  - StatsSupervisor 태스크 생성/정리
  - LogWorker 세션 전환

### 4.3 UI 스냅샷 (`ratatui::backend::TestBackend` + `insta`)
- 대상 화면: 메인(컨테이너 선택 / 프로젝트 선택), 로그(FOLLOW, 검색 중), 확인 모달, 설정 모달, 크기 부족 화면
- 크기 × 언어: {80×24, 120×30} × {en, ko}
- 스냅샷용 상태는 `tests/support/fixtures.rs`의 고정 데이터로 만든다. 시각과 스피너는 고정값으로 주입한다.

### 4.4 통합 테스트 (`tests/docker_it.rs`, `#[ignore]`)
- 실행: `cargo test -- --ignored` (3절 테스트 스택이 올라가 있어야 함)
- 항목: 실제 연결과 협상, list에서 dcm-test 프로젝트 그룹 확인, stats 수신, logs follow 3분 유지, compose restart 종료 코드

---

## 5. 수동 테스트 체크리스트 (M9, SSH 환경)

| # | 항목 | 관련 |
| :--- | :--- | :--- |
| 1 | `ssh localhost` 후 `dcm` 실행 → 목록 표시까지 1초 이내 | NFR-01, 10절 |
| 2 | 컨테이너/프로젝트 Start·Stop·Restart·Kill·Up·Down·Pull 각 1회 | FR-C01~C08 |
| 3 | 로그 follow / 스크롤 / 검색 / 저장 / 지우기 / 재시작 후 이어짐 | FR-G* |
| 4 | bash / sh / 셸 없음 각각 진입과 복귀 | FR-E* |
| 5 | 마우스: 클릭, 더블클릭, 휠, 푸터 클릭, 설정 클릭, 끄기 후 텍스트 선택 | FR-U* |
| 6 | 한국어 전환 → 재실행 유지 → 영어로 복귀 | FR-S* |
| 7 | Docker 데몬 재시작 중 동작 → 자동 재연결 | NFR-05 |
| 8 | SSH 연결 강제 종료(클라이언트 창 닫기) → 서버에 dcm 프로세스가 남지 않음 (`pgrep dcm`) | NFR-06 |
| 9 | `DCM_DEBUG_PANIC=1` → 터미널 복구 | NFR-06 |
| 10 | 79×24로 줄였다가 복구 | NFR-02 |
| 11 | crasher/oom/health 알림, 사용자가 Stop한 경우 알림 없음 | FR-H02 |
| 12 | `NO_COLOR=1` | NFR-09 |

---

## 6. 요구사항 추적표

| 요구사항 | 설계 위치 | 마일스톤 |
| :--- | :--- | :--- |
| FR-L01~L05 | 02 §4.1 그룹핑, 03 §3.2 | M1 |
| FR-L06 | 02 §5.3 | M1 |
| FR-L07, L08 | 02 §4.3 TreeState, 03 §4.2 | M1 (CPU/MEM 정렬은 M2) |
| FR-L10 | 02 §4.1 ghost | M1 |
| FR-O01 | 03 §1, §3.1 | M1 + M2 |
| FR-C01~C06, C08 | 02 §5.7, §6.3, 03 §3.7, §3.8 | M3 |
| FR-G01~G06 | 02 §5.5, 03 §3.4, §3.5 | M4 |
| FR-G09, G10 | 03 §3.5, §3.6 | M4 |
| FR-M01~M04 | 02 §4.2, §5.4, 03 §3.3 | M2 |
| FR-E01~E04 | 02 §7.2, §7.3 | M0 (입력 스레드), M6 |
| FR-I01~I03, I05 | 02 §5.6, 03 §3.3 | M5 |
| FR-I04 | 02 §5.6, 03 §3.3 | M5 |
| FR-H01, H02 | 02 §6.5, 03 §3.9 | M3 |
| FR-S01~S06 | 02 §8.2, 03 §3.10, §10 | M0 (골격), M8 |
| FR-U01~U06, U08 | 03 §5, §6 | M1 (HitMap 등록), M7 |
| NFR-01 | 02 §3.1 (release 프로필) | M0 |
| NFR-02 | 03 §2 | M0 |
| NFR-03, 04 | 02 §6.1, §10 | M0, M9 |
| NFR-05 | 02 §5.3, §6.4 | M1 |
| NFR-06 | 02 §7.1 | M0 |
| NFR-07 | 02 §11 | M3 |
| NFR-08 | 02 §8.3 | M0 |
| NFR-09 | 03 §7 | M8 |
| NFR-10 | 02 §2.1, §5.1, 04 §4 | 전체 |
| NFR-12 | 03 §8 | M1, M8 |
