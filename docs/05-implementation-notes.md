# 05. 구현 기록

## 2026-12-14 M0 모듈과 의존성
- 설계 위치: 02-design.md §3.1–3.2, §6, 03-ui-spec.md §10
- 변경 내용: 버전은 0.1.0으로 정했다. 현재 사용하는 모듈과 의존성부터 추가했다. 작은 AppState, Msg, Effect, update는 app/mod.rs에 두고 define_keys! 한 곳에서 en과 ko 모듈을 생성한다. 후속 기능의 의존성은 해당 단계에서 추가한다.
- 이유: 빈 모듈과 Cargo 미사용 의존성 경고를 피하고 번역을 함께 검토할 수 있다.

## 2026-12-14 M0 입력 스레드
- 설계 위치: 02-design.md §2.3, §7.2
- 변경 내용: 256개 입력 큐가 가득 차면 보내지 못한 이벤트를 보관하고 5ms 뒤 재시도한다. Pause와 Resume은 각각 요청마다 별도 응답 채널을 사용하고 최대 500ms 기다린다.
- 이유: blocking_send가 멈춰도 되는 상황과 달리 앱이 입력 소비를 중단한 동안에도 Pause와 Shutdown 처리가 필요하다. 요청별 채널은 늦은 응답이 다음 요청에 전달되는 일을 방지한다.

## 2026-12-14 M0 설정 보정과 알림
- 설계 위치: 02-design.md §8.2, 03-ui-spec.md §3.12
- 변경 내용: 허용값과의 거리가 같으면 작은 수를 고른다. 유효한 셸 후보가 전혀 없으면 기본 목록을 쓴다. 설정 경고는 8초간 표시한다. 로그에는 보정된 필드 이름만 남긴다.
- 이유: 보정 결과를 일정하게 유지하고 설정값 노출을 피한다.

## 검증 기록

### 2026-12-14 M0
- Rust 1.100.1에서 릴리스 빌드, fmt 검사, Clippy 전체 타깃 경고 검사, 단위 테스트 10개 통과. 한국어 누락 및 자리표시자 일치 검사 포함.
- 릴리스 바이너리에서 `--version` 출력은 `dcm 0.1.0`.
- Linux PTY에서 q, Ctrl+C, SIGTERM, SIGHUP으로 정상 종료했다. DCM_DEBUG_PANIC=1에서는 대체 화면을 벗어난 뒤 패닉 메시지가 출력됐다. 각 경로에서 termios 설정이 실행 전과 같았으며 마우스 해제, 커서 표시, 대체 화면 종료 제어 시퀀스를 확인했다.
- 같은 프로세스에서 80×24 → 79×24 → 80×24로 바꿔 크기 안내와 기본 화면 복귀를 확인했다.
- 임시 XDG 경로에서 설정 파일이 없으면 생성되지 않았다. 문법 오류가 있는 파일에서는 기본 화면과 오류 토스트를 확인했다.
- 실제 SSH 클라이언트에서의 육안 검증은 수행하지 않았다.

## 2026-12-14 M1 Docker 목록 및 이벤트
- 설계 위치: 02-design.md §4.1, §5.2–5.3, 04-implementation-plan.md §2 M1
- 변경 내용: Inventory가 직전 프로젝트 메타데이터를 보존하며 별도 blocking 태스크에서 경로를 검사한다. 최초 이벤트 이후 200ms 동안 이벤트를 묶는다. 소켓 연결 전 UnixStream으로 권한과 파일 부재를 구분한다.
- 이유: update에서 파일 접근을 피하고 지속적인 이벤트 중에도 목록이 갱신되도록 했다. 실제 사용 중인 sample-api와 Docker 데몬의 중단은 피했다.

