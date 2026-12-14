use clap::Parser;
use dcm::{app, cli::Cli, config::Config, terminal};
use directories::BaseDirs;
#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let dirs = BaseDirs::new()
        .ok_or(std::io::ErrorKind::NotFound)
        .map_err(std::io::Error::from)?;
    let _log = cli.logging(dirs.state_dir().unwrap_or(dirs.data_local_dir()));
    let path = cli
        .config
        .clone()
        .unwrap_or_else(|| dirs.config_dir().join("dcm/config.toml"));
    let (original, warning) = Config::load(&path);
    terminal::install_panic_hook();
    let config = cli.effective(&original, dirs.home_dir());
    let (api, engine, resolved_socket) =
        dcm::docker::client::connect_with_socket(cli.socket.as_deref(), config.general.language)
            .await
            .map_err(anyhow::Error::msg)?;
    let file = app::SettingsFile {
        path,
        socket: cli.socket.or(resolved_socket),
        log_path: cli.log_file.unwrap_or_else(|| {
            dirs.state_dir()
                .unwrap_or(dirs.data_local_dir())
                .join("dcm/dcm.log")
        }),
        original,
        backup: matches!(warning, Some(dcm::config::Warning::Invalid(_))),
    };
    app::run(config, warning, file, api, engine).await?;
    Ok(())
}
