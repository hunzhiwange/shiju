# 扩展终端准入审计

直连 macOS arm64 基线下，31 项中有 25 项具备交互线索但准入受限，4 项交互未知，2 项仅在指定入口证实仅协议。当前有权从工作台启动并验证的扩展终端为 **0**。全部保留独立 ACP 验收。身份取自 [注册键与公共 ID 对照](../../../crates/libs/app-catalog/src/acp_projection_tests.rs#L83)，程序名、别名和包名均不能代替公共 ID。

## 每行适用的控制点

1. [终端能力](../../../crates/vw-agent/src/gateway/api/handlers/cli_workbench/terminal.rs#L41)要求本地网关未关闭、对端回环、无 Origin、Forwarded 或 x-forwarded-* 头。NativeCli 要求 macOS，查询还需 include_apps。[会话创建](../../../crates/vw-agent/src/gateway/api/handlers/cli_workbench.rs#L491)要求规范目录恰为已登记项目工作树或沙箱。[terminal_command](../../../crates/vw-agent/src/gateway/api/handlers/cli_workbench/terminal/native.rs#L458)把本地目标送入 workbench_command，SSH 单独处理。
2. 表中实例来源均为候选配方。[生命周期查询](../../../crates/libs/gateway-agent-apps/src/lifecycle.rs#L143)可经 [native_cli_entry](../../../crates/libs/app-discovery/src/native_cli.rs#L19) 查 catalog_with_acp 的 AcpAdapter。[动态搜索路径](../../../crates/libs/app-access-service/src/gateway_execution.rs#L9)优先取当前平台 registered 的 executable，再回退到扩展目录命令，静态环境沿用主机路径。[read_native_cli](../../../crates/libs/app-discovery/src/read.rs#L156)按传入条目探测，缺命令返回空，非法命令拒绝。安装报告、配方、ACP 托管程序均不授予 PTY 权限。
3. 表中“隐藏”表示 [workbench_native_apps](../../../crates/libs/gateway-agent-apps/src/launch.rs#L144) 只遍历标准 catalog 的 NativeCli，31 项均不在内。即使调用方直接构造目标，[workbench_command_inner](../../../crates/libs/gateway-agent-apps/src/launch.rs#L257) 也先核同一目录，返回 422。表中“拒绝”指通过前置主机与目录条件后仍有此拒绝，以及下述独立防线，后续检查不会在同次请求中全部执行。
4. [主机授权](../../../crates/libs/gateway-agent-apps/src/launch.rs#L51)通过 [Capability::Launch](../../../crates/libs/app-access-service/src/access.rs#L538) 绑定租户和本地主机，主机不符为 403。authorize_native_login 先拒非标准 ID（422），再对 ClaudeOfficial、AgyOauth 的明确非所有者拒绝（403）。31 项均无该专属登录通道，账户登录成功也不能代替授权。workbench_selection 同样受限。
5. 列表与启动分别经 discover_installations 调 [标准 read](../../../crates/libs/app-discovery/src/read.rs#L27)，其命令来自标准目录，无法靠增加搜索路径发现扩展项。只选 Runnable，优先 PATH 默认，否则首个可运行实例。无实例则隐藏，启动不可用。参见 [MiMo 拒绝用例](../../../crates/libs/gateway-agent-apps/src/host_migration_2_tests/launch_tests.rs#L178)。
6. [validate_launch_request](../../../crates/libs/app-auth/src/apps/launch/request.rs#L12)要求主机、应用、实例 ID 唯一匹配，明确拒绝非标准应用。还要求当前执行环境、Runnable、绝对可执行文件及已记录的真实路径一致。工作台传规范化 home 为授权根，cwd 必须已规范化、无控制字符且在根内。请求为空参数、禁跳权限，校验后才追加[固定参数](../../../crates/libs/gateway-agent-apps/src/launch.rs#L338)。本表各项无现成专属参数或首条提示授权。不得改写 is_standard_catalog_app、跳过请求校验或借 Shell、SSH、恢复入口转发。

## 逐键决策

平台 M 指直连 macOS arm64，其他平台未授予。实例列指 app-lifecycle/src/native_cli 下对应配方文件（省略 agents_ 和 .rs，copilot_cursor 除外）的程序。交互列的“空”指候选 argv 为空，问号须先补证。状态列仅列待验证线索，当前原生状态统一未知。

| 规范键 | 公共 ID | 平台 | 实例来源与程序 | 交互参数 | 目录 | 授权 | 分类 | 状态线索 | 缺口或风险 |
|---|---|---|---|---|---|---|---|---|---|
| amp-acp | amp | M | vendor · amp | 空 | 隐藏 | 拒绝 | 受限 | 动态标题、插件确认 | 核实独立登录及引擎版本，排除 amp-acp |
| copilot | copilot | M | copilot_cursor · copilot | 空 | 隐藏 | 拒绝 | 受限 | 后台等待、取消栏 | 后台等待易误报审批，排除 --acp --stdio |
| cursor | cursor | M | copilot_cursor · cursor-agent | 空 | 隐藏 | 拒绝 | 受限 | 停止提示、任务数 | 核对别名真实目标，排除 IDE 和通用 agent |
| droid | droid | M | copilot_cursor · droid | 空 | 隐藏 | 拒绝 | 受限 | 动画与停止提示 | 核实独立包，排除 exec 输出 |
| kilocode | kilocode | M | vendor · kilo | 空 | 隐藏 | 拒绝 | 受限 | 中断控件 | 核对双入口，禁用 kilocode acp 后备 |
| kiro | kiro | M | copilot_cursor · kiro-cli | chat | 隐藏 | 拒绝 | 受限 | 工作提示、排队栏 | 固定 chat，区分排队和审批 |
| qoder | qoder | M | editor · qoder | 空？ | 隐藏 | 拒绝 | 受限 | 取消提示、动画 | 补分派至 qodercli 的确切参数和目标 |
| qwen | qwen | M | editor · qwen | 空 | 隐藏 | 拒绝 | 受限 | 标题、计时与取消 | 补关标题样本，禁继承自动批准 |
| auggie | auggie | M | commands · auggie | 空 | 隐藏 | 拒绝 | 受限 | OSC 7777 idle | 0.37.1 与配方主版本不符，排除初始空闲 |
| autohand | autohand | M | commands · autohand | 空 | 隐藏 | 拒绝 | 受限 | OSC 7501 working、blocked、done | 绑定本轮，区分取消和完成 |
| dimcode | dimcode | M | commands · dim | 空 | 隐藏 | 拒绝 | 受限 | OSC 7501 app=dim、blocked | 补停报及切换会话，排除 exec |
| sigit | sigit | M | commands · sigit | 空 | 隐藏 | 拒绝 | 受限 | OSC 7501 权限、提问、认证 | 仅 Unix TTY，退出无清除帧 |
| snow | snow | M | commands · snow | 空 | 隐藏 | 拒绝 | 受限 | 流式计时 | 补流结束转工具帧 |
| codebuddy | codebuddy | M | editor · codebuddy | 空 | 隐藏 | 拒绝 | 受限 | 工具运行、重试 | 补重试与恢复输入对照 |
| iflow | iflow | M | editor · iflow | 空 | 隐藏 | 拒绝 | 受限 | 输入组件流状态 | 缺可见映射，排除 --experimental-acp |
| trae | trae | M | editor · traecli | 空 | 隐藏 | 拒绝 | 受限 | 旋转符、提示区 | 核对 trae-cli 链接，排除 traex |
| goose | goose | M | binary · goose | session | 隐藏 | 拒绝 | 受限 | 进度、确认选择器 | 固定 session，普通 waiting 易误报 |
| junie | junie | M | binary · junie | 空 | 隐藏 | 拒绝 | 受限 | 信任与工具审批 | 核完整应用包、JVM 和实际子进程 |
| poolside | poolside | M | binary · pool | 空 | 隐藏 | 拒绝 | 受限 | 确认动作 | 核归档归属，补默认批准对照 |
| stakpak | stakpak | M | binary · stakpak | 空 | 隐藏 | 拒绝 | 受限 | 批量审批 | 部分拒绝后可能仍有待办 |
| vtcode | vtcode | M | binary · vtcode | 空 | 隐藏 | 拒绝 | 受限 | 状态标题、审批浮层 | 补标题关闭及后台任务对照 |
| cortex-code | cortex-code | M | vendor · cortex | 空 | 隐藏 | 拒绝 | 受限 | 连接、审批、输入区 | 核 coco 来源，排除批处理 |
| mimo-code | mimo-code | M | vendor · mimo | 空 | 隐藏 | 拒绝 | 受限 | 确认与编辑区 | 核 0.1.18，禁用 npx 后备 |
| vibe | vibe | M | vendor · vibe | 空 | 隐藏 | 拒绝 | 受限 | 权限选择、取消 | 核 uv 环境，分离 vibe-acp 和 Intel 版 |
| harn | harn | M | experimental · harn | 未知 | 隐藏 | 拒绝 | 未知 | 宿主审批 | serve acp、demo、portal 未证明内置代理 TUI |
| nova | nova | M | experimental · nova | 空 | 隐藏 | 拒绝 | 受限 | 计划、工具审批 | 核 Compass 包，子代理结束不代表主轮完成 |
| aionrs | aionrs | M | adapters · aionrs | 未知 | 隐藏 | 拒绝 | 未知 | 桥接器工具请求 | 补 0.2.10 普通分支，NDJSON 不代表 PTY |
| corust-agent | corust-agent | M | adapters · corust-agent-acp | 未知 | 隐藏 | 拒绝 | 未知 | ACP 握手 | 0.6.0 空帮助不能排除其他分支，补分派证据 |
| deepagents | deepagents | M | adapters · deepagents-acp | 无 | 隐藏 | 拒绝 | 仅协议 | ACP 轮次 | 受管 0.1.42 JS 适配器，另核安装版 |
| dirac | dirac | M | adapters · dirac | 未知 | 隐藏 | 拒绝 | 未知 | --acp 轮次 | 补无该参数的持续交互证据 |
| glm-acp-agent | glm-agent | M | adapters · glm-acp-agent | 无 | 隐藏 | 拒绝 | 仅协议 | ACP stdio | 仅限公开安装版，另核受管选项 |

## 后续授权与证据

- 任务 24 按[清单组](manifest-candidates.md)前八项、25 按[命令与编辑器组](commands.md)八项、26 按[独立发行版组](binaries.md)除 harn 外九项逐个申请。最窄范围为单租户、本地主机、登记项目、单个公共 ID、指定发行版的重发现实例和表中固定 argv，仅交互 PTY 与本会话只读状态观察。分派不明先阻塞。保留原审批，不附加提示、自动安装、账户切换、任意参数或恢复权限。须先有明确的逐产品授权及相应目录、重发现、请求校验支持，缺任一项保持拒绝。
- 任务 26 的 harn 与任务 27 的 aionrs、corust-agent、dirac 先核同版命令分派与持续输入，暂不申请。按[适配器证据](adapters.md)，deepagents-acp 受管 JS 的 dist/cli.js 接收模型和工作区配置，独立 Python CLI 能力不可移植。glm-acp-agent 1.18.0、1.19.0 的发行验收限定公开入口为 ACP stdio，握手回读相应版本。两者只做协议回放，不授原生权限。
- 获准后保存版本、参数、尺寸与脱敏控制序列，覆盖两轮工作、等待、继续、结束、退出及旧回显反例。优先专用事件，再核当前标题与可见底部，退出优先，弱信号只显示。ACP 另按当前 prompt、未决权限请求及对应响应判定，禁止用协议结果填补 PTY 缺口。
