# 任务 15｜corust-agent Linux 深度接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：未开始

目的：打通 `corust-agent` 的 Linux 正式安装、会话、适用模型来源及工具链路。

来源：内置 key `corust-agent`，历史受审版本 `0.6.0`，对照 `docs/dev/acp/mcp-acceptance/corust-agent.md`。

会话范围：只处理该适配器的发行物、配置与 Linux 行为。公共接线使用批次 1 的入口。

## 文件

- 实现与定位文件为 `crates/libs/llm-runtime/src/acp/model_source/drivers/corust.rs`、`crates/libs/llm-runtime/src/acp/skill_mounts/corust_agent.rs`、任务 2 预接的 `crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/corust_agent.rs`（需变更安装行为时）。
- 复用 `patches/acp-model-source/corust-agent/` 和 `scripts/acp_skill_coexistence/corust_agent.py`。修改适配器专属补丁与测试。
- 新建 `scripts/acp_skill_coexistence/corust_agent_linux_acceptance.py` 与 `docs/dev/acp/mcp-acceptance/linux/corust-agent.md`。修改 Rust 行为时在对应 driver 下独立声明同目录 `corust_linux_tests.rs`。

## 实施重点

1. 从 `linux-x64.json` 和固定安装器复验 x86_64。ARM64 独立核查可审官方制品或可复现构建。
2. 验证原生入口、私有模型、工具边界和恢复。ARM64 无制品时保留该架构具体阻塞，不从 x86_64 外推。
3. 用批次 1 的入口连接供应商实现，使安装或发现、正式网关创建会话和能力查询选择同一受审入口。贴合公共验收覆盖模型、流式续轮、恢复与取消、适用挂载和权限。逐架构缺证的组合明确拒绝，记录具体缺口。

## 测试计划

- 用下方单 key 验收先定位缺失阶段并复跑。修改驱动时先新增 `acp_linux_corust_agent_` 用例，失败及通过运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_corust_agent_`。若变化在供应商补丁或配置，用真实进程及本任务专属断言比较修改前后。已有行为直接复验。
- 两种目标架构各执行一次，输出按架构归档。

  `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent corust-agent --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/corust-agent.json"'`

- 完成证据按架构和来源包含安装/发现、制品摘要、真实模型请求、多轮与恢复、工具批准与拒绝计数、子进程清理及明确不支持项。回环只替代模型上游和 MCP 服务。单列登录或授权验收结果。
