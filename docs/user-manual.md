# dcm User Manual

English | [한국어](user-manual.ko.md)

`dcm` (Docker Container Manager) is a single-binary Terminal UI (TUI) for managing Docker containers by Compose project on Linux servers and macOS.

---

## Table of Contents

1. [Supported Platforms & Requirements](#1-supported-platforms--requirements)
2. [Installation & Startup](#2-installation--startup)
3. [Screen Layout](#3-screen-layout)
4. [Navigating, Filtering & Sorting](#4-navigating-filtering--sorting)
5. [Container & Compose Controls](#5-container--compose-controls)
6. [Detail Pane (Info, Stats, Procs, YAML)](#6-detail-pane-info-stats-procs-yaml)
7. [Log Viewer & Exporting](#7-log-viewer--exporting)
8. [Interactive Shell (`docker exec -it`)](#8-interactive-shell-docker-exec--it)
9. [History & Alerts](#9-history--alerts)
10. [Mouse Controls](#10-mouse-controls)
11. [Settings & `config.toml`](#11-settings--configtoml)
12. [Troubleshooting](#12-troubleshooting)

---

## 1. Supported Platforms & Requirements

- **Supported OS**:
  - **Linux** (x86_64, etc.; verified on Linux Mint 22.3 / Docker Engine 29.10.2 / Compose v5.8.1)
  - **macOS** (Docker Desktop, OrbStack, Colima, Rancher Desktop)
  - **Windows**: Native Windows binaries are not supported. On Windows, build and run `dcm` inside **WSL2**, or connect to a Linux server over **SSH**.
- **Requirements**:
  - Access to the Docker Unix socket (e.g. `docker` group membership)
  - `docker compose` plugin for Compose project operations (`up`/`down`/`pull`, etc.)
  - `docker` CLI for interactive shells (`e`)
  - **UTF-8 terminal** with a minimum size of **80×24** (below 80×24, a resize prompt is shown)

---

## 2. Installation & Startup

### Installation

#### Quick Install with `curl` (Recommended)

Download the latest prebuilt release binary without cloning the repository or installing Rust (SHA-256 verified):

```sh
curl -fsSL https://raw.githubusercontent.com/seraph92/docker-container-manager/main/install.sh | sh
```

- Specific version:
  ```sh
  curl -fsSL https://raw.githubusercontent.com/seraph92/docker-container-manager/main/install.sh | sh -s -- --download v0.4.0
  ```
- Custom prefix (`<prefix>/bin/dcm`):
  ```sh
  curl -fsSL https://raw.githubusercontent.com/seraph92/docker-container-manager/main/install.sh | DCM_INSTALL_PREFIX=/usr/local sh
  ```
- You can also set `DCM_VERSION=v0.4.0` to pin a release tag.

#### Build from Source

```sh
./install.sh
```

- Installs to `~/.local/bin/dcm` by default.
- Use `--prefix` to change the target directory (`<prefix>/bin/dcm`):
  ```sh
  ./install.sh --prefix /usr/local
  ```
- Pass `--download [TAG]` to download a prebuilt release binary instead of building.
- Pass `--no-build` if you have already run `cargo build --release`.
- Alternatively, install with `cargo install --path .`.

### CLI Options

```sh
dcm [OPTIONS]
```

| Option | Description |
| --- | --- |
| `--lang <en\|ko>` | Override UI language for this run (default: `en`; does not modify config) |
| `--no-mouse` | Disable mouse capture for this run (does not modify config) |
| `--no-update-check` | Skip the startup GitHub release check for this run |
| `--socket <PATH>` | Specify the Docker Unix socket path directly |
| `--config <PATH>` | Specify a custom `config.toml` path |
| `--log-level <LEVEL>` | Set log level (`error`, `warn`, `info`, `debug`, `trace`) |
| `--log-file <PATH>` | Specify the debug log file path |
| `--version` | Print version |
| `--help` | Print help |

### Docker Socket Discovery Order

1. `--socket <PATH>`
2. `DOCKER_HOST=unix://<PATH>`
3. Active Docker context (`DOCKER_CONTEXT` env var or `~/.docker/config.json`)
4. Default socket paths:
   - `/var/run/docker.sock`
   - `~/.docker/run/docker.sock`
   - `~/.orbstack/run/docker.sock`
   - `~/.colima/default/docker.sock`
   - `~/.rd/docker.sock`
   - `~/.docker/desktop/docker.sock`

> Remote `tcp://` and `ssh://` `DOCKER_HOST` targets are not supported.

---

## 3. Screen Layout

The layout adapts automatically to the terminal width:

- **80–119 columns**: Top (list) / Bottom (detail) vertical split
- **120+ columns**: Left (list) / Right (detail) horizontal split
- **140+ columns**: Adds a port mapping column to the container list

The screen consists of four main areas:

1. **Top Summary Bar**: Displays Docker version, project count, running/total containers, and aggregate CPU/memory usage. Unread alerts or failed jobs appear as a `⚠ N` badge on the right.
2. **Project / Container Tree**: Lists Compose projects with their containers, plus a `Standalone` group for containers without Compose labels.
3. **Detail Pane**: Displays `Info`, `Logs`, `Stats`, `Procs`, and `YAML` tabs for the selected item.
4. **Status Line & Footer**: Shows search/filter prompts, toast notifications, reconnect countdowns, and clickable context-aware key hints at the bottom.

---

## 4. Navigating, Filtering & Sorting

### Navigation

| Keys | Action |
| --- | --- |
| `j` / `↓`, `k` / `↑` | Move down / up one row |
| `g` / `Home`, `G` / `End` | Jump to first / last row |
| `PgUp` / `PgDn` | Page up / down |
| `Ctrl+u` / `Ctrl+d` | Half-page up / down |
| `h` / `←`, `l` / `→` | Collapse / expand project |
| `Space` | Toggle project expand/collapse |

### Filtering (`/`)

1. Press `/` in the list.
2. Type part of a project, container, or Compose service name (case-insensitive).
3. Matching rows filter live and collapsed projects expand automatically.
4. Press `Enter` to keep the filter while navigating, or `Esc` to clear and return.

### Sorting (`o`)

Press `o` in the list to cycle the sort order (saved immediately):

`name` → `status` → `cpu` → `mem`

### Special States

- **`Standalone`**: Holds containers without Compose project labels.
- **Ghost Projects**: Projects whose containers have all disappeared remain dimmed during the session if their working directory is known. Use `u` to deploy or `B` to build and deploy.
- **Disconnected**: On daemon disconnect, the list dims and `dcm` retries with exponential backoff (1s up to 30s).

---

## 5. Container & Compose Controls

### Container Operations (Engine API)

| Key | Action | Confirmation |
| --- | --- | --- |
| `s` | Start | Immediate |
| `S` | Stop | Yes |
| `r` | Restart | Yes |
| `K` | Kill (`SIGKILL`) | Yes (defaults to **Cancel**) |

### Project Operations (`docker compose` CLI)

| Key | Action | Confirmation |
| --- | --- | --- |
| `u` | `docker compose up -d` | Yes |
| `D` | `docker compose down` (preserves volumes) | Yes (defaults to **Cancel**) |
| `p` | `docker compose pull` | Yes |
| `s` | `docker compose start` | Yes |
| `S` | `docker compose stop` | Yes |
| `r` | `docker compose restart` | Yes |

> Project operations use the working directory and Compose file paths from container labels. They are disabled if the files moved/disappeared or `docker compose` is unavailable.

### Jobs Modal (`J`) & Locking

- While a job is running, conflicting operations on the same target or its parent/child targets are locked. Different projects can run in parallel.
- Press `J` to inspect the last 50 jobs, their durations, and live command output.
- Press `c` on a running Compose job to cancel it (terminates the CLI process; changes already applied by Docker remain).

---

## 6. Detail Pane (Info, Stats, Procs, YAML)

### Focus, Zoom & Tabs

| Key | Action |
| --- | --- |
| `Tab` | Switch focus between List and Detail panes |
| `z` | Toggle full-screen zoom on Detail pane |
| `[` / `]` | Previous / Next tab |
| `1`–`5` | Jump to tab by displayed order |
| `Esc` | Unzoom or return focus to List |

### Tab Overview

- **Info (`i`)**:
  - Container: Image, state, ports, mounts, networks, labels, and environment variables.
  - Env values matching `security.mask_patterns` are masked (`•••`) by default; press `v` while focused to toggle masking.
  - Press `L` while focused to expand/collapse container labels.
  - Project: Working directory, Compose file status, and per-service CPU/memory summary.
- **Stats**: Live CPU%, memory usage/limit, network RX/TX, block I/O, PIDs, and sparkline graphs (per-container or project sum).
- **Procs**: Periodically refreshed `top` process table for running containers.
- **YAML (`y`)**: Compose file contents with line numbers for projects (up to 1 MiB per file).

---

## 7. Log Viewer & Exporting

Select a container and press `Enter` (or switch to the Logs tab) to stream logs.

| Key | Action |
| --- | --- |
| `f` | Toggle live follow |
| `G` | Jump to bottom and resume follow |
| `g` | Jump to top of buffer (pauses follow) |
| `j` / `k` / Arrows / `PgUp` / `PgDn` | Vertical scroll (shows `PAUSED +N` when paused) |
| `h` / `l` | Horizontal scroll (when wrap is off) |
| `t` | Toggle timestamps |
| `w` | Toggle line wrap |
| `/` | Search logs (case-sensitive only if query has uppercase letters) |
| `n` / `N` | Next / Previous search match |
| `x` | Clear in-memory log buffer |
| `s` | Open Save Log modal |

### Saving Logs (`s`)

1. Press `Tab` to move between fields and `Space` to toggle **scope (buffer / full log)** and **timestamps**.
2. Confirm or edit the output path and press `Enter`.
3. Default directory is `~/dcm-logs`, created with `0700` permissions; log files are written with `0600` permissions.

---

## 8. Interactive Shell (`docker exec -it`)

1. Select a running container and press `e`.
2. `dcm` suspends the TUI and attaches via `docker exec -it`, trying `shell.candidates` (default `["bash", "sh"]`) in order.
3. Type `exit` inside the container to return cleanly to the TUI and refresh the list.
4. If no candidate shell exists or `docker exec` fails, read the error message and press `Enter` to return.

---

## 9. History & Alerts

- Press `H` to view persistent history (up to 500 entries) covering job results, connection events, and container alerts.
- Alerts are triggered (with a toast and `⚠` badge increment) for:
  - Unexpected container exit (`die` — exits caused by your own `Stop`/`Restart`/`Kill`/`Down` actions are suppressed)
  - Container OOM events
  - Healthcheck transitions to `unhealthy` and recovery to `healthy`

---

## 10. Mouse Controls

- **Project rows**: Click the triangle (`▾`/`▸`) or double-click the row to expand/collapse.
- **Container rows**: Click to select; double-click to open logs.
- **Tabs / Footer / Modals**: Click to switch tabs, trigger footer actions, adjust settings, or click dialog buttons.
- **Wheel**: Scrolls whichever panel or modal is under the pointer.
- **Copying text**: Use `Shift`+drag, or press `M` to temporarily disable mouse capture and drag normally (`M` again to re-enable).

---

## 11. Settings & `config.toml`

Press `,` or `F2` to open Settings. Select a row with `j` / `k` and change values with `←` / `→`. Changes save immediately.

- **Config path**:
  - Linux: `$XDG_CONFIG_HOME/dcm/config.toml` (default `~/.config/dcm/config.toml`)
  - macOS: `~/Library/Application Support/dcm/config.toml`
- No config file is created until you make a change. Invalid TOML falls back to defaults and backs up the old file to `.bak` on the next save.

### Configuration Reference

| Section | Key | Default | Allowed / Description |
| --- | --- | --- | --- |
| `[general]` | `language` | `"en"` | `"en"`, `"ko"` |
| `[general]` | `mouse` | `true` | `true`, `false` |
| `[refresh]` | `resync_interval_secs` | `10` | `5`, `10`, `30`, `60` |
| `[refresh]` | `stats_enabled` | `true` | `true`, `false` |
| `[logs]` | `tail_lines` | `500` | `100`, `500`, `1000`, `5000` |
| `[logs]` | `buffer_lines` | `10000` | `5000`, `10000`, `50000` |
| `[logs]` | `timestamps` | `false` | `true`, `false` |
| `[logs]` | `wrap` | `true` | `true`, `false` |
| `[logs]` | `ansi` | `"render"` | `"render"`, `"strip"` |
| `[logs]` | `save_dir` | `"~/dcm-logs"` | Default directory for exported logs |
| `[shell]` | `candidates` | `["bash", "sh"]` | Shell candidates (`[A-Za-z0-9._/-]+`) |
| `[shell]` | `pass_term` | `true` | Pass `TERM` to `docker exec` |
| `[security]` | `mask_env` | `true` | Mask matching env values in Info tab |
| `[security]` | `mask_patterns` | `["PASS", "SECRET", "TOKEN", "KEY", "PWD", "CREDENTIAL", "DATABASE_URL", "REDIS_URL", "MONGODB_URI", "CONNECTION_STRING", "DSN", "AUTHORIZATION"]` | Case-insensitive key substrings |
| `[ui]` | `show_oneoff` | `true` | Show Compose one-off containers |
| `[ui]` | `sort` | `"name"` | `"name"`, `"status"`, `"cpu"`, `"mem"` |

- Run `NO_COLOR=1 dcm` to strip colors and render using reversed selection and bold focus borders only.

---

## 12. Troubleshooting

- **Socket errors (`PermissionDenied` / `NotFound`)**: Run `docker version` as the same user to confirm the daemon is running and socket permissions are valid.
- **Disabled project actions**: Verify `docker compose version` works and check the Info tab to ensure the Compose YAML paths exist on the host.
- **Debug logs**: Stored at `$XDG_STATE_HOME/dcm/dcm.log` (default `~/.local/state/dcm/dcm.log`). The active config and log paths are shown at the bottom of the Help modal (`?`).
- **Terminal recovery**: `Ctrl+C` restores the terminal on exit. For testing, `DCM_DEBUG_PANIC=1 dcm` triggers an intentional panic 2 seconds after startup to verify terminal cleanup.

---

## 13. Phase 3 Features (Editor, Alerts Hook, Service Up/Pull, Remote Docker)

### Editor (`VISUAL` / `EDITOR`)
- When editing a Compose file (`m` → `e` or `F3`), `dcm` uses `general.editor` if configured in Settings (`,`) or `config.toml` (`"auto"`, `"nano"`, `"vim"`, `"nvim"`, `"vi"`, or a custom command).
- When `general.editor` is `"auto"` (default), `dcm` checks `VISUAL`, `EDITOR`, `nano`, then `vi` in order.
- `VISUAL` and `EDITOR` values are split on ASCII whitespace only (`code --wait` → `["code", "--wait"]`); shell quotes are not parsed.
- After saving, `dcm` runs `docker compose config --quiet` and shows either the validation error modal (`e` to edit again) or a secret-masked diff modal before deploying.

### Service-Level Up & Pull
- Select a regular (non-oneoff) container belonging to a Compose project and press `U` (`compose up -d -- <service>`) or `P` (`compose pull -- <service>`). Both are also available in the `m` menu.

### Alert Command Hook (`[alerts]`)
- `alerts.command` runs only while `dcm` is running (alerts occurring while suspended in a shell/editor are queued and dispatched on resume).
- Up to 4 hooks run concurrently with a 10-second timeout; commands run directly via `argv` without a shell.
- Environment variables passed: `DCM_EVENT` (`oom`, `died`, `unhealthy`, `recovered`, `restart_loop`), `DCM_CONTAINER`, `DCM_CONTAINER_ID`, `DCM_PROJECT`, `DCM_EXIT_CODE`, `DCM_COUNT`, `DCM_MESSAGE`.
- Examples in `config.toml`:
  ```toml
  [alerts]
  restart_loop_count = 3
  restart_loop_window_secs = 300
  command = ["notify-send", "dcm"]
  ```
  Because stdin is `/dev/null`, piping to `curl -d @-` will not work. If you need shell expansion (at your own responsibility), invoke `sh` explicitly:
  ```toml
  command = ["sh", "-c", "curl -fsS -d \"$DCM_MESSAGE\" https://ntfy.example/dcm"]
  ```

### Viewing Remote Docker Over SSH
1. **Recommended**: SSH into the remote host and run `dcm` there directly.
2. **Alternative (SSH socket forwarding)**:
   ```sh
   ssh -nNT -L /tmp/dcm-remote.sock:/var/run/docker.sock user@host
   dcm --socket /tmp/dcm-remote.sock
   ```
   - **Works**: Container start/stop/restart/kill, logs, stats, inspect, processes, interactive shell.
   - **Does not work**: Compose project actions, YAML view/edit, and stack root scanning (Compose file paths live on the remote host, so `files_ok = false` blocks project actions locally).
   - Keep the forwarded socket file readable/writable only by your local user (`chmod 600` or place it inside a `0700` directory).

### Self-Update & Version Rollback
- On startup, `dcm` checks GitHub Releases in the background (disable via `--no-update-check`, `DCM_NO_UPDATE_CHECK=1`, or `general.check_updates = false` in `config.toml`).
- If a newer release exists, a prompt asks whether to download, verify (`SHA256SUMS.txt`), atomically replace the running binary, and restart `dcm`.
- To check, list, or switch versions from the CLI:
  - `dcm update --list` — list available GitHub releases
  - `dcm update --check` — check whether a newer release is available
  - `dcm update` — download and install the latest release
  - `dcm update <TAG>` — install or roll back to a specific release (e.g. `dcm update v0.3.0`)
- To switch or roll back to any release version at any time in the TUI, open the menu (`m`) and press `V`, select a version, and confirm.

## Phase 2 controls

### Browser SSH and macOS

On a Mac or in a browser SSH terminal, press **`m`** or click **`m Menu`** in the footer. Press `m` then `i` for images, `v` for volumes or `n` for networks. Use `a` to switch focus between list and detail.

Focus the Antigravity Remote terminal and type the keys **in sequence**. For `m i`, release `m` before pressing `i`. You can also move with ↑↓ or j/k and press Enter, or click a menu item. Press q to close the menu or resource screen. On the main screen q quits.

Use 1, 2, 3 to switch between images, volumes and networks. Use ↑↓ to cycle stack roots or log export fields. While editing, letter keys insert text. Esc cancels input. Use `m h` for help and `m s` for settings.

### Stack setup and shortcuts

Add trusted, existing stack directories to your config under `[general]`. Scanning is disabled by default.

```toml
[general]
stack_roots = ["~/stacks", "/srv/compose"]
```

Each immediate child directory is checked for the first of `compose.yaml`, `compose.yml`, `docker-compose.yaml` and `docker-compose.yml`. Use unique directory names that match your project names. Docker labels take precedence for existing containers. Down stacks use the directory name.

| Keys | Action |
|---|---|
| `m e` (F3) | Edit the first Compose file using a single executable in `$EDITOR`, falling back to nano or vi. After a successful exit, all files must pass `config --quiet` before deployment confirmation. |
| `m w` / `m r` (F4 / F8) | Create an nginx / Redis stack. Tab switches roots. Enter a new directory name. Cancelling deployment keeps the files. |
| B / R / X | Build and deploy a project / recreate all replicas of the selected Compose service / remove a container without force. |
| `m i` / `m v` / `m n` (F5 / F6 / F7) | Images / volumes / networks. Use arrows to select, r to refresh, d to delete, P to prune across the host and Esc to return. Confirm changes with y. |
| `m t` (F9) | Enter two Unix timestamps in seconds on the Logs tab. Zero leaves a bound open. Use `0 0` to reset. |
| `m x` (F10) | Run a command such as `ls -la /tmp` in a running container. Whitespace separates arguments. Quotes and pipes have no shell semantics. |
| `m u` / `m d` (F11 / F12) | Bring a scanned stack down with D first. Enter the project name and confirm with y. F11 creates `.dcm-ignore` to hide it until you remove the marker. F12 deletes only the displayed Compose file. |

- Project tab 4 merges logs in arrival order with container names. Use `/` and a query such as `re:error[0-9]+` for regex search. Project exports use the current buffer.
- In Images, `u` compares the first tag's registry digest, `p` pulls by name and tag, and `/` searches Docker Hub. Press Enter for tags and again to choose one. Tag lookup requires curl and shows up to 100 tags.
- In Networks, use `n` to create a bridge and `+` or `-` to connect or disconnect a container.
- Usage includes stopped containers. P uses Docker's default scope for dangling images, unused anonymous volumes or unused networks. Pruning volumes deletes data.
- Right-click a tree row for actions. H shows the last 500 history entries saved in `history.jsonl` beside your config.

### Image access and new volumes

- In `m i`, `u` checks for updates. If the Compose project and service labels match the generated tag, dcm skips the remote lookup. Return with `q` and use `B` on the project to build and deploy after confirmation.
- When a registry denies access, dcm retries the read with Docker Buildx and your saved Docker credentials. If denied again, verify the displayed host and press `l` (lowercase L), then `y` to run Docker login. Retry `u` or `p` afterward. Docker may save credentials according to its configuration. Private repositories require read access.
- On Linux, if access to the standard Docker socket is denied at startup, press `y` and Enter to retry via `sudo -g docker`. This runs as your user with the docker group for the session, subject to sudo policy. Enter a password only at sudo's terminal prompt if requested. Registry authentication failures do not trigger sudo.
- Press `m v`, then `n`, type a unique name, press Enter and confirm with `y` to create an empty local volume. Use at least two characters starting with a letter or digit. Dots, underscores and hyphens are allowed. The new volume is selected automatically.
