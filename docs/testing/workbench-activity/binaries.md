# 独立发行版的终端交互证据

以 ShiJu `96763c14f0` 为基线。下文配方名对应 `crates/libs/app-lifecycle/src/native_cli/agents_{binary,vendor,experimental}.rs`，同名安装记录见 [binary](../../shiju/agent-apps/acp-native-cli/agents_binary.md)、[vendor](../../shiju/agent-apps/acp-native-cli/agents_vendor.md)、[experimental](../../shiju/agent-apps/acp-native-cli/agents_experimental.md)。驱动文件相对 `crates/libs/llm-runtime/src/acp/model_source/drivers/`，默认和本地 ACP 参数取自 `crates/libs/acp-agent-registry/src/agent_registry.rs`。双架构指 arm64 和 x86_64。版本指原生配方或既有安装记录，滚动文档只能说明入口和功能。

十项均无对应 herdr 清单。本轮只查来源，未运行验证、启动会话或采集屏幕。各项实际列×行、控制序列及重绘位置均未知。下列结构是来源描述或待采项，反例供构造负样本。能证明交互入口的九项均未计入工作台原生支持。没有足够依据判定任何产品仅支持协议。

解除阻塞前须逐项补采直连 macOS 的授权记录，注明版本、架构、参数、实际尺寸与标题配置。只留脱敏的标题变化、当前底部网格和必要控制序列。连续两轮区分提交、工作、审批或提问、继续、恢复可输入，另留中断、退出及历史残留对照。授权不足或无可见差异时保持未知。ACP 另按轮次和权限事件验收。

[ACP 外部组](acp.md)的 Unix 用例 `cli_workbench_acp_external_activity_by_backend` 隔离网关上游。以下是已写断言，尚无执行结果。L 指 `cli_local`，S 指 `session_model`，不支持的来源应返回 400。每个可用来源开两个会话。首个会话从就绪进入执行，两次等待审批并继续后完成，第二轮拒绝后取消，第三轮断流。另一会话在等待中停止。晚到事件不得覆盖终态，列表与项目快照须一致，ACP 的 `agent_activity` 应为空。十项均缺供应商实机轮次，Windows 未覆盖。

按[准入表](admission.md)，十项均缺标准目录授权和同版连续帧。macOS 用例 `cli_workbench_native_binaries_admission` 在隔离主机放置同名程序，预期扩展目录含 NativeCli，工作台隐藏对应 ID、不可选实例，有无首条提示均返回 422。该用例待统一执行，只覆盖请求限制。十项均未接入原生分派，故未编写或运行 `cli_workbench_activity_binaries_live_turns`。连接、下载和初始化进度均不表示轮次执行。

## goose

