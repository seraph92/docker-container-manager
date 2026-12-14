# Docker Container Manager (Rust TUI) 설계 초안

Synology Container Manager의 사용 경험(Compose 프로젝트 중심 관리, 직관적인 상태/리소스 확인, 로그 및 터미널 진입)을 SSH 환경에서도 가볍게 쓸 수 있도록 Rust TUI로 구현하기 위한 설계 문서입니다.

---

## 1. 대상 서버 환경

* **OS**: Linux Mint 22.3 (Ubuntu 24.04 Noble 기반), x86_64
* **Docker**: Docker Engine Community `29.10.2` (`overlayfs`, `systemd` cgroup v2)
* **Docker Compose**: `v5.8.1` (`docker compose` CLI 플러그인)

---

## 2. 왜 Rust TUI로 직접 만드는가?

### 참고할 만한 기존 도구
* **TUI**: `lazydocker` (Go, 사실상 표준), `oxker` (Rust + `ratatui`, 소스 참고용)
* **Web UI**: `Dockge` (`docker-compose.yml` 중심 관리로 Synology Container Manager와 가장 유사)

### 직접 개발 시 목표 및 장점
* 브라우저 없이 **SSH 접속만으로 단일 바이너리**를 바로 실행
* 단순 컨테이너 나열이 아닌 **Compose 프로젝트(스택) 중심 뷰** 제공
* 필요 시 서버 특화 기능(커스텀 템플릿, 특정 작업 디렉터리 스캔 등) 자유롭게 확장 가능

---

## 3. 추천 기술 스택

| 영역 | 크레이트 / 도구 | 비고 |
| :--- | :--- | :--- |
| TUI 프레임워크 | `ratatui` + `crossterm` | Rust TUI 생태계 표준 조합 |
| Docker API | `bollard` | `tokio` 비동기 기반, 컨테이너 CRUD/로그/stats 스트리밍 지원 |
| 비동기 런타임 | `tokio` | API 스트리밍 및 백그라운드 태스크 처리 |
| Compose 제어 | `docker compose` CLI | `tokio::process::Command`로 서브프로세스 호출 |

---

## 4. 구현 난이도를 낮추는 핵심 설계 원칙

1. **Compose 오케스트레이션은 CLI에 위임**
   * `bollard`는 Docker Engine API만 다루며 Compose 스택 로직이 없습니다.
   * 스택 기동/중지/재시작(`up -d`, `down`, `restart`, `pull`)은 호스트에 설치된 `docker compose` CLI를 직접 호출하는 편이 호환성과 안정성 면에서 유리합니다.
2. **인터랙티브 셸(`exec -it`)은 TUI 일시정지 방식 사용**
   * TUI 내부에 풀 터미널 에뮬레이터(PTY 파서)를 직접 구현하면 복잡도가 급격히 올라갑니다.
   * 사용자가 셸 진입을 요청하면 TUI raw mode/alternate screen을 잠시 해제(suspend)하고 `docker exec -it <container> bash/sh`로 제어권을 넘긴 뒤, 종료 시 TUI로 복귀합니다.
3. **작은 MVP부터 단계적 확장**
   * 처음부터 이미지 빌드나 네트워크 에디터까지 모두 넣지 않고, 핵심 관리 흐름부터 완성합니다.

---

## 5. 단계별 개발 로드맵

### Phase 1: MVP (핵심 관리 기능)
* **프로젝트(Compose) & 컨테이너 목록**: `com.docker.compose.project` 라벨 기준으로 그룹핑하여 트리/목록 표시
* **기본 제어**: Start / Stop / Restart (`bollard` 및 `docker compose`)
* **실시간 로그 뷰어**: 선택된 컨테이너 stdout/stderr 스트리밍 및 스크롤/검색
* **리소스 모니터링**: 컨테이너별 CPU%, 메모리 사용량(`stats` 스트림) 표시
* **셸 진입**: 단축키로 `docker exec -it` 실행 후 복귀

### Phase 2: Synology 스타일 확장
* **Compose 스택 관리**: `compose.yml` 경로 인식, 에디터 연동 편집 후 재배포(`up -d`)
* **이미지 / 볼륨 / 네트워크 탭**: 미사용 리소스 정리(`prune`), 상세 정보(포트, 마운트, 환경변수) 조회
* **컨테이너/스택 템플릿**: 자주 쓰는 구성 프리셋 원클릭 생성
