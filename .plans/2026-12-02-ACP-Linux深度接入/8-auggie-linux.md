# 任务 8｜auggie Linux 深度接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：已阻塞

已接入单 key Linux 验收驱动。它经正式网关查询安装能力、在隔离 npm 前缀安装并回读原生入口，核验固定版本和原始摘要，同时检查 `cli_local` 选择与 `session_model` 拒绝。Linux 候选补丁保留 v2 摘要门槛并按字节修改唯一锚点，已编写 Python 制品测试与 Rust 门控单测。

实施缺口：现有批次 1 分发未预接 Auggie 专用安装槽位，且正式 Linux 安装仍落到通用 npm 的 `@latest`。现有受限启动器使用 Darwin 的 `sandbox-exec`。两种 Linux GNU 架构均缺可由正式网关复用的固定补丁产物、受限宿主入口和审批消费证据。按文件归属保留共享安装、能力、挂载及宿主门控。需由共享入口归属任务提供 Auggie 专用接线和 Linux 隔离边界后，继续本项的正式受限会话、工具审批和回归。原生供应商登录及模型请求需另有账号与授权。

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