- **入口依据**　binary 的独立 CLI 用 `goose session` 进入会话。`goose run -t <文本>` 为一次性调用，`goose.rs` 固定 `goose acp`。
- **版本与平台**　macOS 双架构 1.62.0，Linux 配方仅发现。见 [v1.62.0 会话源码](https://github.com/aaif-goose/goose/blob/v1.62.0/crates/goose-cli/src/session/mod.rs#L630-L685)。
- **工作信号**　[提交路径](https://github.com/aaif-goose/goose/blob/v1.62.0/crates/goose-cli/src/session/mod.rs#L830-L847) 调用 thinking 钩子并显示进度，处理响应后隐藏进度并打印耗时。钩子参数未必出现在 PTY。
- **交互与结束**　[工具确认](https://github.com/aaif-goose/goose/blob/v1.62.0/crates/goose-cli/src/session/mod.rs#L2290-L2344) 隐藏进度、请求响铃、渲染工具摘要和选择器。处理后回到循环的 waiting 和 report_idle，再读输入。Exit 才跳出循环。
- **反例**　waiting 指普通输入就绪。旧耗时行、孤立响铃和进度消失都不能判定本轮完成。
- **协议证据**　Unix 外部组 `goose`，可 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　有证据的交互模式。补普通确认与自定义提示两种布局、批准后继续及取消返回的字节差异。

## junie

- **入口依据**　binary 的 `junie` 启动器转入 `payload/Applications/junie.app/Contents/MacOS/junie`，依赖完整应用包及 JVM。`junie.rs` 要求 `junie --acp=true`。
- **版本与平台**　macOS 双架构 26.12.1（4289.3），Linux 仅发现。[官方快速入门](https://junie.jetbrains.com/docs/junie-cli.html) 描述交互使用。
- **工作信号**　尚缺从编辑区提交到执行工具的动态区域。启动 JVM 和检测更新均早于有效轮次。
- **交互与结束**　官方说明有命令审批选择，允许后可继续。未见该构建选择器关闭与输入区恢复的连续记录。
- **反例**　历史允许选项和白名单说明不能判为当前请求。
- **协议证据**　Unix 外部组 `junie`，仅 Linux GNU 可 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　有证据的交互模式。补完整包启动后首次信任、工具审批、拒绝及下一轮输入区对照。

## poolside

- **入口依据**　binary 将分架构归档成员发布为 `pool`。[上游用法](https://github.com/poolsideai/pool#approval-modes) 以 `pool` 开始会话。`poolside.rs` 要求 `pool acp`，托管模型另有 Linux 隔离条件。
- **版本与平台**　macOS、Linux 双架构 1.0.16。安装记录只回读版本。
- **工作信号**　尚缺工具执行期间进度区域。Build 和 Plan 是工作方式。
- **交互与结束**　默认对未获允许的动作请求确认。未确定选择器、继续执行和恢复提示符的布局。
- **反例**　Shift+Tab 切换的审批模式常驻时不能判为待审批。
- **协议证据**　Unix 外部组 `poolside`，S 不可用时可 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　有证据的交互模式。补默认模式下已允许动作与触发确认动作的同尺寸对照。

## stakpak

- **入口依据**　binary 的 `stakpak` 进入交互流程，`stakpak.rs` 使用 `stakpak acp`。
- **版本与平台**　macOS、Linux 双架构 0.3.88。见 [固定版使用说明](https://github.com/stakpak/agent/blob/v0.3.88/README.md)。
- **工作信号**　交互启动可后台更新，尚缺提交后当前工具组的执行标记。
- **交互与结束**　支持批量工具审批。待确认一组动作获准后剩余动作、进度与底部输入区的变化。
- **反例**　浏览器登录引导、已审批工具列表和更新通知均可能跨帧保留。
- **协议证据**　Unix 外部组 `stakpak`，可 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　有证据的交互模式。补单项和批量批准、部分拒绝以及工具组收起后的帧。

## vtcode

- **入口依据**　binary 的 [`vtcode` 启动 TUI](https://github.com/vinhnx/VTCode/blob/0.189.0/README.md)。`vtcode.rs` 要求 `vtcode acp`，注册表另开 VT_ACP_ENABLED 和 VT_ACP_ZED_ENABLED。
- **版本与平台**　macOS 双架构 0.189.0+88e91d0d4712，Linux 仅发现。见 [固定版交互说明](https://github.com/vinhnx/VTCode/blob/0.189.0/docs/user-guide/interactive-mode.md#L97-L122)。
- **工作信号**　默认标题由动画和项目名组成，动画与页脚同步。选配 status 才有 Thinking、Working 等文字。可关闭标题或减少动画。
- **交互与结束**　阻塞、审批或输入浮层可对应标题感叹号。审批等待静止。浮层消失后需区分继续工作和 Ready 并恢复编辑。
- **反例**　后台任务也能驱动动画。静态图标、项目名中的感叹号和单独 Waiting 无法定位审批。
- **协议证据**　Unix 外部组 `vtcode`，可 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　有证据的交互模式。补默认、显式 status 和关闭标题三组，包含窄屏审批浮层与后台任务仍在运行的空闲帧。

## cortex-code

- **入口依据**　vendor 从 coco 目录取 `cortex`。[官方 CLI 参考](https://docs.snowflake.com/en/user-guide/cortex-code/cli-reference) 区分交互 `cortex`、单次 `-p` 和批处理 `exec`。`cortex.rs` 固定 `cortex acp serve`。
- **版本与平台**　macOS、Linux 双架构 1.2.64+221048.986e7698b1a7。
- **工作信号**　尚缺会话内执行请求的动态行。连接成功只表示连接可用。
- **交互与结束**　交互审批须定位当前选择区。批处理可直接拒绝需批准的调用并退出，无法提供交互恢复帧。
- **反例**　批处理拒绝文本和登录提示不能判为本轮工具等待。
- **协议证据**　Unix 外部组 `cortex-code`，可 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　有证据的交互模式。补连接就绪、执行、审批后继续与回到斜杠命令输入区的序列。

## mimo-code

- **入口依据**　vendor 取 `mimo`。[固定版说明](https://github.com/XiaomiMiMo/MiMo-Code/blob/v0.1.18/README.md) 给出本地 TUI。`mimo_code.rs` 对应本地 `mimo acp`，默认 ACP 经 npx 使用 `@mimo-ai/cli@0.1.17` 加 acp。
- **版本与平台**　macOS、Linux 双架构 0.1.18，Linux x64 取 baseline 包。
- **工作信号**　尚缺本地 TUI 活动区与输入区的同步变化。远端服务存活无法说明本地轮次。
- **交互与结束**　文档区分启动时的高权限确认与常规操作确认。未获默认权限下继续执行和输入恢复布局。
- **反例**　启动确认、提供商菜单及历史确认文本不能判为当前工具等待。
- **协议证据**　Unix 外部组 `mimo-code`，可 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　有证据的交互模式。仅考察本地 `mimo`，不复用 `mcode`，不回退到 npx。补默认会话的确认、拒绝和返回编辑区，不扩大权限。

## vibe

- **入口依据**　vendor 用 uv 安装 mistral-vibe。[入口记录](../../shiju/acp-model-source/native-help/provider-config.md) 区分交互 `vibe`、`vibe.rs` 对应的无参 `vibe-acp` 和独立的 `vibe-app-server`。
- **版本与平台**　安装记录为 macOS arm64 和 Linux 双架构 3.2.2，macOS Intel 2.24.0。[受控 ACP 记录](../../shiju/acp-model-source/evidence/vibe.md) 是另一个版本 3.0.4。
- **工作信号**　两条原生版本线都缺当前响应区、进度及底部编辑区的关联证据。
- **交互与结束**　协议权限回调不能证明终端浮层形态。选择后恢复执行与轮末可输入尚待区分。
- **反例**　安装回执、服务就绪和旧工具卡片均不能标记当前轮次。
- **协议证据**　Unix 外部组 `vibe`，可 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　有证据的交互模式。两种 macOS 架构分别补权限选择、继续、取消和下一轮输入帧。

## harn

- **入口依据**　experimental 的 `harn` 是语言运行时。[固定版 README](https://github.com/burin-labs/harn/blob/v0.10.204/README.md) 给出 demo、portal 和由宿主呈现审批的方式。`harn.rs` 对应 `harn serve acp --session-environment isolated`。
- **版本与平台**　0.10.204，macOS、Linux GNU 双架构。此配方未列 Windows。
- **工作信号**　运行记录可以描述工具事件，缺少绑定同一前台交互轮次的终端结构。
- **交互与结束**　宿主可自行实现审批。未确认独立发行版内有可重复提交、询问并返回输入的代理子命令。
- **反例**　portal 的历史时间线、示例执行结束、服务监听均无法证明原生会话就绪。
- **协议证据**　Unix 外部组 `harn`，禁 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　当前无法准入。先取得该版本内置代理交互命令和宿主边界证据，再采同一 PTY 两轮，不能据此断言仅协议。

## nova

- **入口依据**　experimental 限定 Compass `@compass-ai/nova` 的 `scripts/bin-wrapper.mjs`。[上游交互说明](https://github.com/Compass-Agentic-Platform/nova) 使用 `nova`。`nova.rs` 对应本地 `nova acp`，默认 ACP 经 npx 固定 1.1.65。
- **版本与平台**　安装记录 1.1.66 → 1.1.70，macOS、Linux 双架构。NOVA_HOSTS 另列 Windows x64，不含 Windows arm64。
- **工作信号**　尚缺 1.1.70 提交后主会话与子代理进度的分区依据。
- **交互与结束**　上游描述计划、文件和工具审批。[1.1.65 记录](../../shiju/acp-model-source/native-help/additional-agents.md) 只提供配置线索，无法确定新版审批关闭和编辑区恢复时序。
- **反例**　静态审批级别、setup 菜单、同名 OpenStack 命令均不能证明代理正在等待。
- **协议证据**　Unix 外部组 `nova`，可 L，S 按平台。可用来源待回放双审批、拒绝取消、断流和等待中停止。
- **终端结论**　有证据的交互模式。补官方包装器下计划与工具审批的区别、子代理结束但主轮仍在执行的对照。
