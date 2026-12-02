# 任务 12 · omp · `omp` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `未开始`
- 目的 完成 `omp` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 18.22.0。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/omp.json`。
- 新建本适配器的探针 `scripts/acp_windows/omp.py` 与脱敏回执 `docs/dev/acp/windows/omp.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/omp.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/omp.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/omp.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_omp.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/omp/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["-y", "@oh-my-pi/pi-coding-agent@18.22.0", "acp"]`。Bun 入口和 stdio 子进程隔离是主要断点，已审模式支持同模型端口 HTTP 转接。

- 仓库对照 [ omp.md ](../../docs/dev/acp/mcp-acceptance/omp.md)。
- 仓库对照 [ omp.md ](../../docs/dev/acp/skill-coexistence/omp.md)。
- 仓库对照 [ omp.py ](../../scripts/acp_skill_coexistence/omp.py)。

## 测试计划

- 在 `scripts/acp_windows/omp.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent omp --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_omp_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 核实固定 Bun 与入口架构，复用批准绑定的 HTTP 转接，验证 read/write/edit 范围、MCP 同轮和拒绝后零调用。测带 Windows 路径的文件回调、取消、回读模型和扩展未被意外加载。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。
