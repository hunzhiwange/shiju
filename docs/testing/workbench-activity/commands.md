# 命令行与编辑器组的原生交互证据

以 ShiJu `1a128d1444` 为配方基线。下文 C、E 分别指 `crates/libs/app-lifecycle/src/native_cli/agents_commands.rs`、同目录的 `agents_editor.rs`。公共 npm 平台见上一级 `native_cli.rs` 的 `NPM_HOSTS`，含 macOS、Linux、Windows 的 arm64 和 x64。各节 ACP 参数对照 `crates/libs/llm-runtime/src/acp/model_source/drivers/<产品键>.rs`，Snow 另查 `crates/libs/acp-agent-registry/src/managed_runtime/windows/snow.json`。配方覆盖仅说明安装渠道。工作台还需通过 `crates/libs/gateway-agent-apps/src/launch.rs` 的 `workbench_native_apps` 目录、授权和安装检查。

以下只读发行物，八项均有交互入口依据，未确认任何一项在直连 macOS 仅有协议。没有启动会话或采集屏幕，八项实际列×行、折行及光标位置均未知，未计入实测支持。OSC 样本由源码简化，ST 表示 ESC 加反斜杠。只取当前已授权子进程的状态字段，忽略正文、路径、标题内容和消息载荷。进程退出优先于残留状态。

解除阻塞前须逐项补同版脱敏连续帧，记录实际尺寸、语言、主屏或备用屏、控制序列和底部布局。建议在 80×24 与 120×40 各覆盖空闲、工作、等待、响应后继续、完成、第二轮取消与退出，保留旧提示仍在屏幕的反例。未取得帧前，内部变量和翻译键只供定位，不作屏幕规则。

[ACP 外部组](acp.md)的 `cli_workbench_acp_external_activity_by_backend` 在 Unix 隔离上游。下列均为已写断言，待统一回归。L 表示 `cli_local`，S 表示 `session_model`，不支持的来源应返回 400。每个可用来源的首个会话从就绪进入执行，两次等待审批并继续后完成，第二轮拒绝后取消，第三轮断流。另一会话在等待时停止。旧事件不得改写终态，列表和项目快照须一致，ACP 的 `agent_activity` 应为空。八项均未运行供应商进程或实际模型，Windows 未覆盖。

按[准入表](admission.md)，八项均缺标准目录授权。macOS 用例 `cli_workbench_native_commands_admission` 在隔离主机放置同名可执行文件，预期扩展目录有 NativeCli 标记，工作台隐藏公共 ID，实例不可选，有无首条提示均返回 422。此用例待执行，只覆盖请求限制。八项均未接入原生状态分派，缺授权及同版连续帧，未编写或运行 `cli_workbench_activity_commands_live_turns`。编辑器、诊断终端、单次调用和启动横幅均排除。

## auggie

