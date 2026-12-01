//! 在受限进程边界内校验并启动识矩应用 WebView。

use desktop_skill_hub::SkillHubError;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use gateway_shiju_app::ShijuAppLaunchDto;
use reqwest::Url;

const RUNTIME_HOST: &str = "app.shiju.cloud";

#[derive(Debug, Clone, Copy)]
pub enum ShijuAppWindowMode {
    Embedded { x: i32, y: i32, width: u32, height: u32 },
    Independent,
}

/// 抽象受测的进程创建、标准输入写入与失败清理边界。
pub(super) trait LaunchProcess {
    type Child;

    fn spawn(&mut self, program: &Path, args: &[String]) -> Result<Self::Child, SkillHubError>;
    fn write_stdin(&mut self, child: &mut Self::Child, input: &[u8]) -> Result<(), SkillHubError>;
    fn terminate(&mut self, child: &mut Self::Child);
}

struct SystemProcess {
    report_ready: bool,
}

impl LaunchProcess for SystemProcess {
    type Child = Child;

    fn spawn(&mut self, program: &Path, args: &[String]) -> Result<Self::Child, SkillHubError> {
        Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(if self.report_ready { Stdio::piped() } else { Stdio::null() })
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| SkillHubError::from(error.to_string()))
    }

    fn write_stdin(&mut self, child: &mut Self::Child, input: &[u8]) -> Result<(), SkillHubError> {
        let stdin = child
            .stdin
            .as_mut()
            .ok_or_else(|| SkillHubError::localized("无法获取 WebView 标准输入", vec![]))?;
        stdin
            .write_all(input)
            .and_then(|_| stdin.flush())
            .map_err(|_| SkillHubError::localized("无法写入 WebView 标准输入", vec![]))
    }

    fn terminate(&mut self, child: &mut Self::Child) {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn validate_target(
    target: &ShijuAppLaunchDto,
    expected_installation_id: &str,
) -> Result<(), SkillHubError> {
    if target.installation_id != expected_installation_id {
        return Err(SkillHubError::localized("识矩应用运行地址不受信任：安装实例不匹配", vec![]));
    }
    let url = Url::parse(&target.runtime_url)
        .map_err(|_| SkillHubError::localized("识矩应用运行地址不受信任", vec![]))?;
    let expected_path = format!("/app/{expected_installation_id}/");
    let trusted = url.scheme() == "https"
        && url.host_str() == Some(RUNTIME_HOST)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == expected_path
        && url.query().is_none()
        && url.fragment().is_none();
    if !trusted {
        return Err(SkillHubError::localized("识矩应用运行地址不受信任", vec![]));
    }
    Ok(())
}

/// 校验运行地址与 WebView 程序后启动进程，并通过标准输入传递启动载荷。
pub(super) fn launch_with<P: LaunchProcess>(
    process: &mut P,
    candidates: &[PathBuf],
    target: &ShijuAppLaunchDto,
    expected_installation_id: &str,
    locale: config_ui::DesktopLocale,
    mode: ShijuAppWindowMode,
) -> Result<P::Child, SkillHubError> {
    validate_target(target, expected_installation_id)?;
    if target.runtime_set_cookie.is_empty()
        || target.runtime_set_cookie.chars().any(char::is_control)
    {
        return Err(SkillHubError::localized("识矩应用浏览器会话格式无效", vec![]));
    }

    let mut args = vec![
        target.runtime_url.clone(),
        format!("--title={}", target.name),
        "--shiju-app-set-cookie-stdin".to_string(),
        format!(
            "--locale={}",
            match locale {
                config_ui::DesktopLocale::SimplifiedChinese => "zh-CN",
                config_ui::DesktopLocale::TraditionalChinese => "zh-TW",
                config_ui::DesktopLocale::English => "en",
            }
        ),
    ];
    match mode {
        ShijuAppWindowMode::Embedded { x, y, width, height } => args.extend([
            "--mode=embedded".to_string(),
            format!("--x={x}"),
            format!("--y={y}"),
            format!("--width={width}"),
            format!("--height={height}"),
        ]),
        ShijuAppWindowMode::Independent => args.push("--mode=window".to_string()),
    }
    let mut failures = Vec::new();
    for candidate in candidates {
        let mut child = match process.spawn(candidate, &args) {
            Ok(child) => child,
            Err(error) => {
                failures.push(format!("{}: {error}", candidate.display()));
                continue;
            }
        };
        let mut input = target.runtime_set_cookie.as_bytes().to_vec();
        input.push(b'\n');
        if process.write_stdin(&mut child, &input).is_err() {
            process.terminate(&mut child);
            return Err(SkillHubError::localized("无法写入 WebView 标准输入", vec![]));
        }
        return Ok(child);
    }
    if failures.is_empty() {
        Err(SkillHubError::localized("无法启动 vw-webview 辅助程序：未找到可用程序", vec![]))
    } else {
        Err(SkillHubError::localized("无法启动 vw-webview 辅助程序：%s", vec![failures.join("；")]))
    }
}

/// 使用系统进程启动识矩应用 WebView。
pub fn launch_shiju_app(
    candidates: &[PathBuf],
    target: &ShijuAppLaunchDto,
    expected_installation_id: &str,
    locale: config_ui::DesktopLocale,
    mode: ShijuAppWindowMode,
) -> Result<Child, SkillHubError> {
    let mut process = SystemProcess {
        report_ready: matches!(mode, ShijuAppWindowMode::Embedded { .. }),
    };
    launch_with(&mut process, candidates, target, expected_installation_id, locale, mode)
}
