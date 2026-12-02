# Windows 数字员工模型连接

## 静态核对（2026-12-02）

源码基线为 `1947ca2288`。正式 `POST /v1/chat/stream` 检查本机回环来源、员工登录及会话的账号绑定。随后网关清除请求中的模型和推理强度，固定使用 `cli_local`。直接启动的 CLI 网关使用自身绝对路径启动 `shiju.exe employee-acp`，以 ACP stdio 访问由员工产品服务负责选模的专用账号路径。ChatGPT 连接及外部 Provider 模型作为员工推理来源均属合同不适用。Windows 本机 ChatGPT 登录的回执独立于员工账号路径。

[网关授权入口](../../../../../crates/vw-agent/src/gateway/api/handlers/session/stream.rs) · [会话准入与选模](../../../../../crates/libs/gateway-session/src/stream.rs) · [运行时路由](../../../../../crates/libs/llm-runtime/src/stream.rs) · [员工 ACP 启动](../../../../../crates/libs/llm-runtime/src/acp/request.rs)

旧通用拦截依赖运行时收到已绑定的供应商连接。`5fe52fb082^` 已对员工路径取空连接，因此旧通用报错未构成可复现的员工红灯。现有 Windows 回环缺少外部选模对照，本卡将它接入两种 Windows 架构的登记入口。正向预期为已认证员工流式回复，同一会话可续轮、重启恢复和取消。对照在正式网关登记并选中回环 API Key 连接，向原会话提交该外部模型和 `session_model`，预期仍收到员工回复，外部推理请求为零。允许回环模型型录发现以确认外部模型真实可选。错账号、错目标、代理请求和产品撤权有独立拒绝断言，预期零新增员工轮次提交。

[Windows 深度接入回执](../../windows/employee-acp.md) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/employee-acp.json)

## 原生取证状态

| Rust host | 待核对制品 | 隔离回环 | 获授权真实账号 |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | x64 debug `bin/shiju.exe`，启用 `employee-acp-test-support` | 待验 | 待验 |
| `aarch64-pc-windows-msvc` | ARM64 debug `bin/shiju.exe`，启用 `employee-acp-test-support` | 待验 | 待验 |

本轮未执行 Cargo、定向红灯和绿灯、Rust 主机核验、回环或真实账号验收。制品版本与摘要、退出码、实际命中数、认证结果和上游请求计数均待取证。回环沿用 Windows 进程启动和隔离实现。标准用户下的 DACL、重解析点、实际子进程身份和 Job 清空仍需按深度接入回执单独取证。

## 统一回归入口

在两个原生 Windows MSVC 宿主分别用 `rustc -vV` 核对 host，并核对 `bin/shiju.exe` 的 PE 架构、版本和 SHA-256。使用专用无凭据目录，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该目录，并提供 `bin/employee-acp-runtime.json`，填入同一制品的 `host`、`version` 和 `sha256`。用例验证隔离副本的摘要。以下入口预期在每个宿主各命中 1 项。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent `
  --test model_connections_end_to_end `
  --features model-connection-test-support,employee-acp-test-support `
  acp_bound_windows_employee_acp -- --ignored --exact --nocapture
```

记录实际 Windows 版本、Rust host、源码版本、制品版本与摘要、命令、退出码及有效测试数。回环通过后留存 `protocol=employee_account`、脱敏认证布尔值、员工轮次提交数、外部推理请求数及实际完成的分支。真实账号通过已获授权的正式员工入口另行取证。
