# 任务 21 · Amp · `amp-acp` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `未开始`
- 目的 完成 `amp-acp` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.12.0 / Amp 0.0.1778732631-gc5875c。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/amp-acp.json`。
- 新建本适配器的探针 `scripts/acp_windows/amp_acp.py` 与脱敏回执 `docs/dev/acp/windows/amp-acp.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/amp_acp.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/amp_acp.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_amp_acp.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/amp-acp/`。

## 上下文

当前注册命令 `amp-acp`，默认参数 `&[]`。受管链包含 npm 双包、私有 ThreadWorker 与启动期绑定，原包可能拒非空 new/load。

- 仓库对照 [ amp-acp.md ](../../docs/dev/acp/mcp-acceptance/amp-acp.md)。
- 仓库对照 [ amp-acp.md ](../../docs/dev/acp/skill-coexistence/amp-acp.md)。
- 仓库对照 [ amp_acp.py ](../../scripts/acp_skill_coexistence/amp_acp.py)。

## 测试计划

- 在 `scripts/acp_windows/amp_acp.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent amp-acp --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_amp_acp_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 双版本锁及摘要核查，验证 Worker 的 Windows argv、会话隔离、历史压缩重开和原生读+MCP 的同 ID 回传。覆盖带挂载的 load、逐次批准和保留既有临时数据访问范围。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。
