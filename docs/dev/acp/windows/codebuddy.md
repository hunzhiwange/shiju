# CodeBuddy 2.179.3 Windows 候选回执

| Windows 原生架构 | 固定 npm 候选 | 当前网关状态 |
| --- | --- | --- |
| x64 | CodeBuddy、同架构 ConPTY 与 Job Object、ripgrep 和供应商沙箱 | 托管安装与两个模型来源均待接线 |
| ARM64 | 同一 CodeBuddy 包及原生 ConPTY 与 Job Object。包内 ripgrep 只有 x64，依赖表未声明 ARM64 Windows 沙箱 | 托管安装与两个模型来源均待接线。原生受限执行和搜索缺等效制品或证据 |

候选来自 [固定版本 npm 元数据](https://registry.npmjs.org/@tencent-ai%2fcodebuddy-code/2.179.3)。只读下载时核对了 npm SHA-512，计算了归档和选定成员的 SHA-256，并读取 PE Machine 字段。合约保存 URL、摘要、许可字段和架构，未安装或重新分发供应商包。CodeBuddy 的包元数据将许可指向 README，沙箱包标为 `UNLICENSED`。供应商安装指南的独立 Windows 二进制清单只列 x64。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/codebuddy.json) · [供应商安装指南](https://www.codebuddy.ai/docs/cli/installation)

固定入口为 `node.exe <受管包>/bin/codebuddy --acp`。原版 launcher 根据 `--acp` 选择 `dist/codebuddy-headless.js`，三份 bundle 和现有补丁输入与仓库固定版本一致。Windows 包内加载按架构区分的 Job Object 和重建的 ConPTY 绑定。补丁输入固定 LF，确保 Windows 检出后仍可按字节核对。技能挂载驱动拒绝 Windows 环境变量的大小写别名，以保护请求的技能根和 headless bundle 选择。 [macOS 历史基线](../mcp-acceptance/codebuddy.md) · [现有补丁](../../../../patches/acp-model-source/codebuddy/patch.json)

## 任务 53 共享接线

- **首个静态断点**。复查任务 53 的共享改动 `f1695da496` 和后续单文件安装 `cdbd137ec0`。网关已有预构建 PE、standalone ZIP 和单文件 PE 路径，`GlmCompat` 仍绑定 GLM，CodeBuddy 的 Node 入口仍无生产接线。`Pending` 拒绝安装且不发现命令。探针核对精确安装原因、安装拒绝、空默认入口、未安装状态、两个模型来源的广告与选择拒绝，以及版本和平台元数据未发布，再以 `codebuddy_reviewed_windows_npm_runtime_unavailable` 结束。
- **最小接线**。为受审 Windows npm 制品增加共享安装、发现和重验分支。固定 Node 路径与原生 PE 架构，固定私有 npm 树、完整依赖图、已安装文件及补丁后摘要。正式启动核对 Node、JS launcher 和逐项参数，拒绝重解析点或替换。以真实安装与启动复验后，按已验证的架构和能力开启 CodeBuddy 的网关模型与技能门控。当前 Rust 技能公共门控对 Windows 拒绝请求级选中目录。x64 沙箱及 ARM64 的等效搜索、沙箱和权限语义分别取证。
- **Shell 回调**。现有 macOS/Linux patch 把 ACP `terminal/create` 的 Shell 调用包成 `/bin/sh -c`。Windows 若直接应用会继续请求 Unix 路径。复验原版 Windows 请求形状后为 Windows 固定补丁选择受审的原生 Git Bash 路径，并按 argv 传递 POSIX 脚本文本。继续由宿主 `terminal/create` 核对 cwd、审批及 Job Object 清理，覆盖中文路径和参数引用。当前补丁只作为对照输入。
- **会话与工具**。先对照原版和固定入口的 `initialize`、登录、`session/new`、`load`、同 ID 续轮、取消和网关重启恢复，再证明私有模型和技能配置隔离。保持默认延迟工具加载，以完整 MCP 服务和工具名核对 `ToolSearch` 到 `DeferExecuteTool`，比对来源、选中与撤除、工具结果的原调用 ID 和显式拒绝后的零调用。任务 6 的探针仅观测一般 ACP 模型续轮，CodeBuddy 需要适配 OpenAI 续轮的 `tool_call_id` 和延迟工具分派。分开记录回环、真实模型及终态后的子进程回收。

## 回归入口

在两种原生标准用户 Windows 环境分别执行。若准备了合约中的 npm 归档，可选用 `SHIJU_ACP_WINDOWS_CODEBUDDY_ARCHIVES` 指向归档所在绝对路径，补充候选归档、成员和 PE 架构对照。

同时将 `SHIJU_ACP_WINDOWS_CODEBUDDY_STOCK_NODE` 指向受信的同架构 `node.exe` 绝对路径，可在私有目录展开已验摘要的候选归档。探针在含中文与空格的工作目录记录原版 `--version` 的架构、摘要、退出和进程清理，再通过私有网关诊断发送 `<launcher> --acp` 并记录握手状态。只展开已固定的包，完整传递依赖图仍待生产安装接线。握手证据限诊断路径，Shell 中文工作目录、会话、登录及工具调用仍需正式链路取证。

```powershell
py -3 scripts/verify_acp_windows.py --agent codebuddy --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_codebuddy_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_codebuddy_
```

本轮只复查共享入口并补写原版探针和单元测试。Cargo、单元测试、打包、原生网关与供应商账号验收均未运行。运行用例数、终态和进程回收观测均待统一回归。

## 快速接续：固定补丁输出字节

复查当前共享安装器仍只接受 ZIP/PE 的独立 EXE，Node/npm 生产入口缺口未解除。本轮独立修复补丁器在 Windows 下使用默认编码及换行转换的问题：manifest 和 package.json 显式按 UTF-8 解码，三个 bundle 的补丁结果以 UTF-8 字节写入，避免 LF 被改为 CRLF。原版校验及所有 bundle 的预检顺序保留，双架构候选同步固定新版补丁器摘要。该修复不改变 Shell 补丁或开启 Windows 能力。

新增 `scripts/tests/test_codebuddy_patch.py`，覆盖中文与 LF 精确输出、禁止默认文本 IO、后续 bundle 的摘要/上下文失败时不修改先前 bundle，以及包身份不匹配拒绝。回归命令：`py -3 -m unittest discover -s scripts/tests -p test_codebuddy_patch.py`。本轮依快速执行约定未运行测试、Cargo、打包或实机验收；执行数为 0，任务仍受上述生产入口及 ARM64 能力证据阻塞。