### 검증 기록
- 릴리스 빌드, fmt, Clippy, 단위 17건, 트리 및 화면 테스트 2건(스냅샷 10종), 실제 dcm-test 목록 통합 테스트 통과.
- 서버 PTY에서 프로젝트와 컨테이너(가명 demo-stack, sample-api), 필터 입력과 Esc, t1 생성·종료·삭제의 0.8초 이내 반영, dcm-test down 후 ghost 표시 확인.
- 중계 Unix 소켓만 끊어 연결 배너와 복구 후 3초 내 재연결 확인. 실제 데몬 재시작과 sample-api 중단은 하지 않았다.
- /root/x.sock, 없는 경로, DOCKER_HOST=tcp://x에서 각각 해당 오류와 종료 코드 1 확인. 로그 3분 follow 검증은 로그 API 도입 시 수행한다.

## 2026-12-14 M2 통계 수집 및 상세 탭
- 설계 위치: 02-design.md §4.2, §5.4
- 변경 내용: Inventory 수신 후 update가 실행 중 ID 집합을 Effect로 전달한다. 프로젝트 그래프는 각 컨테이너의 최근 샘플을 오른쪽부터 맞춰 합산한다. 통계 fixture는 실제 logger 응답 두 건에서 ID를 제거하고 캐시 필드 부재와 limit 0 변형을 만들었다.
- 이유: 실행 상태를 계산하는 경로를 하나로 두고 독립 스트림의 합계를 표시한다.

### 검증 기록
- fmt, Clippy, 릴리스, 단위 테스트 22건, 화면·트리 테스트 2건, 실제 목록과 stats 통합 테스트 2건 통과.
- PTY에서 dcm-burn을 선택하고 Stats를 확대한 결과 CPU 100.3%, 메모리 548.0KiB. 같은 시점 docker stats --no-stream 결과 100.31%, 548KiB.
- 10회 정지·시작 시 디버그 로그의 태스크 수가 최초 0 → 3 이후 (2 → 3)을 정확히 10회 반복했다. 초기 빈 상태를 제외해 검증했다. 테스트 부하 컨테이너는 삭제했다.

## 2026-12-14 M3 제어 작업과 알림
- 설계 위치: 02-design.md §5.7, §6.3–6.5
- 변경 내용: 작업별 Tokio 태스크를 사용한다. Compose 취소는 태스크 중단 시 kill_on_drop으로 자식 프로세스를 종료한다. 확인 창은 대상과 인수를 보관하며 확정할 때 잠금과 연결 상태를 다시 검사한다.
- 이유: 재조회로 선택 행이 이동해도 요청 대상을 유지하고 다른 프로젝트 작업은 병렬 실행한다.

### 검증 기록
- 임시 dcm-ops 프로젝트에서 컨테이너 Stop·Start, 프로젝트 Restart, 작업 출력 및 성공, 요청한 중지의 die 알림 억제, Compose 파일을 옮긴 후 경고 확인. 테스트 프로젝트 정리 완료.
- 장시간 동작하는 모의 Docker CLI를 사용해 Pull 중 Stop 차단, 종료 확인, Jobs에서 c 취소와 cancelled 표시 확인. 실제 dcm-test crasher와 oom의 종료 및 메모리 부족 알림이 이력에 표시됨.
- fmt, Clippy, 단위 25건 및 화면·제어 3건 통과. 동시 로그 테스트를 방해하지 않도록 재시작 통합 테스트 대상은 tty 서비스로 분리했다.

## 2026-12-14 M4 로그 스트림과 저장
- 설계 위치: 02-design.md §5.5, 03-ui-spec.md §3.4–3.6
- 변경 내용: 재개 시 since에 마지막 초를 넘기고 tail=all을 쓴다. 마지막 시각 이하의 로그는 버린다. 저장은 같은 폴더에 0600 임시 파일을 만든 뒤 새 경로에 hard link하거나 사용자가 덮어쓰기를 선택한 경로로 rename한다.
- 이유: tail=0은 재구독 전 이미 출력된 줄을 놓칠 수 있다. 저장 중 실패나 동시 파일 생성으로 인한 기존 파일 손상을 피한다.

