use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use crate::{JobType, Schedule, SessionTarget};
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

    #[test]
    fn create_consolidation_job_produces_valid_job() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        let job = create_consolidation_job(&config).unwrap();

        assert_eq!(job.name.as_deref(), Some(CONSOLIDATION_JOB_NAME));
        assert_eq!(job.job_type, JobType::Agent);
        assert_eq!(job.session_target, SessionTarget::Isolated);
        assert!(!job.delete_after_run);
        assert!(job.enabled);
    }

    #[test]
    fn create_consolidation_job_uses_correct_schedule() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        let job = create_consolidation_job(&config).unwrap();

        match &job.schedule {
            Schedule::Cron { expr, tz } => {
                assert_eq!(expr, DEFAULT_SCHEDULE_EXPR);
                assert!(tz.is_none());
            }
            other => panic!("Expected Cron schedule, got {other:?}"),
        }
    }

    #[test]
    fn create_consolidation_job_prompt_contains_key_instructions() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        let job = create_consolidation_job(&config).unwrap();
        let prompt = job.prompt.expect("consolidation job must have a prompt");

        assert!(prompt.contains("memory_recall"), "prompt should instruct use of memory_recall");
        assert!(prompt.contains("memory_store"), "prompt should instruct use of memory_store");
        assert!(prompt.contains("cron_runs"), "prompt should instruct use of cron_runs");
        assert!(prompt.contains("consolidation_YYYY-MM-DD"), "prompt should specify key format");
        assert!(prompt.contains("core"), "prompt should specify core category");
        assert!(prompt.contains("MEMORY.md"), "prompt should mention MEMORY.md");
    }

    #[test]
    fn create_consolidation_job_with_custom_schedule_applies_tz() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        let job = create_consolidation_job_with_schedule(
            &config,
            "0 4 * * *",
            Some("America/New_York".into()),
        )
        .unwrap();

        match &job.schedule {
            Schedule::Cron { expr, tz } => {
                assert_eq!(expr, "0 4 * * *");
                assert_eq!(tz.as_deref(), Some("America/New_York"));
            }
            other => panic!("Expected Cron schedule, got {other:?}"),
        }
    }
}
