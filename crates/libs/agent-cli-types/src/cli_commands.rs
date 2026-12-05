use clap::Subcommand;
use serde::{Deserialize, Serialize};

/// 服务管理子命令
#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ServiceCommands {
    /// 安装守护进程服务单元
    ///
    /// 安装后自动启动，崩溃时自动重启。
    Install,

    /// 启动守护进程服务
    ///
    /// 服务未安装时返回错误。
    Start,

    /// 停止守护进程服务
    Stop,

    /// 重启守护进程服务以应用最新配置
    ///
    /// 执行优雅重启并加载最新配置文件。
    Restart,

    /// 检查守护进程服务状态
    Status,

    /// 卸载守护进程服务单元
    ///
    /// 卸载前应先停止服务。
    Uninstall,
}

/// 管理已开放的消息通道。
#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ChannelCommands {
    /// 列出所有已配置的通道
    List,

    /// 启动所有已配置的通道
    Start,

    /// 对已配置的通道运行健康检查
    ///
    /// 检查连接状态、认证有效性和可达性。
    Doctor,

    /// 添加通道配置。
    Add {
        /// 通道类型
        channel_type: String,

        /// 配置对象（JSON 格式）
        ///
        /// 包含该通道类型所需的配置字段，必须是有效的 JSON 字符串。
        config: String,
    },

    /// 移除通道配置
    ///
    /// 根据通道名称从配置中移除对应的通道。
    /// 移除后需要重启服务以生效。
    Remove {
        /// 要移除的通道名称
        name: String,
    },
}

/// 技能管理子命令
///
/// 仅从可信来源安装技能，安装前建议使用 `audit` 检查安全性，并定期审计已安装技能。
#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SkillCommands {
    /// 列出所有已安装的技能
    List,

    /// 审计技能源目录或已安装的技能
    ///
    /// 检查技能的安全性、合规性和最佳实践。
    Audit {
        /// 技能路径或已安装的技能名称
        source: String,
    },

    /// 从 URL 或本地路径安装新技能
    ///
    /// 支持 HTTP/HTTPS URL、本地路径和 Git 仓库 URL；安装后立即可用。
    Install {
        /// 来源 URL 或本地路径
        source: String,
    },

    /// 移除已安装的技能
    ///
    /// 移除后需要重启服务以完全卸载。
    Remove {
        /// 要移除的技能名称
        name: String,
    },
}

/// 插件管理子命令
///
/// 提供本地插件包的安装、审计、启用、禁用、列出和移除能力。
/// 支持经审计的本地、Git/npm 包和已登记本地市场条目。
#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PluginCommands {
    /// 登记和查询本地插件市场
    Marketplace {
        #[command(subcommand)]
        command: PluginMarketplaceCommands,
    },
    /// 查看已安装或市场中插件的信息
    Read { name: String },
    /// 显式更新插件；不指定来源时使用已登记市场条目
    Update {
        name: String,
        #[arg(long)]
        source: Option<String>,
    },

    /// 列出所有已安装插件
    List,

    /// 审计本地插件目录或已安装插件
    Audit {
        /// 插件路径或已安装插件名称
        source: String,
    },

    /// 从本地目录安装插件
    Install {
        /// 本地插件目录
        source: String,
    },

    /// 启用已安装插件
    Enable {
        /// 插件名称
        name: String,
    },

    /// 禁用已安装插件
    Disable {
        /// 插件名称
        name: String,
    },

    /// 删除已安装插件
    Remove {
        /// 插件名称
        name: String,
    },
}

/// 已有本地市场后端支持的命令。
#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PluginMarketplaceCommands {
    /// 登记一个现有本地市场目录或受支持清单
    Add { source: String },
    /// 列出已登记市场
    List,
}

/// 迁移子命令
///
/// 建议先使用 `--dry-run` 预览，再执行并验证迁移结果。
#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum MigrateCommands {
    /// 从 OpenClaw 工作区导入记忆到当前 VibeWindow 工作区
    ///
    /// 默认从 `~/.openclaw/workspace` 读取；`--dry-run` 仅预览，不写入数据。
    Openclaw {
        /// OpenClaw 工作区路径（可选）
        ///
        /// 默认值：`~/.openclaw/workspace`
        #[arg(long)]
        source: Option<std::path::PathBuf>,

        /// 仅预览迁移，不写入数据
        #[arg(long)]
        dry_run: bool,
    },
}

/// 定时任务子命令
///
/// 周期任务使用 5 字段 Cron 表达式：`分 时 日 月 星期`。
/// `*` 表示任意值，`,` 表示列表，`-` 表示范围，`/` 表示步长。
/// 分钟为 0–59、时为 0–23、日为 1–31、月为 1–12、星期为 0–7（0 和 7 均为周日）。
/// 默认时区为 UTC，可通过 `--tz` 指定 IANA 时区。
/// 一次性任务使用 RFC3339 时间戳，固定间隔以毫秒计，延迟支持 s/m/h/d。
#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum CronCommands {
    /// 列出所有已调度的任务
    List,

    /// 添加新的周期性定时任务
    #[command(long_about = "\
添加新的周期性定时任务。

使用标准 5 字段 Cron 语法：'分 时 日 月 星期'。
默认使用 UTC 时区；使用 --tz 参数和 IANA \
时区名称来覆盖。

示例：
  shiju cron add '0 9 * * 1-5' 'Good morning' --tz America/New_York
  shiju cron add '*/30 * * * *' 'Check system health'")]
    Add {
        /// Cron 表达式
        ///
        /// 标准 5 字段格式：分 时 日 月 星期
        expression: String,

        /// IANA 时区名称（可选）
        ///
        /// 例如：America/Los_Angeles、Asia/Shanghai、Europe/London
        #[arg(long)]
        tz: Option<String>,

        /// 要执行的命令
        command: String,
    },

    /// 在指定 RFC3339 时间戳添加一次性任务
    #[command(long_about = "\