- 入口依据　C:51 的 `auggie`。随包 README 说明独立交互，`augment.mjs` 将 `--acp` 切到协议模式。
- 版本与平台　本地 macOS 的 `@augmentcode/auggie@0.37.1`，版本见 package.json。公共 npm 配方最低主版本为 1，不能据此推定新版行为。
- 工作信号　打包代码在非 idle 且允许排队时替换输入框占位符，显示排队提示。仅能说明当前输入可能排队。
- 交互与结束　搜索 `uc==="idle"` 可见写入 `ESC ]7777;idle BEL`。初始空闲也可写入，须结合前一轮状态。权限弹窗及响应后重绘尚缺样本。
- 反例　普通帮助与 Vim 模式都含 Esc 中断提示，不能据此判忙。
- 协议证据　[外部组 auggie](acp.md#逐键预期与缺口)，Unix 可 L，S 按平台。双审批、取消、断流及等待中停止待回归，实机未测。
- 终端结论　准入受限。还需补匹配配方的 1.x 版，分清排队、审批和首次空闲，记录取消后输入框复位。

## autohand

- 入口依据　C:50。README 的 `autohand` 启动 REPL，`-p` 单次运行，`--acp` 走协议。
- 版本与平台　本地 `autohand-cli@0.9.11`，配方覆盖 macOS、Linux 双架构及 Windows x64。
- 工作信号　`dist/chunk-42SH3HHZ.js` 中 AgentProgramStatus 在交互 TTY 发布 OSC 7501，字段含 `state=working`、`app=autohand`，可附 id。结构化输出、协议及单次提示受开关过滤。
- 交互与结束　wait 发布 blocked 和 kind，prompt 可进入 question，等待解除后恢复基础状态。外层操作成功为 done，失败为 error，取消为 idle。OSC 0 标题另有旋转帧、等待半圆和空闲对勾。
- 反例　`dist/chunk-BUHV5BHF.js` 提交时写出的 ESC 中断提示可留在历史区。标题对勾也不证明某轮成功。
- 协议证据　[外部组 autohand](acp.md#逐键预期与缺口)，Unix 可 L，S 按平台。双审批、取消、断流及等待中停止待回归，实机未测。
- 终端结论　准入受限。还需补权限和问答嵌套、解除顺序、取消以及备用屏恢复帧。区分取消回 idle 与成功 done。

## dimcode

- 入口依据　C:48–49。README 和 `bin/dim.mjs` 对应默认 `dim` TUI，`dim exec` 单次执行，`dim acp` 为协议。
- 版本与平台　本地 `dimcode-darwin-arm64@0.5.28/bin/dimcode` 内嵌 JS。macOS、Linux arm64 和 Windows x64 可安装，macOS、Linux x64 仅发现。
- 工作信号　createProgramStatusReporter 用 BRAND.commandName，故帧为 `ESC ]7501;state=working:app=dim ST`。环境中 DIM_TERMINAL_STATUS 为 off 时停报。
- 交互与结束　createProgramStatusResolver 优先返回 blocked，解除后按 busy 恢复 working。忙转闲按 completed、failed 或其他结果保留 done、error 或 idle。切换会话重置。底栏优先显示回答或权限请求，再显示中断及队列数。
- 反例　静态快捷键帮助、压缩提示、能力查询和 clear 都不能证明正在执行。
- 协议证据　[外部组 dimcode](acp.md#逐键预期与缺口)，Unix 可 L，S 按平台。双审批、取消、断流及等待中停止待回归，实机未测。
- 终端结论　准入受限。还需补 dim 身份映射、关闭上报时的底栏及换会话残留样本。仅发现的 macOS、Linux x64 不计可执行，禁止用 dim 替代公共 ID。

## sigit

- 入口依据　C:54–92 和 [sigit 1.7.11 源码](https://docs.rs/crate/sigit/1.7.11/source/src/main.rs) 的 run_interactive。Unix 下 `sigit` 直连 TTY 进入备用屏，`--acp` 使用标准流。
- 版本与平台　macOS arm64 归档有 1.7.11 和 1.7.10，x64 仅发现。Linux、Windows 双架构有 npm 配方。1.7.11 的非 Unix 分支拒绝交互终端，Windows 当前无法准入该 TUI。
- 工作信号　同版 [program_status.rs](https://docs.rs/crate/sigit/1.7.11/source/src/program_status.rs) 和 src/chat 的状态调用输出 `ESC ]7501;state=working:app=sigit ST`。输出非 TTY 时丢弃，重复状态去重。
- 交互与结束　blocked 的 kind 有 permission、question、auth。解除后按当前状态回 working 或终态，区分 done、error 和 idle。退出不发送全局清除。
- 反例　ACP 加载通知也带旋转字符和秒数。没有重复帧不等于完成。
- 协议证据　[外部组 sigit](acp.md#逐键预期与缺口)，Unix Linux 禁 L，S 按平台。双审批、取消、断流及等待中停止待回归，实机未测。
- 终端结论　准入受限。Unix 交互还需补输出重定向、阻塞时退出和 1.7.10 独立记录。macOS x64 仅发现，Windows 1.7.11 无交互入口。

## snow

- 入口依据　C:52 和 [snow-ai 0.9.14](https://registry.npmjs.org/snow-ai/-/snow-ai-0.9.14.tgz) 的 README、bundle/cli.mjs。交互用 `snow`，协议用 `--acp`。
- 版本与平台　公共 npm 平台。Windows x64 清单为 pending，仅借其定位包版本。
- 工作信号　isStreaming 控制计时起点与复位。流结束可能转入工具阶段。
- 交互与结束　界面分别检查 pendingToolConfirmation 与 pendingUserQuestion。循环暂停可用 /continue 继续，尚无整轮结束后输入区复位的可靠外部标志。
- 反例　暂停提示也含 ESC 中断字样。排除同名数据平台工具。
- 协议证据　[外部组 snow](acp.md#逐键预期与缺口)，Unix 可 L，S 按平台。双审批、取消、断流及等待中停止待回归，实机未测。
- 终端结论　准入受限。还需补流转工具确认、问答、暂停恢复和正常结束的底部变化。补取消后返回输入的帧，流结束不能判整轮完成。

## codebuddy

- 入口依据　E:39 和 [腾讯发行包](https://registry.npmjs.org/@tencent-ai/codebuddy-code/-/codebuddy-code-2.179.3.tgz) 的 dist/codebuddy.js。区分 `codebuddy` 交互与 `--acp` 标准流。
- 版本与平台　公共 npm 平台，审阅 2.179.3。Windows 清单的 2.179.3-windows-stock-v1 是封装版本。
- 工作信号　状态渲染区分 model_streaming、tool_executing 和重试，工具执行分支显示 running 加工具名。
- 交互与结束　Tool use 确认框含问题、单次与会话范围编号选项。选择后需观察重新执行或恢复输入，确认框消失不能单独判完成。
- 反例　启动阶段也有耗时和中断提示。历史编号列表可能与权限框同形。
- 协议证据　[外部组 codebuddy](acp.md#逐键预期与缺口)，Unix 可 L，S 按平台。双审批、取消、断流及等待中停止待回归，实机未测。
- 终端结论　准入受限。还需补拒绝、允许后续跑、重试及最终提示符帧。只对照 codebuddy 2.179.3，排除编辑器及启动计时。

## iflow

- 入口依据　E:40–48、[iFlow CLI](https://github.com/iflow-ai/iflow-cli) 与 [0.5.19 发行包](https://registry.npmjs.org/@iflow-ai/iflow-cli/-/iflow-cli-0.5.19.tgz) 的 bundle/iflow.js。交互用 `iflow`，协议为 `--experimental-acp`。
- 版本与平台　macOS、Windows 双架构及 Linux arm64。配方未列 Linux x64，Windows x64 候选清单仍为 pending。
- 工作信号　Ink 输入组件接收 streamingState 和 submitQuery，内部流状态无法直接从 PTY 读取。
- 交互与结束　shellConfirmationDialog 区分 ProceedOnce 和会话允许。需观察提交后流恢复及最终输入框，尚缺结束控制序列依据。
- 反例　模型选择菜单也有 Enter 和 Esc，常驻权限模式标签不能代表待审批。
- 协议证据　[外部组 iflow](acp.md#逐键预期与缺口)，Unix 可 L，S 按平台。双审批、取消、断流及等待中停止待回归，实机未测。
- 终端结论　准入受限。还需补默认权限下 Shell 确认与模型菜单对照、取消和第二轮。只对照 iflow 0.5.19，排除诊断终端及模型菜单。

## trae

- 入口依据　E:50 起及 trae_owns。只取 `traecli` 交互进程，`-p` 为非交互，`traecli acp serve` 为协议。
- 版本与平台　配方覆盖 macOS、Linux 双架构。本地 macOS arm64 的 traecli 链接到 trae-cli，Go 构建参数 conf.Version=0.121.3，SHA-256 前缀 `7648c66ffb535e83`。与托管目录中的 traex 分开取证。
- 工作信号　二进制含 tui/repl、MessageRenderer.TickSpinner 和 InputMode.Prompt 符号，能定位渲染组件，无法还原具体帧与时序。
- 交互与结束　CmdAskUserQuestion 和权限模式切换分别存在。缺确认、回答后恢复输入及轮次结束的可见证据。
- 反例　编辑器窗口、权限模式切换、历史 Allow once 和静态图标均不能标为等待。
- 协议证据　[外部组 trae](acp.md#逐键预期与缺口)，Unix 可 L，S 按平台。双审批、取消、断流及等待中停止待回归，实机未测。
- 终端结论　准入受限。还需补同版 CLI 的问答与审批对照，单独核对托管版。限 traecli 0.121.3，排除 -p、编辑器及 traex。
