# docs — Docker Container Manager (dcm)

| 문서 | 단계 | 상태 | 내용 |
| :--- | :--- | :--- | :--- |
| [`../DESIGN.md`](../DESIGN.md) | 초안 | 입력 | 처음 구상 (Gemini와 논의한 설계 초안) |
| [`01-analysis.md`](01-analysis.md) | 분석 | 승인됨 (2026-12-14) | 요구사항, 환경 검증, 기술 이슈, 결정 사항, Synology 대비 분석 |
| [`02-design.md`](02-design.md) | 설계 | 승인됨 (2026-12-14) | 아키텍처, 크레이트, 모듈 구조, 데이터 모델, worker, 터미널/셸, 설정, 오류 처리 |
| [`03-ui-spec.md`](03-ui-spec.md) | 설계 | 승인됨 (2026-12-14) | 화면 와이어프레임, 키맵, 마우스, 푸터, 테마, 다국어 키 목록 |
| [`04-implementation-plan.md`](04-implementation-plan.md) | 설계(인계) | 승인됨 (2026-12-14) | Codex 작업 지침, 마일스톤 M0~M9와 수용 기준, 테스트 스택, 추적표 |
| [`05-implementation-notes.md`](05-implementation-notes.md) | 구현 | M0~M9 검증 기록 | 설계 편차 기록, 수동 검증 기록 |
| [`06-review-and-phase3.md`](06-review-and-phase3.md) | 검토·설계(인계) | 승인됨 (2026-12-15) | 코드 검토 결과(RV), 운영 개선(OP), Phase 3 기능(FR-N), 마일스톤 M10~M18 |
| [`user-manual.md`](user-manual.md) | User Guide (EN) | Latest | Installation, layout, keybindings, logs, shell, config, troubleshooting |
| [`user-manual.ko.md`](user-manual.ko.md) | 사용자 가이드 (KO) | 최신 | 설치, 화면 구성, 단축키, 로그, 셸, 설정, 문제 해결 |

읽는 순서: 01 → 02 → 03 → 04 → 06. 구현자는 04의 1절(작업 지침)부터 읽는다.

구현 담당(Codex)용 요약 지침: 프로젝트 루트의 [`../AGENTS.md`](../AGENTS.md)
