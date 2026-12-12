use clap::Subcommand;
use serde::{Deserialize, Serialize};

#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ServiceCommands {
    Install,

    Start,

    Stop,

    Restart,

    Status,

    Uninstall,
}

#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ChannelCommands {
    List,

    Start,

    Doctor,

    Add {
        channel_type: String,

        config: String,
    },

    Remove {
        name: String,
    },
}

#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SkillCommands {
    List,

    Audit {
        source: String,
    },

    Install {
        source: String,
    },

    Remove {
        name: String,
    },
}

#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PluginCommands {
    Marketplace {
        #[command(subcommand)]
        command: PluginMarketplaceCommands,
    },
    Read { name: String },
    Update {
        name: String,
        #[arg(long)]
        source: Option<String>,
    },

    List,

    Audit {
        source: String,
    },

    Install {
        source: String,
    },

    Enable {
        name: String,
    },

    Disable {
        name: String,
    },

    Remove {
        name: String,
    },
}

#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PluginMarketplaceCommands {
    Add { source: String },
    List,
}

#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum MigrateCommands {
    Openclaw {
        #[arg(long)]
        source: Option<std::path::PathBuf>,

        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum CronCommands {
    List,

    #[command(long_about = "\
添加新的周期性定时任务。

使用标准 5 字段 Cron 语法：'分 时 日 月 星期'。
默认使用 UTC 时区；使用 --tz 参数和 IANA \
时区名称来覆盖。

示例：
  shiju cron add '0 9 * * 1-5' 'Good morning' --tz America/New_York
  shiju cron add '*/30 * * * *' 'Check system health'")]
    Add {
        expression: String,

        #[arg(long)]
        tz: Option<String>,

        command: String,
    },

    #[command(long_about = "\
添加一个在指定 UTC 时间戳触发的一次性任务。

时间戳必须使用 RFC 3339 格式（例如 2025-01-15T14:00:00Z）。

示例：
  shiju cron add-at 2025-01-15T14:00:00Z 'Send reminder'
  shiju cron add-at 2025-12-31T23:59:00Z 'Happy New Year!'")]
    AddAt {
        at: String,

        command: String,
    },

    #[command(long_about = "\
添加一个按固定间隔重复执行的任务。

间隔以毫秒为单位。例如，60000 = 1 分钟。

示例：
  shiju cron add-every 60000 'Ping heartbeat'     # 每分钟
  shiju cron add-every 3600000 'Hourly report'    # 每小时")]
    AddEvery {
        every_ms: u64,

        command: String,
    },

    #[command(long_about = "\
添加一个从现在开始延迟指定时长后执行的一次性任务。

接受人类可读的时长格式：s（秒）、m（分钟）、\
h（小时）、d（天）。

示例：
  shiju cron once 30m 'Run backup in 30 minutes'
  shiju cron once 2h 'Follow up on deployment'
  shiju cron once 1d 'Daily check'")]
    Once {
        delay: String,

        command: String,
    },

    Remove {
        id: String,
    },

    #[command(long_about = "\
更新现有定时任务的一个或多个字段。

只更新指定的字段；其他字段保持不变。

示例：
  shiju cron update <task-id> --expression '0 8 * * *'
  shiju cron update <task-id> --tz Europe/London --name 'Morning check'
  shiju cron update <task-id> --command 'Updated message'")]
    Update {
        id: String,

        #[arg(long)]
        expression: Option<String>,

        #[arg(long)]
        tz: Option<String>,

        #[arg(long)]
        command: Option<String>,

        #[arg(long)]
        name: Option<String>,
    },

    Pause {
        id: String,
    },

    Resume {
        id: String,
    },
}

#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum MemoryCommands {
    List {
        #[arg(long)]
        category: Option<String>,

        #[arg(long)]
        session: Option<String>,

        #[arg(long, default_value = "50")]
        limit: usize,

        #[arg(long, default_value = "0")]
        offset: usize,
    },

    Get {
        key: String,
    },

    Stats,

    Clear {
        #[arg(long)]
        key: Option<String>,

        #[arg(long)]
        category: Option<String>,

        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum IntegrationCommands {
    List {
        #[arg(long, short)]
        category: Option<String>,

        #[arg(long, short)]
        status: Option<String>,
    },

    Search {
        query: String,
    },

    Info {
        name: String,
    },
}