### 검증 기록
- 단위 29건, 화면·상태 4건, fmt, Clippy 통과. Docker 통합 테스트 4건이 181.05초에 통과했다. logger의 stdout/stderr follow, 별도 tty 서비스 재시작, 목록과 통계를 검증했다.
- 실제 PTY에서 PAUSED +N, G, /err와 n, 버퍼 저장(0600, 제어 문자 제거), 초기화, ANSI로 전환, logger 재시작과 구분선을 확인했다. TTY의 복수 CR을 처리하도록 수정하고 다시 통과했다.
- 임시 컨테이너에서 50MiB를 연속 출력하고 화면 전환과 종료를 확인했다. 버퍼 상한은 10,000줄이었다.

## 2026-12-14 M5 상세 정보
- 설계 위치: 02-design.md §5.6, 03-ui-spec.md §3.3
- 변경 내용: 선택 변경 시 150ms 지연을 둔 상세 조회를 교체하고, 수신된 inspect 결과는 20개까지 유지한다. 선택이나 탭을 변경하면 값 표시와 라벨 펼침을 초기화한다. YAML은 파일당 1MiB+1바이트까지만 읽어 잘림을 판정한다.
- 이유: 빠른 탐색 시 중복 조회와 큰 파일의 메모리 사용을 줄인다.

### 검증 기록
- M4 및 M5 릴리스 빌드 통과. M5 단위 테스트 32건, 화면·상태 4건과 Clippy 통과.
- 실제 dcm-test bash에서 패턴 마스킹, v 전환, L 펼침을 확인했다. Procs에서 4.55초간 3회 이상 조회 후 Info에서는 2.3초 동안 새 top 요청이 없었다. demo-stack의 docker-compose.yml 경로와 줄 번호를 PTY에서 확인했다.

## 2026-12-14 M6 셸과 터미널 복구
- 설계 위치: 02-design.md §7.3
- 변경 내용: 고정 sh 프로그램에 검증된 후보 이름을 별도 위치 인수로 전달한다. Tokio Command로 자식 프로세스와 종료 신호를 기다리고, 복귀 시 새 Terminal 버퍼를 만든다.
- 이유: 문자열 보간을 피하고 종료 신호에 대응한다. Ratatui 0.30.2의 clear는 터미널에 커서 위치를 질의해 응답 없는 PTY에서 복귀가 멈췄다. 이전 빌드에서 SSH가 끊긴 뒤 남은 해당 테스트 프로세스를 정리했다.

### 검증 기록
- 기본 ssh localhost는 인증이 거부되어 일회용 키와 사용자 권한의 루프백 전용 sshd를 사용했다. 호스트 인증 설정은 바꾸지 않았다.
- 로컬 PTY와 SSH 각각 bash 및 Alpine sh, 빠른 명령 10회, exit 후 화면과 H 키 동작 확인. noshell은 Docker 오류와 Enter 안내 후 종료 코드 127 이력 확인. 단위 33건, 화면·상태 4건, fmt와 Clippy 통과.

## 2026-12-14 M7 마우스
- 설계 위치: 03-ui-spec.md §5
- 변경 내용: 현재 프레임의 HitMap으로 클릭과 휠을 분류한다. 마우스 끄기와 켜기는 즉시 적용하며 CLI 덮어쓰기만으로 원본 설정이 바뀌지 않는다.
- 이유: 키와 마우스가 동일한 제어·확인 경로를 사용하도록 했다.

### 검증 기록
- M6 수정 후 릴리스 빌드 통과. M7 단위 34건, 화면·상태 4건, Clippy 통과. PTY에서 접기와 펼치기, 컨테이너 더블클릭, 탭, 푸터 Stop 확인 창과 외부 클릭 무시, 취소, M 저장을 확인했다. 별도 tmux 3.4 세션에서 시작·목록 표시·q 종료 확인. 설정 화살표는 M8에서 검증한다.

