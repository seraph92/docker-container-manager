use crate::{config::Config, i18n::Lang};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
use tracing_appender::non_blocking::WorkerGuard;
#[derive(clap::Parser)]
#[command(version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
    #[arg(long, value_name = "PATH")]
    pub socket: Option<PathBuf>,
    #[arg(long, value_name = "PATH")]
    pub config: Option<PathBuf>,
    #[arg(long)]
    pub lang: Option<Lang>,
    #[arg(long)]
    pub no_mouse: bool,
    #[arg(long)]
    pub no_update_check: bool,
    #[arg(long,value_name="LEVEL",value_parser=["error","warn","info","debug","trace"])]
    pub log_level: Option<String>,
    #[arg(long, value_name = "PATH")]
    pub log_file: Option<PathBuf>,
}

#[derive(clap::Subcommand, Debug, PartialEq, Eq)]
pub enum Command {
    /// Check for updates, list available releases, or install a specific version
    Update(UpdateArgs),
}

#[derive(clap::Args, Debug, PartialEq, Eq)]
pub struct UpdateArgs {
    /// List available release versions
    #[arg(long, conflicts_with_all = ["check", "version"])]
    pub list: bool,
    /// Check if a newer release is available without installing
    #[arg(long, conflicts_with_all = ["list", "version"])]
    pub check: bool,
    /// Specific release tag to install or roll back to (e.g. v0.4.0)
    pub version: Option<String>,
}
impl Cli {
    pub fn effective(&self, original: &Config, home: &Path) -> Config {
        let mut c = original.clone();
        if let Some(lang) = self.lang {
            c.general.language = lang
        }
        if self.no_mouse {
            c.general.mouse = false
        }
        if self.no_update_check {
            c.general.check_updates = false
        }
        c.expand_home(home);
        c
    }
    pub fn logging(&self, state: &Path) -> Option<WorkerGuard> {
        let fallback = state.join("dcm/dcm.log");
        let path = self.log_file.as_deref().unwrap_or(&fallback);
        let file = open_log(path, self.log_file.is_none()).ok()?;
        let level = self
            .log_level
            .clone()
            .or_else(|| std::env::var("DCM_LOG").ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(tracing::Level::INFO);
        let (writer, guard) = tracing_appender::non_blocking(file);
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(level)
            .with_writer(writer)
            .log_internal_errors(false)
            .try_init()
            .ok()?;
        Some(guard)
    }
}
#[test]
fn ephemeral() {
    use clap::Parser;
    let cli = Cli::try_parse_from(["dcm", "--lang", "ko", "--no-mouse"]).unwrap();
    assert!(cli.command.is_none());
    let c = Config::default();
    let run = cli.effective(&c, Path::new("/tmp"));
    assert!(!run.general.mouse && c.general.mouse);
    assert_eq!(run.general.language, Lang::Ko);
    assert_eq!(c.general.language, Lang::En);
}

#[test]
fn update_subcommand_parsing() {
    use clap::Parser;
    let list = Cli::try_parse_from(["dcm", "update", "--list"]).unwrap();
    assert_eq!(
        list.command,
        Some(Command::Update(UpdateArgs {
            list: true,
            check: false,
            version: None,
        }))
    );
    let check = Cli::try_parse_from(["dcm", "update", "--check"]).unwrap();
    assert_eq!(
        check.command,
        Some(Command::Update(UpdateArgs {
            list: false,
            check: true,
            version: None,
        }))
    );
    let pin = Cli::try_parse_from(["dcm", "update", "v0.3.0"]).unwrap();
    assert_eq!(
        pin.command,
        Some(Command::Update(UpdateArgs {
            list: false,
            check: false,
            version: Some("v0.3.0".into()),
        }))
    );
    assert!(Cli::try_parse_from(["dcm", "update", "--list", "--check"]).is_err());
    assert!(Cli::try_parse_from(["dcm", "update", "--list", "v0.3.0"]).is_err());
}

fn open_log(path: &Path, managed: bool) -> std::io::Result<fs::File> {
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    let file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)?;
    if managed && file.metadata()?.is_file() {
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(file)
}

#[test]
fn private_log() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("dcm");
    let path = dir.join("dcm.log");
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    open_log(&path, true).unwrap();
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&path), 0o600);
    fs::write(&path, "previous").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    open_log(&path, false).unwrap();
    assert_eq!(mode(&path), 0o644);
    open_log(&path, true).unwrap();
    assert_eq!(mode(&path), 0o600);
    assert_eq!(fs::read_to_string(path).unwrap(), "previous");
}