添加一个在指定 UTC 时间戳触发的一次性任务。

时间戳必须使用 RFC 3339 格式（例如 2025-01-15T14:00:00Z）。

示例：
  shiju cron add-at 2025-01-15T14:00:00Z 'Send reminder'
  shiju cron add-at 2025-12-31T23:59:00Z 'Happy New Year!'")]
    AddAt {
        /// 一次性任务的时间戳（RFC3339 格式）
        ///
        /// 格式：YYYY-MM-DDTHH:MM:SSZ
        at: String,

        /// 要执行的命令
        command: String,
    },

    /// 添加固定间隔的定时任务
    #[command(long_about = "\
添加一个按固定间隔重复执行的任务。

间隔以毫秒为单位。例如，60000 = 1 分钟。

示例：
  shiju cron add-every 60000 'Ping heartbeat'     # 每分钟
  shiju cron add-every 3600000 'Hourly report'    # 每小时")]
    AddEvery {
        /// 间隔时间（毫秒）
        every_ms: u64,

        /// 要执行的命令
        command: String,
    },

    /// 添加一次性延迟任务
    #[command(long_about = "\
添加一个从现在开始延迟指定时长后执行的一次性任务。

接受人类可读的时长格式：s（秒）、m（分钟）、\
h（小时）、d（天）。

示例：
  shiju cron once 30m 'Run backup in 30 minutes'
  shiju cron once 2h 'Follow up on deployment'
  shiju cron once 1d 'Daily check'")]
    Once {
        /// 延迟时长
        ///
        /// 支持格式：s（秒）、m（分钟）、h（小时）、d（天）
        delay: String,

        /// 要执行的命令
        command: String,
    },

    /// 移除已调度的任务
    ///
    /// 根据任务 ID 删除定时任务。
    /// 可以通过 `list` 命令查看任务 ID。
    Remove {
        /// 任务 ID
        id: String,
    },

    /// 更新已调度的任务
    #[command(long_about = "\
更新现有定时任务的一个或多个字段。

只更新指定的字段；其他字段保持不变。

示例：
  shiju cron update <task-id> --expression '0 8 * * *'
  shiju cron update <task-id> --tz Europe/London --name 'Morning check'
  shiju cron update <task-id> --command 'Updated message'")]
    Update {
        /// 任务 ID
        id: String,

        /// 新的 Cron 表达式
        #[arg(long)]
        expression: Option<String>,

        /// 新的 IANA 时区名称
        #[arg(long)]
        tz: Option<String>,

        /// 新的要执行的命令
        #[arg(long)]
        command: Option<String>,

        /// 新的任务名称
        #[arg(long)]
        name: Option<String>,
    },

    /// 暂停已调度的任务
    ///
    /// 临时停止任务的执行，但保留任务配置。
    /// 可以通过 `resume` 命令恢复执行。
    Pause {
        /// 任务 ID
        id: String,
    },

    /// 恢复已暂停的任务
    Resume {
        /// 任务 ID
        id: String,
    },
}

/// 记忆管理子命令
///
/// 类别包括 core（核心）、daily（日常）、conversation（会话），也支持自定义类别。
#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum MemoryCommands {
    /// 列出记忆条目（支持过滤）
    ///
    /// 支持按类别、会话过滤和分页；默认返回前 50 条。
    List {
        /// 按类别过滤
        ///
        /// 支持的值：core、daily、conversation 或自定义类别名称
        #[arg(long)]
        category: Option<String>,

        /// 按会话 ID 过滤
        #[arg(long)]
        session: Option<String>,

        /// 显示的最大条目数
        #[arg(long, default_value = "50")]
        limit: usize,

        /// 跳过的条目数（用于分页）
        #[arg(long, default_value = "0")]
        offset: usize,
    },

    /// 根据键获取特定的记忆条目
    ///
    /// 键名使用精确匹配。
    Get {
        /// 要查找的记忆键
        key: String,
    },

    /// 显示记忆后端统计信息和健康状况
    Stats,

    /// 清理记忆条目
    ///
    /// 可按键（支持前缀匹配）或类别清理；不带筛选参数将清理所有记忆，操作不可逆。
    /// 默认提示确认，`--yes` 跳过确认提示。
    Clear {
        /// 根据键删除单个条目（支持前缀匹配）
        #[arg(long)]
        key: Option<String>,

        /// 仅清理指定类别的条目
        #[arg(long)]
        category: Option<String>,

        /// 跳过确认提示
        #[arg(long)]
        yes: bool,
    },
}

/// 集成管理子命令
///
/// 提供第三方集成的发现、搜索和信息查询。
#[derive(Subcommand, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum IntegrationCommands {
    /// 列出所有集成（支持按类别或状态过滤）
    List {
        /// 按类别过滤
        ///
        /// 例如：chat、ai、productivity
        #[arg(long, short)]
        category: Option<String>,

        /// 按状态过滤
        ///
        /// 支持的值：active（已激活）、available（可用）、coming-soon（即将推出）
        #[arg(long, short)]
        status: Option<String>,
    },

    /// 根据关键词搜索集成
    ///
    /// 在集成名称和描述中搜索匹配的关键词。
    Search {
        /// 搜索关键词
        ///
        /// 将匹配集成名称和描述
        query: String,
    },

    /// 显示特定集成的详细信息
    ///
    /// 查看配置要求、功能说明和使用示例。
    Info {
        /// 集成名称
        name: String,
    },
}
