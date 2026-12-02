# macOS 数字员工模型连接

## 静态核对（2026-12-02）

源码基线为 `e7e550e8f9`。正式聊天入口 `POST /v1/chat/stream` 先检查本机请求与员工登录，再核对会话绑定账号。已认证请求的模型与推理强度由网关清除，员工分支固定走 `cli_local`。运行时跳过外部供应商连接，从授权会话构造 `shiju employee-acp` 的 stdio 启动。CLI 网关正常运行时使用自身可执行文件。Unix debug 的 Relax 分支另外要求 `~/.shiju-harness/bin/shiju`，本夹具覆盖直接启动的 CLI 网关。

[会话准入](../../../../../crates/libs/gateway-session/src/stream.rs) · [网关授权和启动上下文](../../../../../crates/vw-agent/src/gateway/api/handlers/session/stream.rs) · [运行时模型路由](../../../../../crates/libs/llm-runtime/src/stream.rs) · [ACP 请求](../../../../../crates/libs/llm-runtime/src/acp/request.rs) · [可执行文件解析](../../../../../crates/libs/acp-agent-registry/src/lib.rs)

`5fe52fb082^` 中的旧 ACP 连接拦截需要运行时携带供应商连接。该版本已将员工请求归入 `cli_local` 并空置连接，因此源码中的旧通用报错不能作为员工红灯。当前夹具在服务端已绑定的会话内选中真实网关登记的回环 API Key 连接，提交该模型与 `session_model`，预期员工回复正常且外部推理请求为零。回环允许模型型录发现，用于确认已选模型存在。ChatGPT 连接及外部供应商模型作为员工推理来源均属合同不适用。代码审阅未发现需要更改的 macOS 生产分支。

## 两种原生架构的取证状态

| 原生目标 | 所需制品与入口 | 员工账号回环 | 获授权真实账号 |
| --- | --- | --- | --- |
| `aarch64-apple-darwin` | Apple 芯片本机的 debug `bin/shiju`，启用 `employee-acp-test-support`；待登记版本、摘要和实际入口 | 待验 | 待验 |
| `x86_64-apple-darwin` | Intel 本机的 debug `bin/shiju`，启用 `employee-acp-test-support`；待登记版本、摘要和实际入口 | 待验 | 待验 |

本轮只编写夹具和用例。红灯、绿灯、Rust 主机核验和原生请求均未执行，暂无退出码、实际测试数或认证布尔值。回环用例预期同一会话返回流式消息并支持续轮、重启恢复和取消。错误账号、错误目标和撤权有独立拒绝断言，预期零新增员工推理提交。

## 统一回归入口

在两个实际架构各用 `rustc -vV` 核对 Rust host，并静态核对 `bin/shiju` 对应的 Mach-O 架构、版本和 SHA-256。使用独立无凭据目录。除 `bin/shiju` 外，在同一目录提供 `bin/employee-acp-runtime.json`，仅填入该次已审查制品的 `host`、`version`、`sha256`，其中 host 必须与本次原生目标一致。夹具会验证隔离副本的摘要。每个架构单独运行以下入口，预期各命中 1 项。

```bash
SHIJU_ACP_BOUND_RUNTIME_ROOT=/path/to/reviewed/runtime \
  python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent \
  --test model_connections_end_to_end \
  --features model-connection-test-support,employee-acp-test-support \
  acp_bound_macos_employee_acp -- --ignored --exact --nocapture
```

保留各次实际主机、源码版本、命令、退出码、测试数和脱敏回执。回环成功后应有 `protocol=employee_account`、认证布尔值、员工提交数和外部推理请求数。真实账号另走已授权的正式员工聊天，分别记录续轮和撤权结果。当前记录不支持发布原生能力结论。
