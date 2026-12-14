use super::*;
async fn deliver_announcement(config: &Config, channel: &str, target: &str, output: &str) -> anyhow::Result<()> {
    crate::announcement::deliver_announcement(&TestHost, config, channel, target, output).await
}

#[tokio::test]
async fn wb_schedule_feedback_persist_job_result_delivery_failure_non_best_effort_marks_error() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp).await;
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

    let success = persist_job_result(&config, &job, true, "ok", started, finished).await;
    assert!(!success);

    let updated = cron::get_job(&config, &job.id).unwrap();
    assert!(updated.enabled);
    assert_eq!(updated.last_status.as_deref(), Some("error"));

    let runs = cron::list_runs(&config, &job.id, 10).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "error");
    assert!(runs[0].output.as_deref().unwrap().contains("qq channel not configured"));
}

#[tokio::test]
async fn wb_schedule_feedback_persist_job_result_delivery_failure_best_effort_keeps_success() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp).await;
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
    assert!(runs[0].output.as_deref().unwrap().contains("qq channel not configured"));
}

#[tokio::test]
async fn deliver_if_configured_handles_none_and_invalid_channel() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp).await;
    let mut job = test_job("echo ok");

    assert!(deliver_if_configured(&config, &job, "x").await.is_ok());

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
        ("QQ", "qq channel not configured"),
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
