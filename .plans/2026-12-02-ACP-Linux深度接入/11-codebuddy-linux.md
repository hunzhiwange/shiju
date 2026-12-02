# 任务 11｜codebuddy Linux 深度接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：已阻塞

已写入 CodeBuddy 专属固定安装、发现与启动校验，正式网关验收驱动及门控单元测试。当前任务 2 的 `linux_profiles.rs` 没有 CodeBuddy 槽位，且属于其他任务正在修改的共享入口。待任务 2 在该文件声明 `#[path = "codebuddy.rs"] mod codebuddy;` 并将 `"codebuddy"` 映射到 `codebuddy::PROFILE`。当前正式 installer 即使返回成功也未安装固定版本目录。

两种 Linux GNU 架构的 session_model、选中 Skill 与 MCP 保持生产拒绝。账号授权、原生计划确认和 MCP 实际审批证据仍缺。按快速技能，本轮未运行 Cargo、单元测试或实机验收。回归命令及缺口见 `docs/dev/acp/mcp-acceptance/linux/codebuddy.md`。

目的：打通 `codebuddy` 的 Linux 正式安装、会话、适用模型来源及工具链路。

来源：内置 key `codebuddy`，历史受审版本 `2.179.3`，对照 `docs/dev/acp/mcp-acceptance/codebuddy.md`。

会话范围：只处理该适配器的发行物、配置与 Linux 行为。公共接线使用批次 1 的入口。

## 文件

- 实现与定位文件为 `crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy.rs`、`crates/libs/llm-runtime/src/acp/skill_mounts/codebuddy.rs`、`crates/libs/acp-agent-registry/src/managed_runtime/codebuddy.rs`。
- 复用 `patches/acp-model-source/codebuddy/` 和 `scripts/acp_skill_coexistence/codebuddy.py`。修改适配器专属补丁与测试。
- 新建 `scripts/acp_skill_coexistence/codebuddy_linux_acceptance.py` 与 `docs/dev/acp/mcp-acceptance/linux/codebuddy.md`。修改 Rust 行为时在对应 driver 下独立声明同目录 `codebuddy_linux_tests.rs`。

## 实施重点

1. 复用 `linux-artifacts.json` 和 `codebuddy_linux.py` 的冷装发现，沿 codebuddy --acp。
2. 接入正式模型来源查询、模式回读和临时文件/MCP 工具审批。验证普通模式和计划确认分开。
3. 用批次 1 的入口连接供应商实现，使安装或发现、正式网关创建会话和能力查询选择同一受审入口。贴合公共验收覆盖模型、流式续轮、恢复与取消、适用挂载和权限。逐架构缺证的组合明确拒绝，记录具体缺口。

## 测试计划

- 用下方单 key 验收先定位缺失阶段并复跑。修改驱动时先新增 `acp_linux_codebuddy_` 用例，失败及通过运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_codebuddy_`。若变化在供应商补丁或配置，用真实进程及本任务专属断言比较修改前后。已有行为直接复验。
- 两种目标架构各执行一次，输出按架构归档。

  `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent codebuddy --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/codebuddy.json"'`

- 完成证据按架构和来源包含安装/发现、制品摘要、真实模型请求、多轮与恢复、工具批准与拒绝计数、子进程清理及明确不支持项。回环只替代模型上游和 MCP 服务。单列登录或授权验收结果。
