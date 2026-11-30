// 本文件验证渠道管理命令分派、配置展示与 Telegram 身份绑定。

use super::*;

#[tokio::test]
// 运行时专属命令不能落入静态管理路径，避免两套状态来源。
async fn handle_command_rejects_runtime_owned_commands() {
    let config = Config::default();

    let start = handle_command(ChannelCommands::Start, &config).await.expect_err("start");
    assert!(start.to_string().contains("main.rs"));

    let doctor = handle_command(ChannelCommands::Doctor, &config).await.expect_err("doctor");
    assert!(doctor.to_string().contains("main.rs"));
}

#[tokio::test]
async fn handle_command_list_accepts_default_config() {
    handle_command(ChannelCommands::List, &Config::default())
        .await
        .expect("list should only print configured channels");
}

#[tokio::test]
async fn handle_command_list_marks_configured_channel() {
    let mut config = Config::default();
    config.channels_config.webhook = Some(agent_config::runtime_schema::WebhookConfig { port: 8787, secret: None });

    handle_command(ChannelCommands::List, &config)
        .await
        .expect("list should report both configured and unconfigured channels");
}

#[tokio::test]
async fn handle_command_add_and_remove_report_manual_configuration() {
    let config = Config::default();

    let add = handle_command(
        ChannelCommands::Add { channel_type: "unknown".to_string(), config: "{}".to_string() },
        &config,
    )
    .await
    .expect_err("add");
    assert!(add.to_string().contains("unknown"));

    let remove = handle_command(ChannelCommands::Remove { name: "webhook".to_string() }, &config)
        .await
        .expect_err("remove");
    assert!(remove.to_string().contains("telegram"));
}

struct HomeEnvGuard(Option<std::ffi::OsString>);

impl HomeEnvGuard {
    fn set(home: &Path) -> Self {
        let original = std::env::var_os("HOME");
        unsafe { std::env::set_var("HOME", home) };
        Self(original)
    }
}

impl Drop for HomeEnvGuard {
    fn drop(&mut self) {
        unsafe {
            if let Some(original) = &self.0 {
                std::env::set_var("HOME", original);
            } else {
                std::env::remove_var("HOME");
            }
        }
    }
}
