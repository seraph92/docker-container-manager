# AGENTS.md — dcm (Docker Container Manager, Rust TUI)

This file is for the implementing agent (Codex). Detailed specs live in `docs/` and are written in Korean.

## What to build
A single-binary Rust TUI (`dcm`) for managing Docker on a Linux server over SSH. The UI is centered on Compose projects, in the style of Synology Container Manager. Phase 1 covers:
- the project and container tree
- start, stop, restart, kill, and compose up/down/pull
- logs with follow and search
- CPU and memory stats
- `docker exec -it` shell
- inspect, processes, and YAML views
- history and alerts
- an English/Korean UI
- keyboard and mouse input

## Read first, in this order
1. `docs/04-implementation-plan.md`: working rules (§1), milestones M0 to M9 with acceptance criteria (§2), test stack (§3), tests (§4)
2. `docs/02-design.md`: architecture, crates, modules, data model, workers, terminal and shell handling, config, error handling
3. `docs/03-ui-spec.md`: screens, keymap, mouse, footer, theme, i18n key catalog (en/ko)
4. `docs/01-analysis.md`: requirements (FR-/NFR- IDs) and background (approved)
5. `docs/06-review-and-phase3.md`: review findings (RV-), ops work (OP-) and Phase 3 features (FR-N), with milestones M10 to M18. Read it before starting M10.

When documents conflict, follow this order: `03-ui-spec` > `02-design` > `01-analysis`. For items listed in `06-review-and-phase3`, that document wins until its milestone updates 01 to 04 (06 §5).

## Non-negotiable decisions ("반드시" in the docs)
- **No `crossterm::event::EventStream`.** Use the dedicated InputThread with a Pause/Resume handshake (02-design §7.2). Its internal reader steals stdin during `docker exec -it`.
- **Unidirectional flow:** `Msg → update(&mut AppState, Msg) → Vec<Effect>`. `update` does no I/O. Only the main task owns `AppState`; `StatsStore` is the only shared state.
- **Project-level operations go through the `docker compose` CLI. Container-level operations go through the Engine API (bollard).**
- bollard types never leave `src/docker/`. Everything else uses the domain models.
- Every draw registers its HitMap targets from M1 onward, even before mouse handling exists in M7.
- The terminal (raw mode, alternate screen, mouse capture, cursor) is restored on every exit path: normal exit, panic hook, SIGTERM, and SIGHUP.
- Never print to stdout or stderr while the TUI is active. Logging goes to a file only.
- Every user-visible string is an i18n key, with both en and ko filled in. English is the default.

## Tech stack (versions checked 2026-12-14)
`ratatui 0.30` (use the re-exported `ratatui::crossterm`, and do not add `crossterm` directly), `bollard 0.22` (default API 1.57 matches the target engine), `tokio 1`, `futures 0.3`, `ansi-to-tui 9`, `serde`/`toml 1`, `directories 6`, `clap 4`, `chrono`, `unicode-width 0.2`, `thiserror 2`, `anyhow` (main only), `tracing` + `tracing-appender`. Dev dependencies: `insta`, `tempfile`. Edition 2024. Do not use `async-trait`.

When you add a dependency, also add it to the table in 02-design §3.1.

## Target environment
Linux Mint 22.3 x86_64, Docker Engine 29.10.2 (API 1.57), Compose v5.8.1, cgroup v2, overlayfs. The user is in the `docker` group, so no sudo is needed. Rust 1.100.

## Commands
```sh
cargo build --release
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                      # unit, worker (FakeDocker), and UI snapshot tests
cargo test -- --ignored         # Docker integration tests; needs the test stack up:
docker compose -f tests/fixtures/compose/dcm-test/compose.yml up -d
```

## Working rules
- Implement milestones in order (M0 → M9). The app must run after each one.
- A milestone is done when all of these hold:
  - its acceptance criteria are met
  - build, fmt, clippy, and tests pass
  - new pure functions have unit tests
  - the `i18n_ko_complete` test passes
- Record any deviation from the design, and the results of manual checks, in `docs/05-implementation-notes.md` (format in 04 §1.3).
- If the docs leave a detail open, choose the simplest option and record it there.
- Use `unwrap()`/`expect()` outside tests only where failure is truly impossible, with a comment saying why.
- Pass compose and `docker exec` arguments with `Command::arg`. Never build a shell string. Validate shell candidates against `[A-Za-z0-9._/-]+`.
- Never log environment variable values.
