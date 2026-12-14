use super::*;
use crate::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use tempfile::TempDir;

    fn test_config(tmp: &TempDir) -> Config {
        let config = Config {
            workspace_dir: tmp.path().join("workspace"),
            config_path: tmp.path().join("vibewindow.json"),
            ..Config::default()
        };
        std::fs::create_dir_all(&config.workspace_dir).unwrap();
        config
    }

    fn make_job(config: &Config, expr: &str, tz: Option<&str>, cmd: &str) -> CronJob {
        add_shell_job(
            config,
            None,
            Schedule::Cron { expr: expr.into(), tz: tz.map(Into::into) },
            cmd,
        )
        .unwrap()
    }

    fn run_update(
        config: &Config,
        id: &str,
        expression: Option<&str>,
        tz: Option<&str>,
        command: Option<&str>,
        name: Option<&str>,
    ) -> Result<()> {
        handle_command(
            CronCommands::Update {
                id: id.into(),
                expression: expression.map(Into::into),
                tz: tz.map(Into::into),
                command: command.map(Into::into),
                name: name.map(Into::into),
            },
            config,
        )
    }

    #[test]
    fn update_changes_command_via_handler() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let job = make_job(&config, "*/5 * * * *", None, "echo original");

        run_update(&config, &job.id, None, None, Some("echo updated"), None).unwrap();

        let updated = get_job(&config, &job.id).unwrap();
        assert_eq!(updated.command, "echo updated");
        assert_eq!(updated.id, job.id);
    }

    #[test]
    fn update_changes_expression_via_handler() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let job = make_job(&config, "*/5 * * * *", None, "echo test");

        run_update(&config, &job.id, Some("0 9 * * *"), None, None, None).unwrap();

        let updated = get_job(&config, &job.id).unwrap();
        assert_eq!(updated.expression, "0 9 * * *");
    }

    #[test]
    fn update_changes_name_via_handler() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let job = make_job(&config, "*/5 * * * *", None, "echo test");

        run_update(&config, &job.id, None, None, None, Some("new-name")).unwrap();

        let updated = get_job(&config, &job.id).unwrap();
        assert_eq!(updated.name.as_deref(), Some("new-name"));
    }

    #[test]
    fn update_tz_alone_sets_timezone() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let job = make_job(&config, "*/5 * * * *", None, "echo test");

        run_update(&config, &job.id, None, Some("America/Los_Angeles"), None, None).unwrap();

        let updated = get_job(&config, &job.id).unwrap();
        assert_eq!(
            updated.schedule,
            Schedule::Cron { expr: "*/5 * * * *".into(), tz: Some("America/Los_Angeles".into()) }
        );
    }

    #[test]
    fn update_expression_preserves_existing_tz() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let job = make_job(&config, "*/5 * * * *", Some("America/Los_Angeles"), "echo test");

        run_update(&config, &job.id, Some("0 9 * * *"), None, None, None).unwrap();

        let updated = get_job(&config, &job.id).unwrap();
        assert_eq!(
            updated.schedule,
            Schedule::Cron { expr: "0 9 * * *".into(), tz: Some("America/Los_Angeles".into()) }
        );
    }

    #[test]
    fn update_preserves_unchanged_fields() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let job = add_shell_job(
            &config,
            Some("original-name".into()),
            Schedule::Cron { expr: "*/5 * * * *".into(), tz: None },
            "echo original",
        )
        .unwrap();

        run_update(&config, &job.id, None, None, Some("echo changed"), None).unwrap();

        let updated = get_job(&config, &job.id).unwrap();
        assert_eq!(updated.command, "echo changed");
        assert_eq!(updated.name.as_deref(), Some("original-name"));
        assert_eq!(updated.expression, "*/5 * * * *");
    }

    #[test]
    fn update_no_flags_fails() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let job = make_job(&config, "*/5 * * * *", None, "echo test");

        let result = run_update(&config, &job.id, None, None, None, None);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("At least one of"));
    }

    #[test]
    fn update_nonexistent_job_fails() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        let result = run_update(&config, "nonexistent-id", None, None, Some("echo test"), None);
        assert!(result.is_err());
    }

    #[test]
    fn update_security_allows_safe_command() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        let security = SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir);
        assert!(security.is_command_allowed("echo safe"));
    }

    #[test]
    fn parse_delay_accepts_supported_units_and_default_minutes() {
        assert_eq!(parse_delay("15").unwrap(), chrono::Duration::minutes(15));
        assert_eq!(parse_delay(" 2s ").unwrap(), chrono::Duration::seconds(2));
        assert_eq!(parse_delay("3m").unwrap(), chrono::Duration::minutes(3));
        assert_eq!(parse_delay("4h").unwrap(), chrono::Duration::hours(4));
        assert_eq!(parse_delay("5d").unwrap(), chrono::Duration::days(5));
    }

    #[test]
    fn parse_delay_rejects_empty_values_and_unknown_units() {
        let empty = parse_delay("").unwrap_err().to_string();
        assert!(empty.contains("delay must not be empty"));

        let unit = parse_delay("10w").unwrap_err().to_string();
        assert!(unit.contains("unsupported delay unit"));
    }

    #[test]
    fn parse_delay_rejects_missing_and_out_of_range_amounts() {
        let missing = parse_delay("hours").unwrap_err().to_string();
        assert!(missing.contains("cannot parse integer"));

        let out_of_range = parse_delay("9223372036854775808s").unwrap_err().to_string();
        assert!(out_of_range.contains("number too large"));
    }

    #[test]
    fn add_once_at_and_pause_resume_roundtrip() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let at = chrono::Utc::now() + chrono::Duration::minutes(30);

        let job = add_once_at(&config, at, "echo once").unwrap();
        assert!(job.delete_after_run);
        assert_eq!(job.command, "echo once");
        assert_eq!(job.schedule, Schedule::At { at });

        let paused = pause_job(&config, &job.id).unwrap();
        assert!(!paused.enabled);

        let resumed = resume_job(&config, &job.id).unwrap();
        assert!(resumed.enabled);
    }

    #[test]
    fn handle_command_add_variants_list_and_remove_roundtrip() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let at = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();

        handle_command(
            CronCommands::Add {
                expression: "*/10 * * * *".into(),
                tz: Some("UTC".into()),
                command: "echo cron".into(),
            },
            &config,
        )
        .unwrap();
        handle_command(CronCommands::AddAt { at, command: "echo at".into() }, &config).unwrap();
        handle_command(
            CronCommands::AddEvery { every_ms: 60_000, command: "echo every".into() },
            &config,
        )
        .unwrap();
        handle_command(
            CronCommands::Once { delay: "1h".into(), command: "echo once".into() },
            &config,
        )
        .unwrap();
        handle_command(CronCommands::List, &config).unwrap();

        let jobs = list_jobs(&config).unwrap();
        assert_eq!(jobs.len(), 4);
        assert!(jobs.iter().any(|job| job.command == "echo cron"));
        assert!(jobs.iter().any(|job| job.command == "echo at"));
        assert!(jobs.iter().any(|job| job.command == "echo every"));
        assert!(jobs.iter().any(|job| job.command == "echo once"));

        handle_command(CronCommands::Remove { id: jobs[0].id.clone() }, &config).unwrap();
        assert_eq!(list_jobs(&config).unwrap().len(), 3);
    }

    #[test]
    fn handle_command_list_empty_is_ok() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        handle_command(CronCommands::List, &config).unwrap();
    }

    #[test]
    fn add_at_normalizes_offset_timestamp_to_utc() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let at = "2099-01-15T14:00:00+08:00";
        let expected =
            chrono::DateTime::parse_from_rfc3339(at).unwrap().with_timezone(&chrono::Utc);

        handle_command(
            CronCommands::AddAt { at: at.into(), command: "echo offset".into() },
            &config,
        )
        .unwrap();

        let jobs = list_jobs(&config).unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].schedule, Schedule::At { at: expected });
        assert_eq!(jobs[0].command, "echo offset");
    }

    #[test]
    fn update_timezone_replaces_existing_timezone() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let job = make_job(&config, "*/5 * * * *", Some("UTC"), "echo test");

        run_update(&config, &job.id, None, Some("Asia/Shanghai"), None, None).unwrap();

        let updated = get_job(&config, &job.id).unwrap();
        assert_eq!(
            updated.schedule,
            Schedule::Cron { expr: "*/5 * * * *".into(), tz: Some("Asia/Shanghai".into()) }
        );
    }

    #[test]
    fn update_expression_for_missing_job_returns_lookup_error() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        let error = run_update(&config, "missing-job", Some("0 9 * * *"), None, None, None)
            .unwrap_err()
            .to_string();

        assert!(error.contains("Cron job 'missing-job' not found"));
    }

    #[test]
    fn blocked_command_does_not_apply_requested_schedule_change() {
        let tmp = TempDir::new().unwrap();
        let mut config = test_config(&tmp);
        config.security.bash.enabled = true;
        config.autonomy.allowed_commands = vec!["echo".into()];
        let job = make_job(&config, "*/5 * * * *", Some("UTC"), "echo original");

        let error = run_update(
            &config,
            &job.id,
            Some("0 9 * * *"),
            Some("Asia/Shanghai"),
            Some("date"),
            None,
        )
        .unwrap_err()
        .to_string();

        assert!(error.contains("Command blocked by security policy"));
        let unchanged = get_job(&config, &job.id).unwrap();
        assert_eq!(
            unchanged.schedule,
            Schedule::Cron { expr: "*/5 * * * *".into(), tz: Some("UTC".into()) }
        );
        assert_eq!(unchanged.command, "echo original");
    }

    #[test]
    fn missing_job_mutations_propagate_not_found_errors() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        for command in [
            CronCommands::Pause { id: "missing-pause".into() },
            CronCommands::Resume { id: "missing-resume".into() },
            CronCommands::Remove { id: "missing-remove".into() },
        ] {
            let error = handle_command(command, &config).unwrap_err().to_string();
            assert!(error.contains("not found"));
        }
    }

    #[test]
    fn update_expression_or_tz_rejects_non_cron_schedule() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);
        let at = chrono::Utc::now() + chrono::Duration::minutes(30);
        let job = add_once_at(&config, at, "echo once").unwrap();

        let expression_err = run_update(&config, &job.id, Some("0 9 * * *"), None, None, None)
            .unwrap_err()
            .to_string();
        assert!(expression_err.contains("Cannot update expression/tz on a non-cron schedule"));

        let tz_err =
            run_update(&config, &job.id, None, Some("UTC"), None, None).unwrap_err().to_string();
        assert!(tz_err.contains("Cannot update expression/tz on a non-cron schedule"));
    }
}