## 2026-12-14 M8 환경설정과 다국어
- 설계 위치: 03-ui-spec.md §3.10–3.11, §7–8
- 변경 내용: 화면 구조나 언어를 전환하면 커서 질의 없이 터미널 버퍼를 초기화한다. NO_COLOR는 프레임의 전경·배경색을 제거하고 선택 반전과 굵은 포커스 테두리를 유지한다.
- 이유: 한글 두 칸 문자가 모달 테두리와 겹쳤을 때 잔상이 생기지 않게 했다.

### 검증 기록
- M7과 M8 릴리스 빌드 통과. fmt, Clippy, 단위 35건, 화면·상태 5건 통과. 80×24, 100×30, 120×30, 140×40의 한영 설정 스냅샷과 색상 제거 검사 포함.
- PTY의 설정 화살표로 언어와 마우스 변경 확인. pyte의 display 속성이 한글 연속 셀에서 IndexError를 내어 tmux 3.4에서도 별도 검증했다. 영어 첫 실행, 한국어 저장과 재시작, 영어 복귀, CLI 덮어쓰기 비영속성, 기본값 초기화 통과.

## 2026-12-14 M9 안정화와 최종 검증
- 설계 위치: 02-design.md §9–10, 04-implementation-plan.md §5
- 변경 내용: 조회 worker가 패닉을 일으키면 최대 3회 재시작하고 마지막 설정과 실행 목록을 복원한다. 실패가 반복되면 토스트로 알린다. Docker 상태를 바꾸는 작업은 자동 재실행하지 않는다. 설정과 Compose 오류는 호출 지점에서 문맥과 번역을 붙이고 별도 오류 열거형을 두지 않았다.
- 이유: 중복 실행의 부작용을 방지하고 오류별 분기가 필요한 Docker API에만 전용 오류 타입을 유지했다. SSH 연결 종료 시 입력 스레드가 닫힌 PTY에서 멈출 수 있어 종료 대기를 150ms로 제한했다. 첫 목록의 건강 상태도 저장해 실행 전부터 unhealthy였던 컨테이너의 회복을 감지한다.

### 검증 기록
- Rust 1.100.1에서 cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test, cargo build --release --locked 통과. 단위 37건과 화면·상태 6건에 한국어 키 완전성, worker 재시작 제한, 로그 세션 전환, 스크롤 후 마우스 선택 검사를 포함한다. Docker 통합 4건은 cargo test -- --ignored로 181초에 통과했다.
- SSH 기본 포트에 연결할 수 없어 루프백 임시 포트에서 일회용 키로 SSH PTY를 열었다. 기존 sample-api는 목록과 그룹만 확인했다. 제어는 임시 프로젝트에서 수행했다.
- 1–4번. SSH 접속 시작부터 목록까지 0.234초. 컨테이너 Start·Stop·Restart·Kill과 프로젝트 Start·Stop·Restart·Pull·Down·Up 통과. 로그 추적·스크롤·검색·지우기·재시작 후 재개와 버퍼·전체 저장 확인. 저장 디렉터리 0700, 파일 0600. bash와 sh 입력·복귀, 셸 없는 이미지의 종료 코드 127과 화면 복구 확인.
- 5–6번. SGR 마우스 입력으로 접기·펼치기, 더블클릭, 휠, 푸터·대화상자·설정 클릭을 시험했다. 마우스를 끄면 캡처 해제 시퀀스가 출력되고 설정이 저장된다. GUI 터미널에서 직접 드래그해 텍스트를 선택하는 단계는 미검증이다. 한국어 전환·재실행 유지·영어 복귀 확인.
- 7–10번. 사용자 네임스페이스에 격리한 Docker 데몬을 재시작한 뒤 약 1초 만에 재연결했다. SSH 클라이언트를 강제 종료한 뒤 남은 dcm 프로세스가 없었다. 강제 패닉 후 터미널 복원과 79×24 축소 후 정상 크기 복귀 확인.
- 11–12번. crasher, oom, unhealthy와 회복 알림, 사용자 Stop 시 종료 알림 억제, NO_COLOR 적용 확인.
- logger 25개로 확장한 테스트 스택과 기존 서비스 합계 31개 실행 시 15초 평균 CPU는 한 코어의 0.53%, RSS 13,564 KiB였다. 목록은 106ms, j와 H 화면 반영은 각각 40ms와 33ms였다. 1 KiB씩 50 MiB를 연속 출력하는 동안 입력에 반응했고 버퍼는 10,000줄, RSS는 38,136 KiB였다.
- 실행 중인 컨테이너 10개에서 stats를 켜고 15초간 측정한 평균 CPU는 한 코어의 0.40%, RSS는 12,620 KiB였다.

