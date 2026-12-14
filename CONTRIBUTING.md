# Contributing to dcm

Use a Rust 1.100+ toolchain on Linux or macOS. See [AGENTS.md](AGENTS.md) for architecture and [docs](docs/README.md) for the design notes.

Keep changes focused and add regression tests. For new interface text, include both English and Korean translations. For screen changes, review snapshot differences before accepting them.

Run these checks from the repository root.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

Use a disposable Docker environment for the [integration tests](README.md#development--verification). The fixtures intentionally crash and exhaust a container memory limit. Do not attach production logs or configuration to a pull request. Follow [SECURITY.md](SECURITY.md) for security reports.
