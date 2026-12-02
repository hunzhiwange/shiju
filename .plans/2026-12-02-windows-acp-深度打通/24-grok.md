# 任务 24 · Grok Build · `grok` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `grok` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 1.0.77；另审 1.0.24。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/grok.json`。
- 新建本适配器的探针 `scripts/acp_windows/grok.py` 与脱敏回执 `docs/dev/acp/windows/grok.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/grok.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/grok.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_grok.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/grok/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["-y", "@xai-official/grok@1.0.77", "agent", "stdio"]`。Windows 私有状态 ACL 为历史显式门禁，回环驱动直出依赖 Python。

- 仓库对照 [ grok.md ](../../docs/dev/acp/mcp-acceptance/grok.md)。
- 仓库对照 [ grok.md ](../../docs/dev/acp/skill-coexistence/grok.md)。
- 仓库对照 [ grok.py ](../../scripts/acp_skill_coexistence/grok.py)。

## 测试计划

- 在 `scripts/acp_windows/grok.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent grok --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_grok_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 套用共享 Windows 私有状态验证，跑已受审 Grok 1.0.77 的原生 search_tool/use_tool 和可用的私有直出。对照有无 Python 及传输名单，验证失败清晰、模型请求和最终 ID 无回退。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 执行记录

- 已静态核对官方 1.0.77 与 1.0.24 双架构 PE、npm 完整性及 Darwin 对照。1.0.77 的固定摘要沿用此前静态审查结果。
- 复查发现共享提交 `cdbd137ec0` 已接通直接 PE 安装。已接入两个架构的 Grok 固定安装合约，编写冷装、发现、幂等、篡改拒绝和原版版本/握手探针。探针和测试均未运行。
- 剩余实施断点是共享配置只给 GLM 构造 Windows 私有 DACL。Grok 持久状态和投影依赖 Unix 文件安全与锁，受管直出和技能接线仍需任务 53 补等效边界。两种模型来源保持关闭，详见 [持久回执](../../docs/dev/acp/windows/grok.md)。Cargo、单元测试、打包和原生验收均未运行。
- 2026-12-03 按 `do-task-plans-speed` 接续复查：当前共享 `profile.rs` 仍仅允许 GLM Windows 启动目录，持久状态仍仅 Unix；`windows_private_dir` 已提供共享安全原语，但不等于 Grok 投影和撤权锁已接通。按公共文件归属保留这些门禁，不能把本项标记为实施齐备。
- 已实际补入 Grok 原版入口执行前的 Windows Authenticode 校验：系统 PowerShell、固定发布者、有效信任状态和时间戳证书，检查器由 Job 回收。新增双架构正例、特殊路径、各类签名拒绝、执行/回收失败及失败不启动 Grok 的单元测试，均未运行。仅做本任务差异检查，不运行 Cargo、单元测试、打包或实机验收。
- 已尝试路径评估：独立 PE 安装保留；绕过 Python 会丢失私有工具直出投影；PATH Python 没有受审身份；WSL/仿真不能代替原生架构。首个断点仍是共享启动目录白名单。所需输入是共享集成项交付 Grok 启动/持久私有状态、受审 Windows Python 绝对入口及投影锁/撤权等效边界；不需要新增账号授权便可实施这些共享代码。双架构实机和供应商授权仅阻断之后的原生验收。