## 2026-12-14 M9 macOS 호환성 사전 점검
- 설계 위치는 02-design.md의 Docker 소켓 선택 규칙이다. 구현 변경은 없다.
- Linux에서 Rust 1.100.1로 `cargo check --locked --all-targets --target aarch64-apple-darwin --target x86_64-apple-darwin` 통과. Linux 기본 테스트 43건 통과, Docker 통합 4건 제외. macOS 링크와 실행은 미검증이다.
- Docker Desktop의 기본 소켓 링크가 없으면 `--socket "$HOME/.docker/run/docker.sock"`으로 경로를 지정할 수 있다. Docker CLI가 다른 데몬을 선택하지 않도록 DOCKER_CONTEXT 설정도 확인해야 한다.

## 2026-12-14 macOS 지원 개선
- 설계 위치: 02-design.md §3.1, §5.2
- 변경 내용: `serde_json`을 일반 의존성으로 승격하고 `docker::client::connect_with_socket`에서 활성 Docker 컨텍스트(`DOCKER_CONTEXT` 또는 `$DOCKER_CONFIG/config.json`의 `currentContext` → `contexts/meta/*/meta.json`)와 macOS 런타임 소켓 후보(`~/.docker/run/docker.sock`, `~/.orbstack/run/docker.sock`, `~/.colima/default/docker.sock`, `~/.rd/docker.sock`, `~/.docker/desktop/docker.sock`)를 자동 탐색한다. 폴백으로 선택된 소켓 경로는 `SettingsFile.socket`에도 전달해 `docker compose`와 `docker exec`가 같은 데몬을 사용하도록 맞췄다. `StartPermissionMacos` 키를 추가해 macOS에서는 `usermod` 대신 소켓 권한 및 Docker 런타임 설정 확인 안내를 표시한다.
- 이유: macOS에서는 `/var/run/docker.sock` 심볼릭 링크 없이 Docker Desktop, OrbStack, Colima, Rancher Desktop 등이 각자 소켓과 컨텍스트를 사용하는 경우가 많아 별도 플래그 없이도 동작하도록 했다.

### 검증 기록
- macOS Darwin 27.2.0 arm64(rustc 1.99.1)에서 `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`(단위 39건 + 화면 6건), `cargo build --release` 통과. Docker 통합 테스트 4건은 데몬 미실행으로 ignored.

## 2026-12-14 M9 공개 준비 및 보안 점검
- 설계 위치: 02-design.md §8, §11
- 변경 내용: 운영 워크로드 이름을 가명으로 교체하고 README 화면은 테스트 데이터로 렌더링했다. Info 기본 마스킹 대상에 접속 문자열과 인증 헤더 키를 추가했다. 기존 사용자 지정 패턴은 유지한다.
- 이유: 문서와 화면 공유 시 운영 정보 노출을 줄인다. 디버그 로그도 새 디렉터리 0700, 새 파일 0600으로 생성하고 기존 기본 로그 파일 권한을 0600으로 조정한다. 사용자가 지정한 기존 파일과 상위 디렉터리는 권한을 변경하지 않는다.
- 검증: umask 022에서 임시 경로 설치와 기본 로그 권한 0700/0600 확인. fmt, Clippy, 일반 테스트 47건 및 릴리스 빌드 통과. Docker 통합 테스트와 macOS 검증은 이번 점검에서 실행하지 않았다.
- 의존성 감사: cargo-audit 0.23.0에서 취약점 보고 없음. chrono 0.4.46 유지보수 중단 경고(RUSTSEC-2026-0543)는 수정 버전이 없어 대체 라이브러리 검토 대상으로 남겼다.

