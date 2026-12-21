# Changelog

## 0.4.2 — 2026-12-21

### Added
- In-app `docker compose` plugin check on startup with a prompt to download, SHA-256 verify, and install the official plugin into `~/.docker/cli-plugins/docker-compose` without `sudo`.
- Automatic `docker compose` CLI plugin installation in `install.sh` when missing (opt out with `--skip-compose`).

## 0.4.1 — 2026-12-21

### Added
- `dcm update` CLI subcommand (`--list`, `--check`, and `<TAG>` for installing or rolling back releases directly without opening the TUI).
- Automatic release download mode in `install.sh` when piped via `curl ... | sh` (no `git clone` or Rust required), plus `DCM_VERSION` environment variable support.

## 0.4.0 — 2026-12-21

### Added
- Non-blocking startup check for the latest GitHub release with an in-app prompt to download, verify (`SHA256SUMS.txt`), atomically replace the binary, and restart (`--no-update-check`, `DCM_NO_UPDATE_CHECK=1`, or `general.check_updates = false` to disable).
- Version switcher / rollback modal via the `m` menu (`V`) to browse GitHub releases and switch to any version.
- Selectable Compose editor (`general.editor`) in Settings (`,`) and `config.toml`, filtered to editors installed in `PATH` with clear error reporting for missing configured commands.

## 0.3.0 — 2026-12-15

### Added
- Structured V2 history entries (`history.jsonl`) with live re-translation on language switch and category filtering (`f`) in the History modal (FR-N05).
- Restart loop detection with configurable threshold/window (`[alerts]`), `↻N` list badge, and loop-suppressed die alerts (FR-N01).
- Per-second network and disk I/O throughput rates on the Stats tab for containers and projects (FR-N02).
- `IMAGE` column in the container list at terminal width ≥ 160 (FR-N03).
- Alert command hook (`alerts.command`) executing user-configured argv without a shell, with `DCM_*` env vars, 4-way concurrency limit, and 10s timeout (FR-N04).
- Compose service-level Up (`U`) and Pull (`P`) actions, also available in the `m` menu (FR-N06).
- Remote Docker SSH socket forwarding guide in the user manual (FR-N07).

### Distribution
- Added static Linux musl release binaries (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`) via `cargo-zigbuild` (OP-05).
- Added `install.sh --download [TAG]` with SHA256SUMS verification (OP-06).

## 0.2.0 — 2026-12-15

### Added
- Phase 2 Compose stack workflows (scan stack roots, create/edit/unregister stacks, build, recreate, remove).
- Docker resource views (Images, Volumes, Networks), volume creation, and registry login handling.
- Project-wide aggregated logs, regex log search, and keyboard/mouse action menu (`m`).
- Deploy diff modal with secret masking and Compose validation error viewer after editing.
- In-app Stack Roots manager inside Settings (`,`).
- CI Docker integration test job and `cargo audit` check.

### Fixed
- Extracted effect runtime (`app/effects.rs`) and made `Unregister` and `history.jsonl` writes non-blocking (RV-01, RV-01b).
- Preserved incoming messages in a bounded queue while the TUI is suspended for shell/editor/login (RV-02).
- Supported `VISUAL` and argument-bearing `EDITOR` commands without shell interpolation, and surfaced `compose config` stderr (RV-03).
- Validated Docker Hub repository names, handled missing `curl`, and restricted tag listing to Docker Hub (RV-04).
- Stabilized CPU/MEM list sorting with 5s interval and 2s input-idle debounce (RV-05).
- Allowed adding/removing stack roots at runtime without restarting (RV-06).
- Moved default `history.jsonl` to XDG state directory with automatic migration from config directory (RV-07).

## 0.1.0 — 2026-12-14

First public release of dcm.

- Browse Compose projects and standalone containers in a keyboard- and mouse-driven terminal interface.
- Manage containers and Compose projects, follow and search logs, and open an interactive shell.
- Monitor CPU and memory, inspect container details, view processes and Compose YAML, and review session alerts.
- Choose English or Korean. Configure environment masking and export logs to private files.
