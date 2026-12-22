# 工作台原生终端对照清单

调查基线为 ShiJu `9dadbea7b8` 和 herdr `e8d7d970`。目标平台统一为直连 macOS arm64。八项均有 ACP 入口，均缺少可归属到原生发行版的完整 PTY 轮次。没有一项据此计入工作台原生支持，也没有证据断言某个产品仅有协议模式。

- 配方文件位于 `crates/libs/app-lifecycle/src/native_cli/`。归档版本或 npm 最低主版本仅描述安装来源。驱动文件位于 `crates/libs/llm-runtime/src/acp/model_source/drivers/`。
- ACP 命令和固定版本分别取自 `crates/libs/acp-agent-registry/src/agent_registry.rs` 和同目录 `managed_runtime/contracts.json`。交互入口参考 `docs/shiju/acp-model-source/native-help/` 下各产品小节。已有模型来源回执只说明相应请求路径，不能证明终端布局。
- herdr 的 `src/detect/mod.rs` 和 `src/detect/manifests/` 提供命令线索及下列候选结构。清单版本独立于产品版本。别名只供检索。底部行数按非空行计，八项实际屏幕列×行、控制序列时序均未知。近期文本规则需另找当前可见控件佐证。
- 解除原生阻塞前，按[准入表](admission.md)补获准发行版、实际启动参数、终端尺寸及脱敏重绘序列。至少记录进入工作、等待处理、响应后继续、恢复输入、第二轮和退出，另留历史回显反例。保留必要 OSC 和光标变化，删除正文与路径。控件消失时状态仍可未知，进程退出优先，弱信号不得触发操作。
- [ACP 外部组](acp.md)的 `cli_workbench_acp_external_activity_by_backend` 在 Unix 隔离上游，以下均为待回归断言。L 指 `cli_local`，S 指 `session_model`。每个可用来源的首个会话依次执行三轮，第一轮从就绪到执行，两次等待审批并继续后完成，第二轮拒绝后取消，第三轮断流。另一会话在等待中停止。旧事件不得改写终态，列表与项目快照须一致，ACP 的 `agent_activity` 须为空。不支持的来源预期返回 400。八项均无本次实测结果，Claude 线协议回放不计入本组。
- 直连 macOS 的 `cli_workbench_native_manifest_candidates_admission` 使用隔离主机和临时可执行文件。八个公共 ID 在 ACP 扩展目录有 NativeCli 标记，但均缺标准目录授权。预期列表隐藏、实例不可选，带或不带首条提示均返回 422。该测试待统一执行，仅覆盖准入。八项均未接入原生状态分派，缺授权和连续样本，未运行 `cli_workbench_activity_manifest_candidates_live_turns`。

## amp-acp

- 入口依据　公共 ID `amp`。配方 `agents_vendor.rs` 的 `amp` 独立于 `amp_acp.rs` 的无参数 `amp-acp`。见 `platform-conditions.md`，受管 ThreadWorker 和独立登录分开。清单别名 `amp-local`。
- 版本与平台　macOS ARM 归档候选 `0.0.1796918443-g16645f`，ACP 0.12.0 搭配引擎 `0.0.1778732631-gc5875c`。清单 `amp.toml` 2026.07.09.1。
- 工作信号　OSC 标题以盲文字符和空格开头，底部 5 行找 `╰`、活动符号、thinking / streaming / running tools / waiting 和横线。
- 交互与结束　标题 `Plugin confirmation needed` 或工具审批选项提示等待。恢复普通 ` - amp - ` 标题且动态前缀与确认提示消失是空闲线索。
- 反例　历史命令确认、静态盲文和单独的 waiting 都不足以判为审批。
- 协议证据　[acp.md](acp.md) 外部组 `amp-acp`（Unix），L 禁用，S 按平台判定。双审批后完成、拒绝取消、断流及等待中退出均待回归，产品实机未测。
- 终端结论　原生准入受限。尚缺证据。补独立 `amp` 进入交互的参数、插件确认前后标题与输入区同步变化，另核原生准入。

## copilot