## 2026-12-15 Phase 2 스택 관리와 Docker 리소스 확장
- 설계 위치: 01-analysis.md §4.10 및 부록 A, 02-design.md §12, 03-ui-spec.md §4~5
- 변경 내용: 별도의 우선순위 표가 없어 FR-P01~04를 기준으로 구현하고 부록의 P2 기능을 추가했다. F3은 첫 파일을 편집하고 전체 파일 조합을 검증한다. 편집기 실행은 기존 InputThread 일시 정지와 터미널 복구 절차를 공유한다. 배포는 별도 확인 후 실행한다.
- 이유: 배포 전 변경 내용을 검토할 기회를 주고 재시도 중에 변경 작업이 중복 실행되는 것을 방지한다.
- 스택 탐색은 명시한 루트의 직계 하위 폴더만 대상으로 한다. 폴더 이름을 정규화해 down 프로젝트명으로 사용하며, 사용자 정의 Compose 프로젝트명은 폴더 이름과 맞춰야 한다. nginx, Redis 프리셋은 새 폴더에만 쓴다. 프로젝트 삭제는 D로 내린 뒤 F11 등록 해제 또는 F12 파일 삭제로 나눴다. 스캔 결과와 경로가 일치할 때 이름과 y를 모두 확인한다. 등록 해제는 .dcm-ignore 파일을 사용한다. 파일 삭제는 YAML 한 개로 제한해 데이터 디렉터리를 보존한다.
- 리소스 화면은 별도 Panel과 Docker 접근 계층의 resources 메서드를 쓴다. 사용 여부에는 종료된 컨테이너도 포함한다. 정리 범위는 Engine의 기본값이다. Docker Hub 태그 조회만 외부 curl 명령을 사용하며 첫 100건까지 표시한다. 태그별 업데이트 확인은 선택한 이미지의 첫 태그를 기준으로 한다.
- 통합 로그는 컨테이너별 조립기를 사용해 수신 순으로 합치고 표시·검색·버퍼 저장에 동일한 이름 접두사를 쓴다. 기간 지정 시 tail을 함께 쓰면 빠르게 출력하는 컨테이너의 과거 로그가 누락돼 기간 조회에서는 tail 제한을 해제했다. 표시용 메모리 한도는 유지한다. 기간 입력은 Unix 초, 정규식은 re: 접두사를 사용한다. 사용자 지정 exec 인수는 공백으로 나누며 셸 해석을 하지 않는다.
- 이력은 설정 파일 옆 history.jsonl에 최근 500건을 0600으로 교체 저장한다. 여러 인스턴스가 동일 설정을 사용하면 마지막 저장본이 남는다.

### 검증 기록
- Linux에서 cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test(단위 47건, 화면 7건, i18n_ko_complete 포함), cargo build --release 통과.
- Docker dcm-test 스택에서 cargo test -- --ignored 5건 통과. 리소스 조회와 기간 지정 통합 로그, 3분 follow, Compose 재시작을 확인했다.
- 임시 설정 및 가상 터미널에서 리소스 화면 전환, nginx 파일 생성, EDITOR=/bin/true로 복귀 후 배포 확인창, 취소와 정상 종료, 이력 파일 생성을 확인했다. 삭제와 등록 해제는 임시 디렉터리로 검증했다. 실제 호스트 prune, 공개 레지스트리 다운로드, macOS 및 원격 SSH 수동 검증은 수행하지 않았다.

