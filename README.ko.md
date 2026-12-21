# dcm · Docker Container Manager

[English](README.md) | 한국어

Linux 서버와 macOS에서 Docker 컨테이너를 Compose 프로젝트별로 관리하는 단일 바이너리 Rust TUI(`dcm`)입니다. 서버에 SSH로 접속하거나 macOS 로컬 터미널에서 실행하며, Compose 프로젝트에 속하지 않은 컨테이너는 `Standalone` 그룹에서 관리할 수 있습니다.

자세한 사용법은 [사용자 매뉴얼](docs/user-manual.ko.md)을 참고하세요.

## 화면 미리보기

![dcm TUI screenshot](docs/images/screenshot.png)

## 주요 기능

- **프로젝트 중심 트리**: Compose 프로젝트와 소속 컨테이너(및 `Standalone` 그룹)를 한눈에 확인하고 이름·상태·CPU·메모리 기준으로 정렬·필터링합니다.
- **실시간 리소스 통계**: 컨테이너별·프로젝트 합산 CPU, 메모리, 네트워크 I/O, 블록 I/O, PID 수를 실시간 그래프로 표시합니다.
- **컨테이너 및 Compose 제어**: 컨테이너 Start/Stop/Restart/Kill(Engine API)과 프로젝트 Up/Down/Pull/Start/Stop/Restart(`docker compose` CLI)를 비동기 작업으로 실행하고 출력을 추적합니다.
- **로그 뷰어**: 실시간 Follow, 스크롤 일시정지(`PAUSED +N`), 대소문자 스마트 검색, ANSI 렌더링/제거, 타임스탬프·줄바꿈 토글, 버퍼 또는 전체 로그 파일 저장(`0600`)을 지원합니다.
- **대화형 셸(`docker exec -it`)**: 실행 중인 컨테이너에 `bash`/`sh` 등 후보 셸로 진입하고 `exit` 시 TUI 화면을 안전하게 복원합니다.
- **상세 정보·프로세스·YAML**: 컨테이너 Inspect(환경변수 비밀값 마스킹/토글, 라벨 펼치기), `top` 프로세스 목록, Compose YAML 파일(줄 번호 포함)을 조회합니다.
- **이력과 알림**: 컨테이너 비정상 종료(`die`), OOM, 헬스체크 상태 변화 알림과 작업 이력을 보관합니다.
- [Phase 2 사용법](docs/user-manual.ko.md#phase-2-사용법)에서 스택 편집과 템플릿, 리소스 탭, 통합 로그 단축키를 확인하세요.
- **다국어 및 접근성**: 영어(기본)·한국어 UI, 키보드 및 마우스(클릭·더블클릭·휠) 조작, `NO_COLOR` 모드를 지원합니다.

## 지원 환경

- **Linux**: Linux Mint 22.3 x86_64 (Docker Engine 29.10.2, Compose v5.8.1) 기준 검증
- **macOS**: Docker Desktop, OrbStack, Colima, Rancher Desktop 소켓 및 Docker 컨텍스트 자동 탐색
- **Windows**: 네이티브 Windows 바이너리는 지원하지 않습니다(Unix 소켓 및 POSIX 시그널 기반). Windows에서는 **WSL2 내부**에서 빌드·실행하거나 **SSH로 Linux 서버에 접속**해 사용할 수 있습니다.

## 설치와 실행

### 빠른 설치 (`git clone`·Rust 불필요)

Linux(`x86_64` / `aarch64`) 및 macOS(`arm64` / `x86_64`)용 최신 릴리스 바이너리를 내려받아 SHA-256 체크섬을 검증한 뒤 `~/.local/bin/dcm`에 설치합니다. `docker` CLI는 있지만 `docker compose` 플러그인이 없다면 `sudo` 없이 `~/.docker/cli-plugins/docker-compose`에 공식 플러그인도 자동으로 설치합니다(건너뛰려면 `--skip-compose`).

```sh
curl -fsSL https://raw.githubusercontent.com/seraph92/docker-container-manager/main/install.sh | sh
dcm --lang ko
```

- 특정 버전 설치:
  ```sh
  curl -fsSL https://raw.githubusercontent.com/seraph92/docker-container-manager/main/install.sh | sh -s -- --download v0.4.0
  ```
- 설치 경로 변경(`<prefix>/bin/dcm`):
  ```sh
  curl -fsSL https://raw.githubusercontent.com/seraph92/docker-container-manager/main/install.sh | DCM_INSTALL_PREFIX=/usr/local sh
  ```
- `DCM_VERSION=v0.4.0` 환경변수로도 버전을 지정할 수 있습니다.

### 소스에서 빌드

Rust 1.100 이상과 Cargo가 필요합니다. 실행 사용자에게 Docker Unix 소켓 접근 권한이 있어야 하며, 프로젝트 제어에는 Docker Compose 플러그인, 셸 진입에는 Docker CLI가 필요합니다.

```sh
git clone https://github.com/seraph92/docker-container-manager.git
cd docker-container-manager
./install.sh
dcm --lang ko
```

설치 스크립트는 릴리스 빌드 후 `~/.local/bin/dcm`에 설치합니다.

- 설치 경로 변경: `./install.sh --prefix /원하는/경로` (`<prefix>/bin/dcm`에 설치)
- 릴리스 바이너리 내려받아 설치(SHA-256 검증 포함): `./install.sh --download` (또는 `./install.sh --download v0.4.0`)
- 이미 빌드된 바이너리만 설치: `./install.sh --no-build`
- Cargo로 직접 설치: `cargo install --path .`
- `~/.local/bin`이 `PATH`에 없다면 셸 시작 파일에 `export PATH="$HOME/.local/bin:$PATH"`를 추가한 뒤 새 셸을 여세요.

실행 파일은 하나입니다. UTF-8 터미널을 **80×24 이상**으로 맞추세요(폭 120칸부터 좌우 분할, 140칸부터 목록에 포트 표시, 기본 언어는 영어).

```sh
dcm --version
dcm --help
dcm --lang ko --no-mouse
dcm --socket /var/run/docker.sock
dcm --config ./config.toml --log-level debug --log-file ./dcm.log
NO_COLOR=1 dcm
```

### Docker 소켓 탐색 순서

1. `--socket <PATH>`
2. `DOCKER_HOST=unix://<PATH>`
3. 활성 Docker 컨텍스트 (`DOCKER_CONTEXT` 또는 `~/.docker/config.json`)
4. `/var/run/docker.sock` 및 데스크톱 런타임 기본 경로 (`~/.docker/run/docker.sock`, `~/.orbstack/run/docker.sock`, `~/.colima/default/docker.sock`, `~/.rd/docker.sock`, `~/.docker/desktop/docker.sock`)

> TCP 및 SSH 형식의 `DOCKER_HOST`는 지원하지 않습니다. CLI의 `--lang`, `--no-mouse` 옵션은 해당 실행에만 적용되며 기존 설정 파일을 덮어쓰지 않습니다. 로그 레벨은 `--log-level`, `DCM_LOG`, `info` 순이며 `error`, `warn`, `info`, `debug`, `trace`를 지원합니다.

## 기본 사용법

브라우저 SSH나 Mac에서는 **`m`** 으로 메뉴를 열거나 하단의 **`m 메뉴`** 를 클릭하세요. `m`을 누른 다음 `i`는 이미지, `v`는 볼륨, `n`은 네트워크를 엽니다. 목록과 상세 전환은 `a`입니다.


목록에서 `/`를 누르고 이름이나 서비스명 일부를 입력한 뒤 `Enter`를 누르세요. 컨테이너에서 `Enter`를 다시 누르면 로그가 열립니다. `Esc`로 입력을 취소하거나 목록으로 돌아갈 수 있고, 필터를 지울 때도 목록에서 `Esc`를 누릅니다.

| 위치 | 키 | 동작 |
| --- | --- | --- |
| 전체 | `?` / `F1`, `,` / `F2` | 도움말, 설정 |
| 전체 | `Tab`, `z`, `[` / `]`, `1`~`5` | 포커스 전환, 확대, 이전·다음 탭, 표시 순서로 탭 선택 |
| 전체 | `H`, `J`, `M` | 이력과 알림, 작업과 출력, 마우스 전환 |
| 전체 | `q`, `Ctrl+C` | 종료, 확인 없이 종료 |
| 목록 | `j` / `k`, 화살표, `g` / `G`, `PgUp` / `PgDn`, `Ctrl+u` / `Ctrl+d` | 한 행, 처음·끝, 한 페이지, 반 페이지 이동 |
| 목록 | `h` / `l`, `Space`, `o` | 접기·펼치기, 펼침 전환, 이름·상태·CPU·메모리 정렬 |
| 목록 | `i`, `y`, `e` | 정보, 프로젝트 YAML, 실행 중인 컨테이너 셸 |
| 컨테이너·프로젝트 | `s`, `S`, `r` | 시작, 중지, 재시작 |
| 컨테이너 | `K` | 강제 종료 |
| 프로젝트 | `u`, `D`, `p` | `compose up -d`, `down`, `pull` |
| 정보 | `v`, `L` | 환경변수 마스킹 전환, 라벨 펼치기 |
| 로그 | `g`, `G`, `f`, `/`, `n` / `N` | 처음, 실시간 추적, 추적 전환, 검색, 다음·이전 일치 |
| 로그 | `t`, `w`, `h` / `l`, `s`, `x` | 시각, 줄바꿈, 가로 이동, 파일 저장, 화면 비우기 |
| 확인 창 | `Tab`, `Enter`, `y`, `n`, `Esc` | 버튼 이동, 선택, 확정, 취소, 닫기 |
| 작업 | `j` / `k`, `PgUp` / `PgDn`, `c` | 작업 선택, 출력 스크롤, 실행 중인 Compose 작업 취소 |

- **마우스**: 컨테이너 더블클릭으로 로그 열기, 프로젝트 더블클릭·삼각형 클릭으로 접기/펼치기, 포인터 아래 영역 휠 스크롤을 지원합니다. 터미널 텍스트 선택은 `Shift`+드래그 또는 `M`으로 마우스 캡처를 끈 뒤 사용하세요.
- **프로젝트 상태와 제어**: 작업 중에는 같은 대상이나 상위·하위 대상의 제어가 잠깁니다. 실행 목록에서 사라진 프로젝트도 작업 디렉터리 정보가 있으면 세션 동안 `ghost` 상태로 남아 `Up`으로 다시 올릴 수 있습니다.
- **셸**: `exit`로 TUI에 복귀합니다. 셸 시작에 실패하면 오류 메시지를 확인한 뒤 `Enter`를 눌러 돌아옵니다.
- **로그 검색·저장**: 검색어에 대문자가 포함된 경우에만 대소문자를 구분합니다. 위로 스크롤하면 추적이 일시정지되며 새로 들어온 줄 수가 표시됩니다.
- **보관 한도**: 이력 최근 500건, 작업 최근 50건, 작업 출력 최대 5,000줄, 프로젝트 YAML 파일당 최대 1MiB.

## 설정

`,` 또는 `F2`로 설정을 열고 `j` / `k`로 항목을 고른 뒤 좌우 화살표로 변경합니다. 변경은 즉시 저장됩니다.

- **Linux**: `$XDG_CONFIG_HOME/dcm/config.toml` (보통 `~/.config/dcm/config.toml`)
- **macOS**: `~/Library/Application Support/dcm/config.toml`

첫 변경 전에는 설정 파일을 생성하지 않습니다. 문법 오류가 있으면 기본값으로 시작하고, 저장 시 기존 파일을 `.bak`으로 백업합니다.

```toml
[general]
language = "ko"
mouse = true

[refresh]
resync_interval_secs = 10
stats_enabled = true

[logs]
tail_lines = 500
buffer_lines = 10000
timestamps = false
wrap = true
ansi = "render"
save_dir = "~/dcm-logs"

[shell]
candidates = ["bash", "sh"]
pass_term = true

[security]
mask_env = true
mask_patterns = ["PASS", "SECRET", "TOKEN", "KEY", "PWD", "CREDENTIAL", "DATABASE_URL", "REDIS_URL", "MONGODB_URI", "CONNECTION_STRING", "DSN", "AUTHORIZATION"]

[ui]
show_oneoff = true
sort = "name"
```

## 보안 및 주의사항

[보안 문제 비공개 신고 방법](SECURITY.md)을 참고하세요. 설정에 명시한 `mask_patterns` 목록은 기본값을 대체하므로 업데이트 후 기존 설정을 확인하세요.

- **Docker 소켓 권한**: Docker 소켓 접근은 사실상 호스트 관리자(`root`) 수준의 권한과 같으므로 신뢰된 계정과 환경에서만 실행하세요.
- **신뢰된 Compose 프로젝트**: 프로젝트 제어(`up`/`down`/`pull` 등)는 컨테이너 라벨의 작업 디렉터리와 Compose 파일 경로를 사용해 `docker compose`를 실행합니다. 신뢰할 수 있는 프로젝트에만 실행하세요. (`Down`은 컨테이너와 네트워크를 삭제하며 볼륨은 유지합니다. `Kill`과 `Down`의 기본 버튼은 취소입니다.)
- **비밀값 노출 주의**: 환경변수 마스킹(`security.mask_env`)은 정보(Info) 탭에 적용됩니다. YAML 탭, 로그, 작업 출력에는 민감한 값이 포함될 수 있으므로 화면 공유나 로그 파일 전달 시 주의하세요.
- **파일 권한 및 로그**: 저장된 로그 파일은 `0600`(디렉터리 `0700`) 권한으로 생성되며, 디버그 로그에는 환경변수 값을 기록하지 않습니다.

## 문제 해결

- **소켓 오류**: 같은 계정에서 `docker version`으로 데몬 상태와 소켓 접근 권한을 확인하세요.
- **프로젝트 작업 비활성화**: `docker compose version`과 정보 탭의 파일 경로를 확인하세요. 컨테이너 생성 이후 호스트에서 위치가 바뀐 Compose 파일은 라벨 경로와 일치하지 않을 수 있습니다.
- **연결 끊김**: 데몬 연결이 끊기면 마지막 목록이 흐려지고 1초에서 최대 30초 간격으로 자동 재연결을 시도합니다.
- **디버그 로그**: 기본 경로는 `$XDG_STATE_HOME/dcm/dcm.log` (보통 `~/.local/state/dcm/dcm.log`)이며, 도움말(`?`) 하단에서 실제 설정·로그 경로를 확인할 수 있습니다.
- **터미널 복구 점검**: `DCM_DEBUG_PANIC=1 dcm`은 화면 진입 2초 후 의도적으로 패닉을 발생시켜 대체 화면 복구 여부를 테스트합니다.

## 개발 및 검증

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Docker 통합 테스트(`ignored`)는 전용 테스트 스택에서 실행합니다. 비정상 종료·OOM 재현 서비스가 포함되어 있으며 `tty` 서비스 재시작 및 3분 이상 로그 추적을 검증합니다.

```sh
docker compose -f tests/fixtures/compose/dcm-test/compose.yml up -d
cargo test -- --ignored
docker compose -f tests/fixtures/compose/dcm-test/compose.yml down
```

세부 설계와 사용법은 [사용자 매뉴얼](docs/user-manual.ko.md), [설계 문서](docs/README.md), [구현 및 검증 기록](docs/05-implementation-notes.md)을 참고하세요.

## 라이선스

[MIT](LICENSE) © 2026 seraph92.
