# 任务 8｜auggie Linux 深度接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：已阻塞

已接入单 key Linux 验收驱动。它检查正式安装与受管来源的拒绝、原生来源选择，并暂存 SHA-512 固定的供应商归档。通过正式网关核对原始 ACP 入口与固定参数后，探针执行独立原生握手。候选 v2 与 Linux MCP 补丁在私有目录顺序暂存，保留各自输入摘要与唯一锚点校验。已编写 Python 归档、补丁和网关拒绝单测及 Rust 门控单测。

实施缺口：批次 1 已提供独立安装、模型和挂载槽位。正式安装缺带 `node-pty` 的双架构完整制品布局，或经审查的无 PTY 原生 ACP 合同。受限入口仍依赖仅适用于 Darwin 的 `sandbox-exec`，Linux 驱动槽位缺能够约束文件、子进程与中继网络的 Auggie 启动实现。挂载槽位在此之前保留拒绝，候选 MCP 调用 ID 尚无可用的 Linux 网关审批消费者。

运行证据缺口：两种 Linux GNU 架构的原生发现和握手、制品重试、远程索引隔离、流式续轮、取消恢复及审批计数均待回归。原生供应商登录和模型请求另需账号与授权。

本轮按快速实施约束未运行 Cargo、单元测试或实机探针。后续命令及逐架构证据缺口见 [Linux 验收记录](../../docs/dev/acp/mcp-acceptance/linux/auggie.md)。

目的：打通 `auggie` 的 Linux 正式安装、会话、适用模型来源及工具链路。

来源：内置 key `auggie`，历史受审版本 `0.37.1`，对照 `docs/dev/acp/mcp-acceptance/auggie.md`。

会话范围：只处理该适配器的发行物、配置与 Linux 行为。公共接线使用批次 1 的入口。

## 文件

- 实现与定位文件为 `crates/libs/llm-runtime/src/acp/model_source/drivers/auggie.rs`、`crates/libs/llm-runtime/src/acp/skill_mounts/auggie.rs`、任务 2 预接的 `crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/auggie.rs`（需变更安装行为时）。
- 复用 `patches/acp-model-source/auggie/` 和 `scripts/acp_skill_coexistence/auggie.py`。修改适配器专属补丁与测试。
- 新建 `scripts/acp_skill_coexistence/auggie_linux_acceptance.py` 与 `docs/dev/acp/mcp-acceptance/linux/auggie.md`。修改 Rust 行为时在对应 driver 下独立声明同目录 `auggie_linux_tests.rs`。

## 实施重点

1. 复用 `apply-linux.py` 和现探针，区分原生 ACP 与受管限制入口。
2. 验证选中和原生技能共存、远程索引隔离、工具续轮，以及受限入口与文件访问的最小权限。
3. 用批次 1 的入口连接供应商实现，使安装或发现、正式网关创建会话和能力查询选择同一受审入口。贴合公共验收覆盖模型、流式续轮、恢复与取消、适用挂载和权限。逐架构缺证的组合明确拒绝，记录具体缺口。

## 测试计划

- 用下方单 key 验收先定位缺失阶段并复跑。修改驱动时先新增 `acp_linux_auggie_` 用例，失败及通过运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_auggie_`。若变化在供应商补丁或配置，用真实进程及本任务专属断言比较修改前后。已有行为直接复验。
- 两种目标架构各执行一次，输出按架构归档。

  `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent auggie --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/auggie.json"'`

- 完成证据按架构和来源包含安装/发现、制品摘要、真实模型请求、多轮与恢复、工具批准与拒绝计数、子进程清理及明确不支持项。回环只替代模型上游和 MCP 服务。单列登录或授权验收结果。
