mod common;
mod linux;
mod macos;
mod openrc;
mod windows;

use agent_config::runtime::Config;
use std::time::Duration;

use anyhow::{Result, bail};
use std::str::FromStr;

#[cfg(test)]
use self::common::{run_capture, run_checked, xml_escape};
#[cfg(test)]
use self::linux::{linux_service_file, systemd_config_dir_args, systemd_quote_arg};
#[cfg(test)]
use self::openrc::generate_openrc_script;
#[cfg(all(test, unix))]
use self::openrc::{
    build_openrc_writability_probe_command, current_uid, is_root, shell_single_quote,
};
#[cfg(test)]
use self::windows::windows_task_name;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InitSystem {
    #[default]
    Auto,
    Systemd,
    Openrc,
}

impl FromStr for InitSystem {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.to_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "systemd" => Ok(Self::Systemd),
            "openrc" => Ok(Self::Openrc),
            other => bail!("Unknown init system: '{}'. Supported: auto, systemd, openrc", other),
        }
    }
}

impl InitSystem {
    #[cfg(target_os = "linux")]
    pub fn resolve(self) -> Result<Self> {
        match self {
            Self::Auto => linux::detect_init_system(),
            concrete => Ok(concrete),
        }
    }

    #[cfg(not(target_os = "linux"))]
    pub fn resolve(self) -> Result<Self> {
        match self {
            Self::Auto => Ok(Self::Systemd),
            concrete => Ok(concrete),
        }
    }
}

pub fn handle_command(
    command: &ServiceCommands,
    config: &Config,
    init_system: InitSystem,
) -> Result<()> {
    wait_for_internal_command_delay();

    match command {
        ServiceCommands::Install => install(config, init_system),
        ServiceCommands::Start => start(config, init_system),
        ServiceCommands::Stop => stop(config, init_system),
        ServiceCommands::Restart => restart(config, init_system),
        ServiceCommands::Status => status(config, init_system),
        ServiceCommands::Uninstall => uninstall(config, init_system),
    }
}

fn wait_for_internal_command_delay() {
    const INTERNAL_DELAY_ENV: &str = "VIBEWINDOW_INTERNAL_SERVICE_COMMAND_DELAY_MS";

    let raw = std::env::var(INTERNAL_DELAY_ENV).ok();
    let Some(delay) = internal_command_delay(raw.as_deref()) else {
        return;
    };

    std::thread::sleep(delay);
}

fn internal_command_delay(raw: Option<&str>) -> Option<Duration> {
    let delay_ms = raw?.trim().parse::<u64>().ok()?;
    if delay_ms == 0 || delay_ms > 10_000 {
        return None;
    }

    Some(Duration::from_millis(delay_ms))
}

fn install(config: &Config, init_system: InitSystem) -> Result<()> {
    uninstall(config, init_system)?;

    if cfg!(target_os = "macos") {
        macos::install_macos(config)
    } else if cfg!(target_os = "linux") {
        linux::install_linux(config, init_system.resolve()?)
    } else if cfg!(target_os = "windows") {
        windows::install_windows(config)
    } else {
        bail!("Service management is supported on macOS and Linux only");
    }
}

fn start(config: &Config, init_system: InitSystem) -> Result<()> {
    if cfg!(target_os = "macos") {
        let _ = config;
        macos::start_macos()
    } else if cfg!(target_os = "linux") {
        linux::start_linux(init_system.resolve()?)
    } else if cfg!(target_os = "windows") {
        let _ = config;
        windows::start_windows()
    } else {
        let _ = config;
        bail!("Service management is supported on macOS and Linux only")
    }
}

fn stop(config: &Config, init_system: InitSystem) -> Result<()> {
    if cfg!(target_os = "macos") {
        let _ = config;
        macos::stop_macos()
    } else if cfg!(target_os = "linux") {
        linux::stop_linux(init_system.resolve()?)
    } else if cfg!(target_os = "windows") {
        let _ = config;
        windows::stop_windows()
    } else {
        let _ = config;
        bail!("Service management is supported on macOS and Linux only")
    }
}

fn restart(config: &Config, init_system: InitSystem) -> Result<()> {
    if cfg!(target_os = "macos") {
        let _ = config;
        let _ = init_system;
        macos::restart_macos()
    } else if cfg!(target_os = "linux") {
        let _ = config;
        linux::restart_linux(init_system.resolve()?)
    } else if cfg!(target_os = "windows") {
        let _ = config;
        let _ = init_system;
        windows::restart_windows()
    } else {
        let _ = config;
        let _ = init_system;
        bail!("Service management is supported on macOS and Linux only")
    }
}

fn status(config: &Config, init_system: InitSystem) -> Result<()> {
    if cfg!(target_os = "macos") {
        let _ = config;
        macos::status_macos()
    } else if cfg!(target_os = "linux") {
        linux::status_linux(config, init_system.resolve()?)
    } else if cfg!(target_os = "windows") {
        let _ = config;
        windows::status_windows()
    } else {
        bail!("Service management is supported on macOS and Linux only")
    }
}

fn uninstall(config: &Config, init_system: InitSystem) -> Result<()> {
    stop(config, init_system)?;

    if cfg!(target_os = "macos") {
        macos::uninstall_macos()
    } else if cfg!(target_os = "linux") {
        linux::uninstall_linux(config, init_system.resolve()?)
    } else if cfg!(target_os = "windows") {
        windows::uninstall_windows(config)
    } else {
        bail!("Service management is supported on macOS and Linux only")
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;

pub use agent_cli_types::ServiceCommands;
#[cfg(test)]
#[path = "common_tests.rs"]
mod common_tests;
#[cfg(test)]
#[path = "linux_tests.rs"]
mod linux_tests;
#[cfg(test)]
#[path = "macos_tests.rs"]
mod macos_tests;
#[cfg(test)]
#[path = "openrc_tests.rs"]
mod openrc_tests;
#[cfg(test)]
#[path = "windows_tests.rs"]
mod windows_tests;
