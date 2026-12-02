# 任务 7｜amp-acp Linux 深度接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：未开始

目的：打通 `amp-acp` 的 Linux 正式安装、会话、适用模型来源及工具链路。

来源：内置 key `amp-acp`，历史受审版本 `0.12.0 (Amp 0.0.1778732631-gc5875c; reviewed local ThreadWorker)`，对照 `docs/dev/acp/mcp-acceptance/amp-acp.md`。

会话范围：只处理该适配器的发行物、配置与 Linux 行为。公共接线使用批次 1 的入口。

## 文件

- 实现与定位文件为 `crates/libs/llm-runtime/src/acp/model_source/drivers/amp_acp.rs`、`crates/libs/llm-runtime/src/acp/skill_mounts/amp_acp.rs`、任务 2 预接的 `crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/amp_acp.rs`（需变更安装行为时）。
- 复用 `patches/acp-model-source/amp-acp/` 和 `scripts/acp_skill_coexistence/amp_acp.py`。修改适配器专属补丁与测试。
- 新建 `scripts/acp_skill_coexistence/amp_acp_linux_acceptance.py` 与 `docs/dev/acp/mcp-acceptance/linux/amp-acp.md`。修改 Rust 行为时在对应 driver 下独立声明同目录 `amp_acp_linux_tests.rs`。

## 实施重点

1. 沿 `linux-runtime.json` 与 `install_linux.py` 核验适配器、Amp 引擎、本地 ThreadWorker 和控制桥。
2. 证明客户端模型长线程继续、私有凭据和进程回收；对原生模型保留明确拒绝及协议证据。
3. 用批次 1 的入口连接供应商实现，使安装或发现、正式网关创建会话和能力查询选择同一受审入口。贴合公共验收覆盖模型、流式续轮、恢复与取消、适用挂载和权限。逐架构缺证的组合明确拒绝，记录具体缺口。

## 测试计划

- 用下方单 key 验收先定位缺失阶段并复跑。修改驱动时先新增 `acp_linux_amp_acp_` 用例，失败及通过运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_amp_acp_`。若变化在供应商补丁或配置，用真实进程及本任务专属断言比较修改前后。已有行为直接复验。
- 两种目标架构各执行一次，输出按架构归档。

  `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent amp-acp --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/amp-acp.json"'`

- 完成证据按架构和来源包含安装/发现、制品摘要、真实模型请求、多轮与恢复、工具批准与拒绝计数、子进程清理及明确不支持项。回环只替代模型上游和 MCP 服务。单列登录或授权验收结果。
