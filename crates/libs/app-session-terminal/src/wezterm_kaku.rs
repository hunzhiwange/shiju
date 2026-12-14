use app_launch::{request::LaunchMaterial, terminal_session::TerminalSession};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    WezTerm,
    Kaku,
}

pub fn launch_command(
    mut command: Command,
    terminal: Terminal,
) -> Result<(), String> {
    let home = command
        .get_envs()
        .find(|(key, _)| *key == "HOME")
        .and_then(|(_, value)| value)
        .map(PathBuf::from)
        .ok_or("resume execution home is missing")?;
    let app = application(terminal, &home)?;
    let session = TerminalSession::connect_with(Path::new("/tmp"), |_, material| {
        launch_attachment(terminal, &app, &home, material)
    })?;
    let status = session.run(&mut command, || {}).map_err(|_| "native resume process failed")?;
    if !status.success() {
        return Err(format!("native resume process exited unsuccessfully ({status})"));
    }
    Ok(())
}

fn application(terminal: Terminal, home: &Path) -> Result<PathBuf, String> {
    let name = match terminal {
        Terminal::WezTerm => "WezTerm.app",
        Terminal::Kaku => "Kaku.app",
    };
    [Path::new("/Applications").join(name), home.join("Applications").join(name)]
        .into_iter()
        .find(|path| path.is_dir())
        .ok_or_else(|| match terminal {
            Terminal::WezTerm => "WezTerm is not installed".into(),
            Terminal::Kaku => "Kaku is not installed".into(),
        })
}

fn launch_attachment(
    terminal: Terminal,
    app: &Path,
    home: &Path,
    material: &LaunchMaterial,
) -> Result<(), String> {
    let mut open = Command::new("/usr/bin/open");
    open.env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .current_dir(&material.cwd)
        .arg("-na")
        .arg(app)
        .arg("--args");
    open.arg("start").arg("--cwd").arg(&material.cwd);
    let status = open
        .arg("--")
        .arg(&material.program)
        .args(&material.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| match terminal {
            Terminal::WezTerm => "cannot launch WezTerm",
            Terminal::Kaku => "cannot launch Kaku",
        })?;
    if !status.success() {
        return Err(match terminal {
            Terminal::WezTerm => format!("WezTerm launch failed ({status})"),
            Terminal::Kaku => format!("Kaku launch failed ({status})"),
        });
    }
    Ok(())
}
