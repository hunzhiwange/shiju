# 工作台活动覆盖清单

**待统一回归。** 本轮按要求仅编写测试。下表全部 45 项均未实测，协议回放、PTY 回放、清单校验和实机联调均未执行。没有退出码、通过数或刷新耗时。

## 计数口径

- [身份集合](../../../crates/libs/app-catalog/src/acp_projection_tests.rs)与 [ACP 清单](acp.md)给出 42 个外部键和 1 个员工键。标准原生 13 项中 11 项重合，另有 mcode 和 dsh。合计 45 项。此处沿用源码基线，注册表差异待统一校验。
- 协议断言覆盖 43/43，实际回放 0/43。外部组按来源尝试就绪、执行、双审批、继续、完成、取消、断连和停止，来源不可用时只断言拒绝。员工组单独检查两轮、审批和退出。L 为本地来源，S 为会话模型。
- 原生识别有实现的为 12/13 个标准入口（全体 12/45）。三态指执行、需要处理和空闲，启动无信号保留运行中。dsh 暂无可靠判据。实测确认原生识别 0/13。
- [准入表](admission.md)的 31 项均拒绝原生启动，其中 25 项有交互线索但受限，4 项交互未证实，2 项仅指定入口证实仅协议。另有 1 项受保护员工。合计 32 项无标准原生入口。计入 dsh 后全表原生交互或识别未证实共 5 项。
- 标准入口需直连本地 macOS、登记目录、主机与实例授权及可运行安装。实际授权可启动确认 0/45，实机状态验证 0/45。版本来自[安装记录](../../shiju/agent-apps/macos/)或逐项发行物审阅，与当前运行版本无关。命令列只列程序及交互子命令，[网关固定参数与环境](../../../crates/libs/gateway-agent-apps/src/launch.rs#L325)可能跳过审批，实机等待须单独取证。

## 混合会话预期时间线

[网关测试](../../../crates/vw-agent/src/gateway/api/handlers/cli_workbench/native_tests.rs)中，编号为夹具步骤。后台先取列表，再读终端。每步按 ID 对比列表和项目快照，退出前还从零游标重新附着并核对全部字节。

1. OpenCode 启动只有运行中，Claude 标题显示工作。并行 Claude ACP 保持就绪，Shell 收到相同上报仍无活动。
2. OpenCode 底栏开始生成，切至 100×24 等待许可，Claude 转空闲。另一项目同名目标独立按根上报从工作转等待再继续。
3. 返回 80×24，连续清屏后继续，重绘输入区和快捷键后空闲。另一项目根上报已空闲。MiniMax Code 仅接受对应 ST 结束的专用上报。
4. 第二轮工作时退出，旧 ID 清除活动，新 ID 只显示运行中。Codex 恢复隔离沿用同文件 cli_workbench_native_activity_is_for_display_only，屏幕工作文字不能把停机记录改为工作。
5. [侧栏映射](../../../crates/vw-desktop/src/app/cli_workbench/view.rs#L459)按进程状态和活动展示，退出和 Shell 隐藏。真实前后台切换、断线重连、刷新周期及并列侧栏时间线均待授权实测。

统一回归入口为 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib cli_workbench_activity_mixed_background_sessions`（macOS）。另需复验同文件标准目录矩阵的 OpenCode 空闲帧。协议与恢复沿用各自定向用例。

## 逐项证据与缺口

| ACP 键 | 公共 ID | 协议阶段与来源 | 程序及版本依据 | 原生启动 | 原生判据或候选 | 反例与缺口 | 来源 |
|---|---|---|---|---|---|---|---|
| aionrs | aionrs | Linux 禁 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | aionrs 0.2.10 | 拒绝，未知 | 未接线，桥接器工具请求 | 补 0.2.10 普通分支，NDJSON 不代表 PTY | [审阅](adapters.md#aionrs) |
| amp-acp | amp | 禁 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | amp 0.0.1796918443-g16645f | 拒绝，受限 | 未接线，动态标题、插件确认 | 核实独立登录及引擎版本，排除 amp-acp | [审阅](manifest-candidates.md#amp-acp) |
| antigravity | agy | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | agy 1.5.2 | 标准，条件准入 | 根上报，三态 | 排除其他应用 | [安装](../../shiju/agent-apps/macos/agy.md)、网关测试 |
| auggie | auggie | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | auggie 0.37.1 | 拒绝，受限 | 未接线，OSC 7777 idle | 0.37.1 与配方主版本不符，排除初始空闲 | [审阅](commands.md#auggie) |
| autohand | autohand | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | autohand 0.9.11 | 拒绝，受限 | 未接线，OSC 7501 working、blocked、done | 绑定本轮，区分取消和完成 | [审阅](commands.md#autohand) |
| claude | claude | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | claude 2.1.318 | 标准，条件准入 | 标题和审批控件，三态 | 排除历史提问 | [安装](../../shiju/agent-apps/macos/claude.md)、网关测试 |
| codebuddy | codebuddy | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | codebuddy 2.179.3 | 拒绝，受限 | 未接线，工具运行、重试 | 补重试与恢复输入对照 | [审阅](commands.md#codebuddy) |
| codex | codex | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | codex 0.167.0 | 标准，条件准入 | 标题和当前底栏，三态 | 正文不得触发恢复 | [安装](../../shiju/agent-apps/macos/codex.md)、网关测试 |
| copilot | copilot | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | copilot ≥1 | 拒绝，受限 | 未接线，后台等待、取消栏 | 后台等待易误报审批，排除 --acp --stdio | [审阅](manifest-candidates.md#copilot) |
| cortex-code | cortex-code | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | cortex 1.2.64 | 拒绝，受限 | 未接线，连接、审批、输入区 | 核 coco 来源，排除批处理 | [审阅](binaries.md#cortex-code) |
| corust-agent | corust-agent | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | corust-agent-acp 0.6.0 | 拒绝，未知 | 未接线，ACP 握手 | 0.6.0 空帮助不能排除其他分支，补分派证据 | [审阅](adapters.md#corust-agent) |
| cursor | cursor | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | cursor-agent 2026.12.10-bbb5732 | 拒绝，受限 | 未接线，停止提示、任务数 | 核对别名真实目标，排除 IDE 和通用 agent | [审阅](manifest-candidates.md#cursor) |
| deepagents | deepagents | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | deepagents-acp 受管0.1.42 | 拒绝，仅协议 | 未接线，ACP 轮次 | 受管 0.1.42 JS 适配器，另核安装版 | [审阅](adapters.md#deepagents) |
| dimcode | dimcode | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | dim 0.5.28 | 拒绝，受限 | 未接线，OSC 7501 app=dim、blocked | 补停报及切换会话，排除 exec | [审阅](commands.md#dimcode) |
| dirac | dirac | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | dirac 0.6.6 | 拒绝，未知 | 未接线，--acp 轮次 | 补无该参数的持续交互证据 | [审阅](adapters.md#dirac) |
| droid | droid | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | droid ≥1 | 拒绝，受限 | 未接线，动画与停止提示 | 核实独立包，排除 exec 输出 | [审阅](manifest-candidates.md#droid) |
| 无 | dsh | 无 | dsh 0.2.2-rc.1 | 标准，条件准入 | 未证实 | 该版需 profile 且未附交互终端配置，排除其他产品控件 | [补充](native-gaps.md#dsh)、网关测试 |
| employee-acp | shiju | 仅授权 L，2 轮，逐轮审批，停止退出 | 员工进程，版本待核 | 仅授权员工 ACP | 无标准入口 | 排除异账号和错配目标 | [员工组](acp.md) |
| gemini | gemini | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | gemini 0.67.0 | 标准，条件准入 | 标题和取消提示，三态 | 排除旧提示 | [安装](../../shiju/agent-apps/macos/gemini.md)、网关测试 |
| glm-acp-agent | glm-agent | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | glm-acp-agent 1.19.0 | 拒绝，仅协议 | 未接线，ACP stdio | 仅限公开安装版，另核受管选项 | [审阅](adapters.md#glm-acp-agent) |
| goose | goose | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | goose session 1.62.0 | 拒绝，受限 | 未接线，进度、确认选择器 | 固定 session，普通 waiting 易误报 | [审阅](binaries.md#goose) |
| grok | grokbuild | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | grok 1.0.77 | 标准，条件准入 | 当前交互菜单，三态 | 排除普通问句 | [安装](../../shiju/agent-apps/macos/grokbuild.md)、网关测试 |
| harn | harn | 禁 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | harn 0.10.204 | 拒绝，未知 | 未接线，宿主审批 | serve acp、demo、portal 未证明内置代理 TUI | [审阅](binaries.md#harn) |
| hermes | hermes | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | hermes 0.23.0 | 标准，条件准入 | 状态栏，三态 | 排除历史输出 | [安装](../../shiju/agent-apps/macos/hermes.md)、网关测试 |
| iflow | iflow | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | iflow 0.5.19 | 拒绝，受限 | 未接线，输入组件流状态 | 缺可见映射，排除 --experimental-acp | [审阅](commands.md#iflow) |
| junie | junie | 仅 Linux GNU 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | junie 26.12.1 | 拒绝，受限 | 未接线，信任与工具审批 | 核完整应用包、JVM 和实际子进程 | [审阅](binaries.md#junie) |
| kilocode | kilocode | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | kilo ≥7 | 拒绝，受限 | 未接线，中断控件 | 核对双入口，禁用 kilocode acp 后备 | [审阅](manifest-candidates.md#kilocode) |
| kimi | kimi | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | kimi 2.5.1 | 标准，条件准入 | kimi-code上报，三态 | 清除后不得保留工作 | [安装](../../shiju/agent-apps/macos/kimi.md)、网关测试 |
| kiro | kiro | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | kiro-cli chat 3.10.1 | 拒绝，受限 | 未接线，工作提示、排队栏 | 固定 chat，区分排队和审批 | [审阅](manifest-candidates.md#kiro) |
| 无 | mcode | 无 | mcode 0.7.6 | 标准，条件准入 | 严格OSC7501，三态 | 排除BEL和mimo-code | [补充](native-gaps.md#mcode)、网关测试 |
| mimo-code | mimo-code | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | mimo 0.1.18 | 拒绝，受限 | 未接线，确认与编辑区 | 核 0.1.18，禁用 npx 后备 | [审阅](binaries.md#mimo-code) |
| nova | nova | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | nova 1.1.70 | 拒绝，受限 | 未接线，计划、工具审批 | 核 Compass 包，子代理结束不代表主轮完成 | [审阅](binaries.md#nova) |
| omp | omp | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | omp 18.22.0 | 标准，条件准入 | 根上报与底栏，三态 | 排除子代理 | [补充](native-gaps.md#omp)、网关测试 |
| openclaw | openclaw | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | openclaw 2026.11.1 | 标准，条件准入 | TUI状态栏，三态 | 裸命令未必进入tui，连接不等于工作 | [补充](native-gaps.md#openclaw)、网关测试 |
| opencode | opencode | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | opencode 1.19.5 | 标准，条件准入 | 根上报或底栏，三态 | 启动标题不足 | [安装](../../shiju/agent-apps/macos/opencode.md)、网关测试 |
| pi | pi | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | pi 1.5.0 | 标准，条件准入 | 根上报，三态 | 排除其他应用 | [安装](../../shiju/agent-apps/macos/pi.md)、网关测试 |
| poolside | poolside | S 不可用时可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | pool 1.0.16 | 拒绝，受限 | 未接线，确认动作 | 核归档归属，补默认批准对照 | [审阅](binaries.md#poolside) |
| qoder | qoder | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | qoder 最低主版本 0 | 拒绝，受限 | 未接线，取消提示、动画 | 补分派至 qodercli 的确切参数和目标 | [审阅](manifest-candidates.md#qoder) |
| qwen | qwen | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | qwen 最低主版本 0 | 拒绝，受限 | 未接线，标题、计时与取消 | 补关标题样本，禁继承自动批准 | [审阅](manifest-candidates.md#qwen) |
| sigit | sigit | Linux 禁 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | sigit 1.7.11 | 拒绝，受限 | 未接线，OSC 7501 权限、提问、认证 | 仅 Unix TTY，退出无清除帧 | [审阅](commands.md#sigit) |
| snow | snow | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | snow 0.9.14 | 拒绝，受限 | 未接线，流式计时 | 补流结束转工具帧 | [审阅](commands.md#snow) |
| stakpak | stakpak | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | stakpak 0.3.88 | 拒绝，受限 | 未接线，批量审批 | 部分拒绝后可能仍有待办 | [审阅](binaries.md#stakpak) |
| trae | trae | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | traecli 0.121.3 | 拒绝，受限 | 未接线，旋转符、提示区 | 核对 trae-cli 链接，排除 traex | [审阅](commands.md#trae) |
| vibe | vibe | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | vibe 3.2.2 | 拒绝，受限 | 未接线，权限选择、取消 | 核 uv 环境，分离 vibe-acp 和 Intel 版 | [审阅](binaries.md#vibe) |
| vtcode | vtcode | 可 L，S 按平台，3＋1 轮，双审批及取消，断连、退出 | vtcode 0.189.0 | 拒绝，受限 | 未接线，状态标题、审批浮层 | 补标题关闭及后台任务对照 | [审阅](binaries.md#vtcode) |
