use clap::Parser;
use dcm::{
    app,
    cli::{Cli, Command, UpdateArgs},
    config::Config,
    terminal, update,
};
use directories::BaseDirs;
#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if let Some(Command::Update(args)) = cli.command {
        return run_update(args).await;
    }
    let dirs = BaseDirs::new()
        .ok_or(std::io::ErrorKind::NotFound)
        .map_err(std::io::Error::from)?;
    let _log = cli.logging(dirs.state_dir().unwrap_or(dirs.data_local_dir()));
    let path = cli
        .config
        .clone()
        .unwrap_or_else(|| dirs.config_dir().join("dcm/config.toml"));
    let (original, warning) = Config::load(&path);

    let config = cli.effective(&original, dirs.home_dir());
    let lang = config.general.language;
    let (api, engine, resolved_socket) =
        match dcm::docker::client::try_connect(cli.socket.as_deref(), lang).await {
            Ok(connected) => connected,
            Err(error) => {
                #[cfg(target_os = "linux")]
                if let dcm::docker::client::ConnectError::Permission { path, .. } = &error {
                    offer_docker_group(path, lang, cli.socket.is_some())?;
                }
                return Err(error.into());
            }
        };
    terminal::install_panic_hook();
    let state_dir = dirs.state_dir().unwrap_or(dirs.data_local_dir());
    let (history_path, legacy_history_path) = if cli.config.is_some() {
        (
            path.parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("history.jsonl"),
            None,
        )
    } else {
        (
            state_dir.join("dcm/history.jsonl"),
            Some(dirs.config_dir().join("dcm/history.jsonl")),
        )
    };
    let file = app::SettingsFile {
        path,
        socket: cli.socket.or(resolved_socket),
        log_path: cli
            .log_file
            .unwrap_or_else(|| state_dir.join("dcm/dcm.log")),
        history_path,
        legacy_history_path,
        original,
        backup: matches!(warning, Some(dcm::config::Warning::Invalid(_))),
    };
    if let Some(exe) = app::run(config, warning, file, api, engine).await? {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let err = std::process::Command::new(&exe)
                .args(std::env::args_os().skip(1))
                .exec();
            return Err(err.into());
        }
    }
    Ok(())
}

async fn run_update(args: UpdateArgs) -> anyhow::Result<()> {
    let current = format!("v{}", update::CURRENT_VERSION);
    if args.list {
        let releases = update::fetch_releases().await.map_err(anyhow::Error::msg)?;
        if releases.is_empty() {
            println!("No releases found.");
            return Ok(());
        }
        for rel in releases {
            let marker = if rel.tag_name == current { "*" } else { " " };
            let date = rel.published_at.get(..10).unwrap_or("");
            let pre = if rel.prerelease { " (prerelease)" } else { "" };
            if date.is_empty() {
                println!("{marker} {}{pre}", rel.tag_name);
            } else {
                println!("{marker} {:<12} {date}{pre}", rel.tag_name);
            }
        }
        return Ok(());
    }
    if args.check {
        match update::fetch_latest().await.map_err(anyhow::Error::msg)? {
            Some(latest) => println!("Update available: {current} -> {latest}"),
            None => println!("dcm {current} is up to date."),
        }
        return Ok(());
    }
    let target = match args.version {
        Some(tag) => tag,
        None => match update::fetch_latest().await.map_err(anyhow::Error::msg)? {
            Some(latest) => latest,
            None => {
                println!("dcm {current} is already up to date.");
                return Ok(());
            }
        },
    };
    if !update::valid_tag(&target) {
        return Err(anyhow::anyhow!("invalid release tag: {target}"));
    }
    println!("Installing dcm {target} (current: {current})...");
    let exe = update::install_release(&target)
        .await
        .map_err(anyhow::Error::msg)?;
    println!("Installed dcm {target} to {}", exe.display());
    Ok(())
}

// Only the local Docker socket may trigger this prompt. With -g and no -u,
// sudo retains the caller's UID and performs its own authentication on /dev/tty.
#[cfg(target_os = "linux")]
fn offer_docker_group(
    path: &std::path::Path,
    lang: dcm::i18n::Lang,
    explicit_socket: bool,
) -> std::io::Result<()> {
    use dcm::i18n::{Key, trf};
    use std::{
        io::{self, IsTerminal, Write},
        os::unix::process::CommandExt,
    };
    if !can_offer_group(
        path,
        std::env::var_os("SUDO_COMMAND").is_some(),
        io::stdin().is_terminal() && io::stderr().is_terminal(),
    ) {
        return Ok(());
    }
    eprint!(
        "{} ",
        trf(lang, Key::SudoGroup, &[("path", &path.to_string_lossy())])
    );
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    if !answer.trim().eq_ignore_ascii_case("y") {
        return Ok(());
    }
    let mut cmd = std::process::Command::new("/usr/bin/sudo");
    cmd.args(["-g", "docker", "--"])
        .arg(std::env::current_exe()?)
        .args(std::env::args_os().skip(1));
    if !explicit_socket {
        cmd.arg("--socket").arg(path);
    }
    Err(cmd.exec())
}

#[cfg(target_os = "linux")]
fn can_offer_group(path: &std::path::Path, already_elevated: bool, tty: bool) -> bool {
    tty && !already_elevated
        && matches!(
            path.to_str(),
            Some("/var/run/docker.sock" | "/run/docker.sock")
        )
}
#[cfg(target_os = "linux")]
#[test]
fn sudo_only_for_standard_interactive_socket_once() {
    use std::path::Path;
    let standard = Path::new("/var/run/docker.sock");
    assert!(can_offer_group(standard, false, true));
    assert!(can_offer_group(Path::new("/run/docker.sock"), false, true));
    assert!(!can_offer_group(standard, true, true));
    assert!(!can_offer_group(standard, false, false));
    assert!(!can_offer_group(Path::new("/tmp/docker.sock"), false, true));
}