## 2026-12-15 Phase 2 브라우저 SSH 및 macOS 키보드 지원
- 설계 위치: 03-ui-spec.md §4~6
- 변경 내용: 하단 m 메뉴에 F1~F12 동작을 연결했다. 영문 순차 입력, j/k와 Enter, 클릭으로 선택한다. 리소스 탭에서 1~3, 메인 화면에서 a로 포커스 전환, 스택 루트와 로그 저장 항목은 ↑↓로 이동할 수 있다. 입력 필드에서는 문자 키를 보존한다.
- 이유: 브라우저와 macOS에서 기능 키나 Tab이 터미널에 전달되지 않을 때도 기존 작업을 수행하도록 했다. 기존 단축키를 유지한다.
- 검증: fmt, Clippy, 릴리스 빌드, 단위 47건과 화면 8건 통과. 설치된 dcm을 마우스 없이 Linux 가상 터미널(한글 80×24, 영어 120×24)에서 실행해 m → i, 2, 3, q, m → x와 정상 종료를 확인했다. 실제 Mac과 Antigravity Remote 브라우저 조합은 직접 검증하지 않았다. Docker 연동 변경이 없어 이번에는 Docker 통합 테스트를 재실행하지 않았다.

## 2026-12-15 Phase 2 이미지 인증과 볼륨 생성
- 설계 위치: 01-analysis.md 부록 A, 02-design.md §5, §7, §9, §12
- 변경 내용: Compose 프로젝트·서비스 라벨 및 자동 생성된 기본 태그가 모두 일치하면 로컬 빌드로 판단한다. u를 누르면 원격 조회를 생략하고 프로젝트에서 B를 안내한다. 동일한 이름으로 실제 원격 저장소를 운영한다면 명시적 레지스트리 태그를 사용해야 한다.
- 이미지 조회는 Engine API를 우선하고, 인증 거부 시 Docker Buildx imagetools로 다이제스트를 다시 확인한다. p로 받기는 같은 소켓의 Docker CLI로 실행한다. 다시 인증이 필요하면 l → y로 Docker login을 호출한다. 이때 InputThread와 TUI를 일시 중단한다. 사용자 확인 없이 이미지 받기를 반복하지 않는다.
- 이유: Docker의 저장된 인증 정보와 키체인을 재사용하며 dcm이 암호를 읽거나 저장하지 않도록 한다. 레지스트리 권한과 Linux 소켓 권한을 구분한다.
- Linux 기본 소켓 접근 거부 시 대화형 터미널에서만 시작 전에 재시도를 제안한다. 동의하면 sudo -g docker로 한 번 재실행한다. 사용자 계정과 영구 그룹 설정은 유지하고 인증을 sudo에 위임한다. 사용자 지정 소켓과 macOS에는 적용하지 않는다.
- 볼륨 탭 n은 이름 형식과 중복을 검사하고 확인 후 Engine API로 local 볼륨을 생성한 뒤 선택한다.
- 검증: fmt, Clippy, 단위·화면 테스트 61건과 릴리스 빌드 통과. 실제 Docker에서 임시 볼륨 생성·목록·중복·삭제 테스트 통과. 가상 터미널에서 로컬 빌드 안내, alpine:3 다이제스트 비교, 볼륨 생성 취소를 확인했다. 공개 이미지에 대한 Buildx 조회도 확인했다. sudo 분기와 레지스트리 거부 후 로그인 확인창은 자동 테스트로 검증했다. 현 계정은 Docker 그룹 권한이 있어 암호 입력과 비공개 레지스트리 로그인은 실행하지 않았다.