- 入口依据　`copilot_cursor.rs` 的 `copilot` 有交互命令 `/login`、`/model`（`codex-adapters.md`）。`copilot.rs` 要求 `--acp --stdio`，可追加限定工具过滤参数。清单别名 `github-copilot`、`ghcs`。
- 版本与平台　macOS npm `@github/copilot` 最低主版本 1，ACP 1.0.105。清单 `github-copilot.toml` 2026.08.29.1。
- 工作信号　底部 6 行的 `◎ Waiting for background agents` 或当前取消、打断操作提示。
- 交互与结束　Esc 取消与 Enter 选择、确认或提交同屏时优先考虑选择框。无独立结束规则。
- 反例　选择框也有 Esc，后台等待文案不表示在等用户。
- 协议证据　[acp.md](acp.md) 外部组 `copilot`（Unix），L 可用，S 按平台判定。双审批后完成、拒绝取消、断流及等待中退出均待回归，产品实机未测。
- 终端结论　原生准入受限。有证据的交互模式。补后台任务收尾、选择后继续及重新可输入的连续帧。

## cursor

- 入口依据　`copilot_cursor.rs` 安装独立 `cursor-agent`，`vendor-accounts.md` 记录主命令 `agent` 与该别名。排除 IDE 的 `cursor`，不能凭通用名 agent 归属。驱动 `cursor.rs` 限定 `cursor-agent acp`。
- 版本与平台　macOS ARM 配方 `2026.12.10-bbb5732`，ACP `2026.11.11-b912975`。清单 `cursor.toml` 2026.08.03.1。
- 工作信号　底部 6 行 `ctrl+c to stop`，5 行内非零后台任务数，或 8 行内六边形或盲文配进行时动词。
- 交互与结束　底部 8 行写入问题、Proceed (y) 与拒绝选项组合，另有运行一次与跳过菜单。无完成标志。
- 反例　常驻 Run Everything 模式、孤立六边形与历史 Run 文本。
- 协议证据　[acp.md](acp.md) 外部组 `cursor`（Unix），L 可用，S 按平台判定。双审批后完成、拒绝取消、断流及等待中退出均待回归，产品实机未测。
- 终端结论　原生准入受限。有证据的交互模式。补独立命令身份、写入拒绝、后台任务结束和前台输入恢复的顺序。

## droid

- 入口依据　`copilot_cursor.rs` 安装 `droid`，直接启动及 `/model` 见 `vendor-accounts.md`。`droid.rs` 的 `exec --output-format acp` 走协议。
- 版本与平台　macOS npm `@factory/cli` 最低主版本 1，ACP 独立包 `factory-droid` 1.9.0。清单 `droid.toml` 2026.06.10.1。
- 工作信号　行首盲文动画配 `esc to stop`。
- 交互与结束　方向键导航、Enter 选择、Esc 取消配选中 Yes/No，另有底部 8 行紧凑菜单。未给出恢复输入标志。
- 反例　普通模型菜单也可导航，旧停止提示可能留在输出区。
- 协议证据　[acp.md](acp.md) 外部组 `droid`（Unix），L 可用，S 按平台判定。双审批后完成、拒绝取消、断流及等待中退出均待回归，产品实机未测。
- 终端结论　原生准入受限。有证据的交互模式。补 npm 实际发行版本、执行许可与模型选择对照、取消后退回输入的帧。

## kilocode

- 入口依据　`agents_vendor.rs` 安装 `kilo`。`codex-adapters.md` 记录双入口及交互 `/connect`、`/models`。注册本地 `kilocode acp`，后备 `npx -y @kilocode/cli acp`，`kilocode.rs` 也接受 `acp --pure`。清单标签 `kilo-code`、`kilo code`、`herdr:kilo`。
- 版本与平台　macOS npm `@kilocode/cli` 最低主版本 7，ACP 7.8.18。清单 `kilo.toml` 2026.06.10.1。
- 工作信号　当前操作区 `esc interrupt`。
- 交互与结束　`△ Permission required` 或 Esc 关闭、Enter 确认或提交、方向选择或切页组合。无独立空闲标志。
- 反例　OpenCode 同形权限框和引用的三角图标都不证明 Kilo 身份。
- 协议证据　[acp.md](acp.md) 外部组 `kilocode`（Unix），L 可用，S 按平台判定。双审批后完成、拒绝取消、断流及等待中退出均待回归，产品实机未测。
- 终端结论　原生准入受限。有证据的交互模式。按 Kilo 启动身份独立采集授权、拒绝、继续与输入恢复，加入 OpenCode 对照帧。

