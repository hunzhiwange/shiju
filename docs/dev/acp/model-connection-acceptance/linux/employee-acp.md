# Linux 数字员工模型连接

## 静态核对（2026-12-02）

源码基线为 `39832f85c4`。正式入口 `POST /v1/chat/stream` 先验证本机来源与员工账号，再核对会话绑定。网关清除已认证员工请求的模型与推理强度，固定采用 `cli_local`。运行时从授权会话启动随包的 `shiju employee-acp`，采用 ACP stdio，员工产品服务负责选模。ChatGPT 连接和其他外部供应商连接作为员工推理来源均属合同不适用。

[员工授权入口](../../../../../crates/vw-agent/src/gateway/api/handlers/session/stream.rs) · [会话准入与选模](../../../../../crates/libs/gateway-session/src/stream.rs) · [运行时模型路由](../../../../../crates/libs/llm-runtime/src/stream.rs) · [员工 ACP 启动](../../../../../crates/libs/llm-runtime/src/acp/request.rs)

旧通用 ACP 拦截需要运行时携带已绑定的供应商连接。员工分支已归入 `cli_local`，运行时取空连接，旧报错只有通用路径的源码依据。静态核对未发现需要更改的 Linux 生产分支。

本卡沿用 Linux 深度接入任务 5 的正式网关及回环隔离。用例预期已认证的私有员工产生两轮流式回复，且保持同一会话。随后在网关登记并选中回环 API Key 连接，向同一会话提交该模型和 `session_model`，预期仍由员工产品服务回复，外部推理请求为零。回环允许读取模型型录。用例还断言错误账号、错误目标及产品撤权均被拒绝且无新增员工轮次提交。取消分支通过 Linux `/proc` 核对实际子进程入口、二进制身份及回收。

[Linux 深度接入验收](../../mcp-acceptance/linux/employee-acp.md) · [定向用例夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/employee-acp.json)

## 原生取证状态

| Linux GNU 目标 | 待核对制品 | 隔离回环 | 获授权真实账号 |
| --- | --- | --- | --- |
| `aarch64-unknown-linux-gnu` | ARM64 debug `bin/shiju`，启用 `employee-acp-test-support` | 待验 | 待验 |
| `x86_64-unknown-linux-gnu` | x86-64 debug `bin/shiju`，启用 `employee-acp-test-support` | 待验 | 待验 |

本轮未执行 Cargo、定向红灯和绿灯、Rust 主机核验、回环或真实账号验收。架构对应的制品版本、摘要、实际协议、认证布尔值、请求数、退出码与命中数均待取证。

## 统一回归入口

在两种原生 Linux GNU 宿主分别用 `rustc -vV` 核对 host，核对 `bin/shiju` 的 ELF 架构、版本和 SHA-256。使用独立无凭据的目录。除 `bin/shiju` 外，在该目录提供 `bin/employee-acp-runtime.json`，填入本次已审查制品的 `host`、`version` 和 `sha256`。用例会验证隔离副本的摘要。两个架构分别运行以下命令，预期各命中 1 项。

```bash
SHIJU_ACP_BOUND_RUNTIME_ROOT=/path/to/reviewed/runtime \
  python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent \
  --test model_connections_end_to_end \
  --features model-connection-test-support,employee-acp-test-support \
  acp_bound_linux_employee_acp -- --ignored --exact --nocapture
```

记录各次实际 host、源码版本、制品版本与摘要、命令、退出码和命中数。回环通过后记录 `protocol=employee_account`、脱敏认证布尔值、员工提交数及外部推理请求数。真实账号按 Linux 深度接入文档走获授权的正式员工入口，另记续轮及撤权回执。
