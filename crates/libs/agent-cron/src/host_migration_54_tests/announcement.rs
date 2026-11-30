use super::*;
async fn deliver_announcement(config: &Config, channel: &str, target: &str, output: &str) -> anyhow::Result<()> {
    crate::announcement::deliver_announcement(&TestHost, config, channel, target, output).await
}

/// 测试投递失败在非尽力模式下标记任务错误
///
/// 验证 DeliveryConfig.best_effort=false 的行为：
/// - 任务本身成功但投递失败时，整体标记为失败
/// - 任务保持启用状态以便重试
/// - 运行记录中状态为 "error"
#[tokio::test]
async fn wb_schedule_feedback_persist_job_result_delivery_failure_non_best_effort_marks_error() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp).await;
    // 创建带有投递配置的任务，best_effort 为 false
    let job = cron::add_agent_job(
        &config,
        Some("announce-job".into()),
        Schedule::Cron { expr: "*/5 * * * *".into(), tz: None },
        "deliver this",
        SessionTarget::Isolated,
        None,
        Some(DeliveryConfig {
            mode: "announce".into(),
            channel: Some("qq".into()),
            to: Some("123456".into()),
            best_effort: false,
        }),
        false,
    )
    .unwrap();
    let started = Utc::now();
    let finished = started + ChronoDuration::milliseconds(10);

    // 由于没有配置 Telegram，投递会失败，且 best_effort=false
    let success = persist_job_result(&config, &job, true, "ok", started, finished).await;
    assert!(!success);

    let updated = cron::get_job(&config, &job.id).unwrap();
    assert!(updated.enabled);
    assert_eq!(updated.last_status.as_deref(), Some("error"));

    let runs = cron::list_runs(&config, &job.id, 10).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "error");
    assert!(runs[0].output.as_deref().unwrap().contains("telegram channel not configured"));
}

/// 测试投递失败在尽力模式下保持成功
///
/// 验证 DeliveryConfig.best_effort=true 的行为：
/// - 任务本身成功时，投递失败不影响整体结果
/// - 任务状态保持为成功
/// - 适用于非关键通知场景
#[tokio::test]
async fn wb_schedule_feedback_persist_job_result_delivery_failure_best_effort_keeps_success() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp).await;
    // 创建带有投递配置的任务，best_effort 为 true
    let job = cron::add_agent_job(
        &config,
        Some("announce-job-best-effort".into()),
        Schedule::Cron { expr: "*/5 * * * *".into(), tz: None },
        "deliver this",
        SessionTarget::Isolated,
        None,
        Some(DeliveryConfig {
            mode: "announce".into(),
            channel: Some("qq".into()),
            to: Some("123456".into()),
            best_effort: true,
        }),
        false,
    )
    .unwrap();
    let started = Utc::now();
    let finished = started + ChronoDuration::milliseconds(10);

    let success = persist_job_result(&config, &job, true, "ok", started, finished).await;
    assert!(success);

    let updated = cron::get_job(&config, &job.id).unwrap();
    assert!(updated.enabled);
    assert_eq!(updated.last_status.as_deref(), Some("ok"));

    let runs = cron::list_runs(&config, &job.id, 10).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "ok");
    assert!(runs[0].output.as_deref().unwrap().contains("telegram channel not configured"));
}

/// 测试 deliver_if_configured 处理无配置和无效通道
///
/// 验证投递函数的健壮性：
/// - 无投递配置时返回 Ok
/// - 无效通道时返回错误
/// - 错误消息清晰指明原因
#[tokio::test]
async fn deliver_if_configured_handles_none_and_invalid_channel() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp).await;
    let mut job = test_job("echo ok");

    // 无投递配置时应该成功
    assert!(deliver_if_configured(&config, &job, "x").await.is_ok());

    // 配置无效通道时应该失败
    job.delivery = DeliveryConfig {
        mode: "announce".into(),
        channel: Some("invalid".into()),
        to: Some("target".into()),
        best_effort: true,
    };
    let err = deliver_if_configured(&config, &job, "x").await.unwrap_err();
    assert!(err.to_string().contains("unsupported delivery channel"));
}

#[tokio::test]
async fn wb_schedule_feedback_rejects_each_unconfigured_known_channel() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp).await;
    let cases = [
        ("TELEGRAM", "telegram channel not configured"),
        ("discord", "discord channel not configured"),
        ("qq", "slack channel not configured"),
        ("mattermost", "mattermost channel not configured"),
        ("qq", "qq channel not configured"),
        ("email", "email channel not configured"),
    ];

    for (channel, expected) in cases {
        let err = deliver_announcement(&config, channel, "target", "output").await.unwrap_err();
        assert!(err.to_string().contains(expected), "unexpected error for {channel}: {err}");
    }
}

#[tokio::test]
async fn deliver_if_configured_treats_announce_mode_case_insensitively() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp).await;
    let mut job = test_job("echo ok");
    job.delivery = DeliveryConfig {
        mode: "AnNoUnCe".into(),
        channel: Some("invalid".into()),
        to: Some("target".into()),
        best_effort: true,
    };

    let err = deliver_if_configured(&config, &job, "output").await.unwrap_err();
    assert!(err.to_string().contains("unsupported delivery channel"));
}

#[tokio::test]
async fn wb_schedule_feedback_unavailable_credentials_rejected() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp).await;
    config.channels_config.unavailable_channels.insert("qq:default".into());
    let err = deliver_announcement(&config, "qq", "target", "report").await.unwrap_err();
    assert!(err.to_string().contains("credentials unavailable"));
}

// A local HTTP connection blocks the real shell command until the test releases it.
