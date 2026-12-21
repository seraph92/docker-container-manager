# dcm · Docker Container Manager

English | [한국어](README.ko.md)

`dcm` is a single-binary Rust TUI for managing Docker containers by Compose project on Linux servers and macOS. Run it over SSH on a remote Linux host or in a local macOS terminal. Containers without a Compose project appear under the `Standalone` group.

For a complete walkthrough, see the [User Manual](docs/user-manual.md).

## Screenshot

![dcm TUI screenshot](docs/images/screenshot.png)

## Features

- **Project-Centered Tree**: View Compose projects, their containers, and `Standalone` containers at a glance; filter live and sort by name, status, CPU, or memory.
- **Live Resource Stats**: Real-time per-container and project-aggregated CPU, memory, network I/O, block I/O, and PID metrics with sparkline graphs.
- **Container & Compose Controls**: Start, Stop, Restart, and Kill containers via the Engine API, and run Compose `up -d`, `down`, `pull`, `start`, `stop`, and `restart` asynchronously with live job output.
- **Log Viewer**: Live follow, scroll-back pause (`PAUSED +N`), smart-case search, ANSI rendering or stripping, timestamp/wrap toggles, and `0600` file export (buffer or full log).
- **Interactive Shell (`docker exec -it`)**: Attach to a running container using configurable shell candidates (`bash`, `sh`, etc.) and cleanly restore the TUI on `exit`.
- **Inspect, Processes & YAML**: View container inspect details (with secret env masking toggle and label expansion), `top` process tables, and Compose YAML files with line numbers.
- **History & Alerts**: Track unexpected container exits (`die`), OOM events, healthcheck transitions, and job results in persistent history.
- [Phase 2 controls](docs/user-manual.md#phase-2-controls) include stack editing and templates, resource tabs, and project logs.
- **Bilingual & Accessible**: English (default) and Korean UI, full keyboard and mouse support (click, double-click, wheel), and `NO_COLOR` mode.

## Supported Platforms

- **Linux**: Verified on Linux Mint 22.3 x86_64 (Docker Engine 29.10.2, Compose v5.8.1).
- **macOS**: Automatic socket and Docker context discovery for Docker Desktop, OrbStack, Colima, and Rancher Desktop.
- **Windows**: Native Windows binaries are not supported (depends on Unix domain sockets and POSIX signals). On Windows, run `dcm` inside **WSL2** or over **SSH** to a Linux host.

## Installation & Quick Start

### Quick Install (no `git clone` or Rust required)

Downloads the latest prebuilt release binary for Linux (`x86_64` / `aarch64`) or macOS (`arm64` / `x86_64`), verifies its SHA-256 checksum, and installs it to `~/.local/bin/dcm`. If the `docker` CLI is present without the `docker compose` plugin, it also installs the official plugin to `~/.docker/cli-plugins/docker-compose` (no `sudo` required; pass `--skip-compose` to disable).

```sh
curl -fsSL https://raw.githubusercontent.com/seraph92/docker-container-manager/main/install.sh | sh
dcm
```

- Install a specific version:
  ```sh
  curl -fsSL https://raw.githubusercontent.com/seraph92/docker-container-manager/main/install.sh | sh -s -- --download v0.4.0
  ```
- Custom prefix (`<prefix>/bin/dcm`):
  ```sh
  curl -fsSL https://raw.githubusercontent.com/seraph92/docker-container-manager/main/install.sh | DCM_INSTALL_PREFIX=/usr/local sh
  ```
- You can also set `DCM_VERSION=v0.4.0` to pin a release tag.

### Build from Source

Requires Rust 1.100+ and Cargo, Unix socket access to the Docker daemon, the Docker Compose plugin for project actions, and the Docker CLI for interactive shells.

```sh
git clone https://github.com/seraph92/docker-container-manager.git
cd docker-container-manager
./install.sh
dcm
```

`install.sh` builds a release binary and installs it to `~/.local/bin/dcm`.

- Custom prefix: `./install.sh --prefix /custom/path` (installs to `<prefix>/bin/dcm`)
- Download prebuilt release binary (with SHA-256 verification): `./install.sh --download` (or `./install.sh --download v0.4.0`)
- Skip Cargo build: `./install.sh --no-build`
- Install via Cargo: `cargo install --path .`
- If `~/.local/bin` is not in your `PATH`, add `export PATH="$HOME/.local/bin:$PATH"` to your shell profile and reload it.

The binary is standalone. Use a UTF-8 terminal of at least **80×24** (side-by-side split starts at 120 columns; port column appears at 140 columns; English is the default language).

```sh
dcm --version
dcm --help
dcm --lang ko --no-mouse
dcm --socket /var/run/docker.sock
dcm --config ./config.toml --log-level debug --log-file ./dcm.log
NO_COLOR=1 dcm
```

### Socket Discovery Order

1. `--socket <PATH>`
2. `DOCKER_HOST=unix://<PATH>`
3. Active Docker context (`DOCKER_CONTEXT` or `~/.docker/config.json`)
4. `/var/run/docker.sock` and desktop runtime defaults (`~/.docker/run/docker.sock`, `~/.orbstack/run/docker.sock`, `~/.colima/default/docker.sock`, `~/.rd/docker.sock`, `~/.docker/desktop/docker.sock`)

> Remote `tcp://` and `ssh://` `DOCKER_HOST` targets are not supported. CLI `--lang` and `--no-mouse` flags apply only to the current session and do not overwrite your saved config. Log level precedence is `--log-level`, `DCM_LOG`, then `info` (`error`, `warn`, `info`, `debug`, `trace`).

## Basic Usage

On a Mac or in a browser SSH terminal, press **`m`** or click **`m Menu`** in the footer. Press `m` then `i` for images, `v` for volumes or `n` for networks. Use `a` to switch focus between list and detail.


Press `/` in the list to filter by container, project, or service name, then press `Enter`. Press `Enter` on a container to open its logs. Press `Esc` to cancel input, clear the filter, or return to the list.

| Scope | Keys | Action |
| --- | --- | --- |
| Global | `?` / `F1`, `,` / `F2` | Help, Settings |
| Global | `Tab`, `z`, `[` / `]`, `1`–`5` | Switch focus, zoom detail pane, prev/next tab, select tab by order |
| Global | `H`, `J`, `M` | History & alerts, Jobs & output, Toggle mouse capture |
| Global | `q`, `Ctrl+C` | Quit, Quit immediately |
| List | `j` / `k`, Arrows, `g` / `G`, `PgUp` / `PgDn`, `Ctrl+u` / `Ctrl+d` | Move line, top/bottom, page, half-page |
| List | `h` / `l`, `Space`, `o` | Collapse/expand, toggle expand, cycle sort (name/status/cpu/mem) |
| List | `i`, `y`, `e` | Info tab, Project YAML tab, Interactive shell |
| Container / Project | `s`, `S`, `r` | Start, Stop, Restart |
| Container | `K` | Kill (`SIGKILL`) |
| Project | `u`, `D`, `p` | `compose up -d`, `down`, `pull` |
| Info | `v`, `L` | Toggle env secret masking, expand labels |
| Logs | `g`, `G`, `f`, `/`, `n` / `N` | Top, follow bottom, toggle follow, search, next/prev match |
| Logs | `t`, `w`, `h` / `l`, `s`, `x` | Timestamps, line wrap, horizontal scroll, save to file, clear buffer |
| Confirm Modal | `Tab`, `Enter`, `y`, `n`, `Esc` | Switch button, select, confirm, cancel, close |
| Jobs Modal | `j` / `k`, `PgUp` / `PgDn`, `c` | Select job, scroll output, cancel running Compose job |

- **Mouse**: Double-click a container to open logs, double-click a project or click its triangle to expand/collapse, and scroll the panel under the pointer. Use `Shift`+drag or press `M` to disable mouse capture when copying text.
- **Project Locking & Ghost State**: Concurrent operations on the same target or parent/child targets are locked while a job runs. Projects whose containers disappear remain in a dimmed `ghost` state during the session if their working directory is known, allowing `u` (`compose up -d`).
- **Shell**: Type `exit` to return to the TUI. If shell startup fails, read the error and press `Enter` to return.
- **Log Search & Retention**: Search is case-sensitive only when the query contains uppercase characters. Scrolling up pauses follow and shows `PAUSED +N`. Retention limits: 500 history entries, 50 jobs, 5,000 job output lines, and 1 MiB per YAML file.

## Configuration

Open Settings with `,` or `F2`, select an item with `j` / `k`, and change values with `←` / `→`. Changes are saved immediately.

- **Linux**: `$XDG_CONFIG_HOME/dcm/config.toml` (typically `~/.config/dcm/config.toml`)
- **macOS**: `~/Library/Application Support/dcm/config.toml`

No config file is created until your first setting change. On parse errors, `dcm` starts with defaults and backs up the previous file to `.bak` on save.

```toml
[general]
language = "en"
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

## Security Notes

[Report a security issue privately](SECURITY.md). Explicit `mask_patterns` lists replace the defaults. Review existing settings after upgrading.

- **Docker Socket Privileges**: Access to the Docker socket is effectively equivalent to root privileges on the host. Run `dcm` only under trusted accounts.
- **Trusted Compose Projects**: Project operations (`up`/`down`/`pull`, etc.) execute `docker compose` using the working directory and config file paths recorded in container labels. Only operate on trusted projects. (`Down` removes containers and networks while preserving volumes; `Kill` and `Down` default to **Cancel**.)
- **Secret Exposure**: Environment variable masking (`security.mask_env`) applies to the Info tab. YAML files, logs, and job outputs may still contain sensitive values—exercise caution before sharing screens or exported files.
- **File Permissions & Logging**: Saved log files use `0600` permissions (directory `0700`), and debug logs never record environment variable values.

## Troubleshooting

- **Socket Errors**: Verify daemon health and socket permissions with `docker version` as the same user.
- **Disabled Project Actions**: Check `docker compose version` and verify that the YAML paths shown in the Info tab still exist on the host.
- **Disconnects**: On daemon disconnect, the last list dims and reconnects automatically with exponential backoff (1s up to 30s).
- **Debug Logs**: Written to `$XDG_STATE_HOME/dcm/dcm.log` (typically `~/.local/state/dcm/dcm.log`). Check the bottom of the Help modal (`?`) for active config and log paths.
- **Terminal Recovery Test**: `DCM_DEBUG_PANIC=1 dcm` triggers an intentional panic 2 seconds after startup to verify terminal restoration.

## Development & Verification

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Ignored Docker integration tests require the dedicated test stack (includes crash/OOM fixtures and tests a 3+ minute log follow):

```sh
docker compose -f tests/fixtures/compose/dcm-test/compose.yml up -d
cargo test -- --ignored
docker compose -f tests/fixtures/compose/dcm-test/compose.yml down
```

See the [User Manual](docs/user-manual.md), [Design Docs](docs/README.md), and [Implementation Notes](docs/05-implementation-notes.md) for more details.

## License

[MIT](LICENSE) © 2026 seraph92.
