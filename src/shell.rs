use crate::{
    config::{Config, valid_candidate},
    i18n::{Key, tr, trf},
};
use std::{
    io::{self, Write},
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::process::Command;

// All configurable values are positional arguments. The program is constant.
const SELECT: &str = r#"msg=$1; shift
for candidate do
  if command -v "$candidate" >/dev/null 2>&1; then exec "$candidate"; fi
done
printf '%s\n' "$msg" >&2
exit 127"#;
fn command(
    id: &str,
    config: &Config,
    socket: Option<&Path>,
    term: bool,
    args: &[String],
) -> Command {
    let mut cmd = Command::new("docker");
    cmd.args(["exec", "-it"]);
    if config.shell.pass_term && term {
        cmd.args(["-e", "TERM"]);
    }
    cmd.arg(id);
    if !args.is_empty() {
        cmd.args(args);
    } else {
        cmd.args([
            "sh",
            "-c",
            SELECT,
            "dcm",
            tr(config.general.language, Key::ShellMissing),
        ]);
        for candidate in &config.shell.candidates {
            if valid_candidate(candidate) {
                cmd.arg(candidate);
            }
        }
    }
    if let Some(p) = socket {
        cmd.env("DOCKER_HOST", format!("unix://{}", p.display()));
    }
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .kill_on_drop(true);
    cmd
}
pub async fn run(
    id: &str,
    name: &str,
    config: &Config,
    socket: Option<&Path>,
    args: &[String],
) -> io::Result<i32> {
    let lang = config.general.language;
    writeln!(
        io::stdout(),
        "{}",
        trf(lang, Key::ShellBanner, &[("name", name)])
    )?;
    let start = Instant::now();
    let status = command(id, config, socket, std::env::var_os("TERM").is_some(), args)
        .status()
        .await?;
    if !status.success() && start.elapsed() < Duration::from_secs(2) {
        writeln!(io::stdout(), "{}", tr(lang, Key::ShellPressEnter))?;
        // Cooked mode delivers a complete line. Poll in short intervals so hangup
        // and termination signals are still handled by the outer select.
        loop {
            if ratatui::crossterm::event::poll(Duration::ZERO)? {
                use ratatui::crossterm::event::{self, Event, KeyCode};
                if matches!(event::read()?,Event::Key(k) if k.code==KeyCode::Enter) {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(40)).await
        }
    }
    Ok(status.code().unwrap_or(-1))
}
#[test]
fn candidates() {
    let mut c = Config::default();
    c.shell.candidates.push("bad;echo".into());
    let cmd = command("abc", &c, None, true, &[]);
    let args = cmd
        .as_std()
        .get_args()
        .map(|a| a.to_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(&args[..5], ["exec", "-it", "-e", "TERM", "abc"]);
    assert!(args.ends_with(&["bash", "sh"]));
    assert!(!args.contains(&"bad;echo"));
}
