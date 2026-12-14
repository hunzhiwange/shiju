use app_launch::{request::LaunchMaterial, terminal_session::TerminalSession};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

pub struct AuthorizedCustomTerminal {
    program: PathBuf,
    arguments: Vec<String>,
}

impl AuthorizedCustomTerminal {
    pub fn from_authorized_host_settings(
        program: PathBuf,
        arguments: Vec<String>,
    ) -> Result<Self, String> {
        if program.as_os_str().is_empty() || arguments.is_empty() {
            return Err("custom terminal command template is empty".into());
        }
        if !program.is_absolute()
            || program.to_str().is_none_or(|value| value.chars().any(char::is_control))
        {
            return Err("custom terminal program must be an absolute host path".into());
        }
        let mut commands = 0;
        for argument in &arguments {
            if argument.chars().any(char::is_control) {
                return Err("invalid custom terminal argument".into());
            }
            match argument.as_str() {
                "{command}" => commands += 1,
                "{cwd}" => {}
                value if value.contains(['{', '}']) => {
                    return Err("unsupported custom terminal placeholder".into());
                }
                _ => {}
            }
        }
        if commands != 1 {
            return Err("custom terminal template requires exactly one {command} argument".into());
        }
        Ok(Self { program, arguments })
    }

    fn launch_attachment(
        &self,
        home: &std::path::Path,
        material: &LaunchMaterial,
    ) -> Result<(), String> {
        if material.program != std::path::Path::new("/bin/sh")
            || material.args.len() != 1
            || !material.cwd.is_absolute()
            || std::path::Path::new(&material.args[0]).parent() != Some(material.cwd.as_path())
        {
            return Err("invalid custom terminal attachment material".into());
        }
        let mut command = Command::new(&self.program);
        command.env_clear().env("HOME", home).env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        command.current_dir(&material.cwd);
        for argument in &self.arguments {
            match argument.as_str() {
                "{command}" => {
                    command.arg(&material.program).args(&material.args);
                }
                "{cwd}" => {
                    command.arg(&material.cwd);
                }
                value => {
                    command.arg(value);
                }
            }
        }
        let status = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "cannot launch custom terminal")?;
        if !status.success() {
            return Err(format!("custom terminal launch failed ({status})"));
        }
        Ok(())
    }
}

pub fn launch_command(
    mut command: Command,
    terminal: &AuthorizedCustomTerminal,
) -> Result<(), String> {
    let home = command
        .get_envs()
        .find(|(key, _)| *key == "HOME")
        .and_then(|(_, value)| value)
        .map(PathBuf::from)
        .ok_or("resume execution home is missing")?;
    let session = TerminalSession::connect_with(std::path::Path::new("/tmp"), |_, material| {
        terminal.launch_attachment(&home, material)
    })?;
    let status = session.run(&mut command, || {}).map_err(|_| "native resume process failed")?;
    if !status.success() {
        return Err(format!("native resume process exited unsuccessfully ({status})"));
    }
    Ok(())
}
