# 任务 30 · Claude Code · `claude` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `claude` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.26.0 / SDK 0.2.96 / Code 2.1.96；原生 Messages 另审 0.31.0。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/claude.json`。
- 新建本适配器的探针 `scripts/acp_windows/claude.py` 与脱敏回执 `docs/dev/acp/windows/claude.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/claude.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/claude.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/claude/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["-y", "@agentclientprotocol/claude-agent-acp@^0.26.0"]`。SDK、适配器与引擎各有版本，Windows 需验证受审链、原生 Messages 与兼容路由。

- 仓库对照 [ claude.md ](../../docs/dev/acp/mcp-acceptance/claude.md)。
- 仓库对照 [ claude.md ](../../docs/dev/acp/skill-coexistence/claude.md)。
- 仓库对照 [ claude.py ](../../scripts/acp_skill_coexistence/claude.py)。

## 测试计划

- 在 `scripts/acp_windows/claude.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent claude --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_claude_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 核对三层版本及 Windows 启动所需依赖，分别验证 0.26.0 已审兼容与 0.31.0 原生 Messages 的目标路径。测试同一 ID 上的工具续轮、用户/项目权限、私有 HOME 和登录失效；旧上下文 422 路径有负向回执。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 快速执行回执

双架构候选制品摘要、生产拒绝探针及独立测试已编写。首个实施断点是冻结的 Windows 共享安装器只支持原生 EXE 入口的 ZIP，Claude 两版适配器都经 Node 运行 npm 包中的 JavaScript。共享接线最小修复和定向复验缺口见 [Claude Windows 回执](../../docs/dev/acp/windows/claude.md)，交任务 53。Cargo、单元测试及 Windows 实机均未运行。

### 共享接线复核

`cdbd137ec0` 已加入单文件原生 PE 安装，`f1695da496` 已加入 stdio 夹具及 Windows 身份发布门禁。Claude 的 PE 仅是 0.31.0 SDK 引擎，两个 ACP 入口均为 npm 包内的 JavaScript。生产仍缺受审 Node 多包入口和完整依赖锁，Windows 私有模型状态未开放给 Claude。已补写两版原始引擎的私有 Job 版本探针及网关身份拒绝断言。任务保持 `已阻塞`，具体接线缺口和验证入口见 [Claude Windows 回执](../../docs/dev/acp/windows/claude.md)。运行验证待统一执行。

### 2026-12-03 快速接续

使用 `do-task-plans-speed` 静态复查共享工作区；未运行 Cargo、单元测试、打包或实机。补齐本 key 归档包身份、关键文件摘要和 Windows 路径布局核验，生成全部普通文件摘要及运行依赖声明回执，并编写对应独立正反单测。依赖声明明确不构成完整锁，生产门禁不变。

首个实施断点仍在任务 53 所属冻结共享文件：`NativeArtifact` 与安装器只支持原生 EXE，不能将 SDK 的 `claude.exe` 当作 ACP 入口。可行替代已推进为固定 npm 源包的逐文件/依赖声明审计；GLM 专用入口及直接 PE 均不满足 Claude 身份合约。所需前序输入为受审 Node 多包安装/发现/启动合约和完整依赖锁，再处理私有状态、企业策略与技能。真实实施仍受阻，保留本卡 `已阻塞`；统一回归命令见持久回执，不声称实现齐备或通过。