## 2026-12-15 M10–M18 (Phase 3 & 코드 검토 반영)
- 설계 위치: `docs/06-review-and-phase3.md` §1–§6
- 변경 및 선택 사항:
  - **M10**: `src/app/effects.rs` 분리(`run()` 105줄), `Unregister`를 `tokio::spawn`+`spawn_blocking` 비차단 처리, `history::Writer` 500ms 디바운스 비동기 저장, CI에 `integration` 및 `audit` 잡 추가, `.cargo/audit.toml`에 `RUSTSEC-2026-0543` 예외 등록.
  - **M11**: `Runtime::suspend`에서 `rx`를 `VecDeque<Msg>`(`SUSPEND_QUEUE = 4096`)로 소비해 긴 Compose 작업 중 파이프 교착 방지.
  - **M12**: `stacks::editor_candidates`(`VISUAL` → `EDITOR` → `nano` → `vi`, ASCII 공백 분리), `src/diff.rs` LCS diff + 비밀값 마스킹, `Modal::EditError` 및 `Modal::Deploy`. `DeployTitle` 한국어 문구는 받침과 무관하게 쓸 수 있는 `"{name} 배포할까요? {file} 변경 내용"`을 선택.
  - **M13**: Docker Hub 전용 `hub_repo` 정규식 검증 및 `curl` 부재 안내, CPU/MEM 정렬 5초/2초 안정화(`resort_due`), 설정 내 `Modal::Roots` 런타임 스택 루트 관리, 기본 `history.jsonl` XDG state 경로 이전 및 마이그레이션, 0.2.0 버전 및 `CHANGELOG.md` 정리.
  - **M14**: 구조화 이력 `Entry::V2` / `Legacy` 및 `Key::name`/`from_name` 생성, 이력 창 `f` 필터. 신규 이력 전용 키: `HistAll`, `HistAlerts`, `HistJobs`, `HistConnection`, `HistOther`, `HistFilterKey`, `HistShellExit`, `HistShellFail`, `HistJobDone`, `HistJobCancelled`, `HistJobFail`, `HistResourceDone`, `HistResourceFail`, `HistError`.
  - **M15**: `[alerts]` 설정 및 재시작 루프 감지(`↻N` 배지), `StatsStore` 초당 네트워크/디스크 I/O 처리량, 폭 160 이상 `IMAGE` 열 추가.
  - **M16**: `alerts.command` argv 직접 실행 훅(동시 최대 4개 Semaphore, 10초 타임아웃, 실패 토스트 60초 제한, 설정 창 읽기 전용 표시).
  - **M17**: Compose 서비스 단위 Up(`U`)·Pull(`P`) 및 `service_request` 일반화, `m` 메뉴 및 도움말 반영.
  - **M18**: `cargo tree -e features -p bollard` 확인 결과 `bollard 0.22` 기본 기능에 `ring`/`aws-lc-sys`/`openssl-sys` 등 네이티브 TLS 의존성이 없음을 확인해 `Cargo.toml` 기능 변경 불필요. `release.yml`에 `x86_64-unknown-linux-musl`·`aarch64-unknown-linux-musl`(`cargo-zigbuild`) 추가, `install.sh --download [TAG]`(SHA-256 검증) 구현, 0.3.0 및 `CHANGELOG.md` 정리.
- **FR-N07 원격 Docker(`ssh://`) 조사 결과**:
  - `bollard 0.22`는 자체 SSH 전송 커넥터를 기본 제공하지 않으며(`http`, `pipe`, `ssl` 중심), `ssh://` 기본 지원을 하려면 `ssh <host> docker system dial-stdio` 자식 프로세스의 stdin/stdout을 `hyper`/`tower` 커스텀 커넥터로 감싸 연결해야 함.
  - Compose 작업은 `DOCKER_HOST=ssh://<host>`로 원격 데몬에 요청할 수 있으나, Compose 파일 자체는 로컬 파일시스템 기준이므로 원격 서버의 YAML 편집·스캔과는 괴리가 남음. 이에 따라 현 단계에서는 SSH 접속 실행(권장)과 SSH 소켓 포워딩 대안을 사용자 매뉴얼에 안내함.
