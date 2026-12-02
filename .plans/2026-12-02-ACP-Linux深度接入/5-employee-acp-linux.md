# 任务 5｜识矩数字员工 Linux 接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：未开始

目的：验证 Linux 生产网关拉起内置数字员工的账号绑定、生命周期与隔离。

来源：内置注册 key `employee-acp`、`employee_acp_executable` 与现有 CLI roundtrip。

会话范围：内置鉴权 ACP 的部署和端到端验证。

## 文件

- 修改 `crates/vw-agent/src/gateway/api/handlers/session/{employee_account.rs,employee_acp_tests.rs}`、`crates/vw-cli/tests/employee_acp_roundtrip.rs` 中实际缺口。如定位到共享可执行文件解析，交由任务 2 处理 `crates/libs/acp-agent-registry/src/lib.rs`。
- 新建 `scripts/acp_skill_coexistence/employee_acp_linux_acceptance.py` 与 `docs/dev/acp/mcp-acceptance/linux/employee-acp.md`。
- 阅读 `docs/shiju/数字员工-ACP-接入与验收.md` 和 `crates/libs/llm-runtime/src/acp/request.rs` 的 `employee_launch_config`。

## 步骤

1. 用正式账号路径核验 Linux 安装的 ShiJu 走绝对入口启动内置 ACP。验收两用户的私有/共享员工会话和重启后隔离。对供应商安装、模型、挂载、MCP 和命令覆盖核验内置合同的明确限制。
2. 复用回环产品服务验收流式两轮、缺凭据、错误用户及员工目标、恢复、断连重试、取消到达产品、撤销与拒绝。运行时仅使用临时账号或已授权账号。
3. 通过任务 1 的模块接口记录双架构正式网关结果。真实产品账号不可用时独立记录该缺口。

## 测试计划

- 在现有 roundtrip 添加 Linux 定向断言。失败与通过命令为 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-cli --features employee-acp-test-support --test employee_acp_roundtrip employee_acp_gateway_roundtrip -- --exact`。需实际运行 1 条测试。
- 双架构实机命令为 `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent employee-acp --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/employee-acp.json"'`。
- 证据包括身份重验、跨用户不可读取、产品确认停止、子进程回收、保留默认工具拒绝及双架构摘要。
