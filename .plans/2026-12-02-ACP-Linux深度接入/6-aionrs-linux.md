# 任务 6｜aionrs Linux 深度接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：已阻塞

已实现桥接 `--version`、网关发现探针、Linux MCP 调用 ID 批准绑定、候选制品回执的架构和补丁摘要校验，并补齐相应单元测试。任务 2、3 新增的独立安装、模型和挂载入口保持拒绝缺证能力。

实施缺口在于生产启动边界。aionrs 引擎和 MCP 子进程仍依赖 `sandbox-exec`。现有 Bubblewrap 只提供 Unix 套接字和空只读工作区，无法满足当前回环 HTTP 及引擎工作区、私有可写状态、只读技能视图和 MCP 独立只读进程的要求。需接通满足上述约束的 Linux 启动器和私有中继，再启用补丁并将受控制品接入安装。

运行证据仍缺 Linux GNU `x86_64`、`aarch64` 制品及网关全链路取证、供应商授权和实际模型验证。按快速实施要求，本轮跳过 Cargo、所有测试运行和实机验证。详见 [Linux 验收记录](../../docs/dev/acp/mcp-acceptance/linux/aionrs.md)。

目的：打通 `aionrs` 的 Linux 正式安装、会话、适用模型来源及工具链路。

来源：内置 key `aionrs`，历史受审版本 `0.2.11`，对照 `docs/dev/acp/mcp-acceptance/aionrs.md`。

会话范围：只处理该适配器的发行物、配置与 Linux 行为。公共接线使用批次 1 的入口。

## 文件

- 实现与定位文件为 `crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs`、`crates/libs/llm-runtime/src/acp/skill_mounts/aionrs.rs`、任务 2 预接的 `crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/aionrs.rs`（需变更安装行为时）。
- 复用 `patches/acp-model-source/aionrs/` 和 `scripts/acp_skill_coexistence/aionrs.py`。修改适配器专属补丁与测试。
- 配套二进制文件为 `crates/vw-acp/src/bin/aionrs_acp.rs`。
- 新建 `scripts/acp_skill_coexistence/aionrs_linux_acceptance.py` 与 `docs/dev/acp/mcp-acceptance/linux/aionrs.md`。修改 Rust 行为时在对应 driver 下独立声明同目录 `aionrs_linux_tests.rs`。

## 实施重点

1. 核对仓库的 aionrs-acp 配套二进制与原生引擎身份，复用 `linux-mcp-call-id.patch` 和只读技能补丁。
2. 验证网关发现、技能只读、MCP 获批准后同 ID 续轮。任务 47 负责验证 DEB/RPM 实际分发该入口。
3. 用批次 1 的入口连接供应商实现，使安装或发现、正式网关创建会话和能力查询选择同一受审入口。贴合公共验收覆盖模型、流式续轮、恢复与取消、适用挂载和权限。逐架构缺证的组合明确拒绝，记录具体缺口。

## 测试计划

- 用下方单 key 验收先定位缺失阶段并复跑。修改驱动时先新增 `acp_linux_aionrs_` 用例，失败及通过运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_aionrs_`。若变化在供应商补丁或配置，用真实进程及本任务专属断言比较修改前后。已有行为直接复验。
- 两种目标架构各执行一次，输出按架构归档。

  `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent aionrs --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/aionrs.json"'`

- 完成证据按架构和来源包含安装/发现、制品摘要、真实模型请求、多轮与恢复、工具批准与拒绝计数、子进程清理及明确不支持项。回环只替代模型上游和 MCP 服务。单列登录或授权验收结果。