## kiro

- 入口依据　`copilot_cursor.rs` 安装 `kiro-cli`，终端 `kiro-cli chat` 可选模型（`vendor-accounts.md`）。`kiro.rs` 只接受 `kiro-cli acp`。注册别名 `kiro-cli-chat` 不证明存在同名程序。
- 版本与平台　macOS 通用归档 3.10.1 / 3.10.0，ACP 3.0.0。清单 `kiro.toml` 2026.09.19.1。
- 工作信号　底部 4 行同时出现 Kiro is working、type to steer、Ctrl+S to queue。另看旋转符号加 `Kiro:` 标题和 OSC 进度 `4;3`。
- 交互与结束　底部 8 行 Allow/Deny 加末尾导航栏，或问答导航、提交和取消。底部 4 行重新出现以 `>` 或 `›` 开头的 Ask a question or describe a task 是空闲候选。
- 反例　旧审批残留在新输入框上方，静态标题或排队提示不能独立定态。
- 协议证据　[acp.md](acp.md) 外部组 `kiro`（Unix），L 可用，S 按平台判定。双审批后完成、拒绝取消、断流及等待中退出均待回归，产品实机未测。
- 终端结论　原生准入受限。有证据的交互模式。补 chat 的改单、问答、排队与输入重绘，区分进度清除和实际结束。

## qoder

- 入口依据　`agents_editor.rs` 安装分派器 `qoder`，固定包另有 `qodercli`，交互 `/login`、`/model` 见 `vendor-accounts.md`。`qoder.rs` 要求 `--acp`，注册选择 `qodercli` 或 npx 的 `@qoder-ai/qodercli@latest`。清单另列 `qoderclicn`、`qodercn`。
- 版本与平台　macOS 配方限 ARM，npm `@qoder-ai/qodercli` 最低主版本 0，ACP 1.1.88。清单 `qodercli.toml` 2026.06.10.1。
- 工作信号　`(esc to cancel,` 或行首盲文配文字，清单未限定底部行数。
- 交互与结束　确认文案配允许或拒绝选项，另有 Asking user、答复复核、Shell awaiting input。无明确结束规则。
- 反例　工具输出复述 Permission required 或打印盲文列表。
- 协议证据　[acp.md](acp.md) 外部组 `qoder`（Unix），L 可用，S 按平台判定。双审批后完成、拒绝取消、断流及等待中退出均待回归，产品实机未测。
- 终端结论　原生准入受限。有证据的交互模式。补分派后的真实进程、问答与 Shell 输入框的边界、提交后继续和输入恢复。

## qwen

- 入口依据　`agents_editor.rs` 安装 `qwen`，交互 `/auth`、`/model` 见 `codex-adapters.md`。本地候选 `qwen`、`qwen-code` 和 npx 后备默认带 `--acp --experimental-skills`。`qwen.rs` 也识别单独 `--acp` 及技能参数后带 `--approval-mode yolo` 的组合。清单另有标签 `qwen code`。
- 版本与平台　macOS npm `@qwen-code/qwen-code` 最低主版本 0，ACP 0.26.7。清单 `qwen.toml` 2026.08.14.1。
- 工作信号　启用状态标题时前缀 `◐`，底部 8 行计时加 Esc 取消，窄屏可独占一行。OSC 9;4 工具进度仅供补充。
- 交互与结束　标题前缀 `✳`，底部 20 行确认动画和本地化等待文案、工具选择或编号问答。目录信任框须同时出现 Do you trust this folder?、Trust folder ( 和 Don't trust (Esc)，需与轮次内工具确认分开采样。底部 30 行输入框须结合工作和等待信号退场判断。
- 反例　回复中输入框仍在，工具进度停止也可继续生成。正文中的静态星号无效。
- 协议证据　[acp.md](acp.md) 外部组 `qwen`（Unix），L 可用，S 按平台判定。双审批后完成、拒绝取消、断流及等待中退出均待回归，产品实机未测。
- 终端结论　原生准入受限。有证据的交互模式。补首次目录信任与已信任目录、标题开关、中文窄屏换行、工具结束后继续生成与下一轮可输入的对照。
