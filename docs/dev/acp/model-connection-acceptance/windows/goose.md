# Goose Windows 模型连接静态记录

2026-12-02 核对生产路径与固定制品清单。红灯、绿灯、Cargo、单元测试及 Windows 原生验收均未执行，实际执行用例为 0。实际 OS、Rust host、进程版本、文件摘要、命令退出码、上游协议与认证结果均待采集。

| 原生 Rust host | 固定安装合约 | 模型来源门槛 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 官方 Goose 1.57.0，`goose.exe acp`，PE SHA-256 `ee39aee30805fda80ed996a4e2e9940d04ec855436315b8deb96950231145242` | 官方原版缺少模型锁参数，旧审批和 MCP 选集可随会话恢复。安装发现可用，`session_model` 与 `cli_local` 均按合约关闭。 |
| `aarch64-pc-windows-msvc` | 固定 v1.57.0 源码归档，尚缺受审原生 EXE、摘要及隔离回执。 | 安装合约为 `pending`，两个来源均关闭。 |

[Windows 制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/goose.json) · [前序任务 33 的制品与隔离记录](../../windows/goose.md)

旧流入口曾统一拒绝已绑定连接。共享修复 `5fe52fb082` 改为按受审平台、模型能力和连接协议准入。Goose 客户端协议为 Chat Completions。受管驱动要求固定 `acp` 参数、带端口的私有 HTTP 回环地址及选中模型，追加 `--shiju-model-source` 并只传会话中继令牌。Windows 启动仍须符合私有 DACL、重解析点防护、固定参数和会话启动引用校验。前序任务记录了安全补丁、受审最终参数、历史目录与 MCP 隔离的缺口。

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议与能力分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Goose 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/goose.rs)

| 分支 | 双架构夹具预期 |
| --- | --- |
| 原生供应商 API key，Chat → Chat | 回环供应商连接独立建立并选中，生产选模按 `UnsupportedCli` 拒绝，预期上游推理请求为零。 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | Windows 生产本机登录门槛目前关闭，连接阶段预期返回 `unsupported model connection method`，上游推理请求为零。任务 6 的原生授权证据只影响此分支。即使授权入口开放，也须通过 Goose 的平台门槛。当前绑定合同要求带认证的同协议路由，这一 Chat → Responses 组合的实际协议级拒绝待验。 |
| `cli_local` | 两架构均按安装合约关闭。具备受审制品和隔离后，使用 Goose 自有私有配置另验。 |

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/goose.json) · [Windows 驱动单元用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/goose_windows_tests.rs) · [Windows 本机 ChatGPT 授权任务](../../../../../.plans/2026-12-02-ACP-模型连接修复/6-Windows%20本机%20ChatGPT%20授权.md)

## 统一回归

已登记的 `acp_bound_windows_goose` 读取整份夹具后才选择本机架构。共有解析器会对 ARM64 的无制品项返回 `missing reviewed runtime metadata`，因此两种架构的本网关用例都依赖任务 136 接通 Windows 无制品的连接及选模拒绝场景。真实启动场景仍需制品。x64 用专用无凭据暂存目录设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，按夹具路径放原版 PE 核对正式发现及摘要。ARM64 的拒绝对照无需暂存 EXE。接通后每个原生架构预计命中 1 项端到端用例，含两种独立的拒绝。驱动过滤预计命中 2 项。 [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_goose_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_goose -- --ignored --exact --nocapture
```

受审制品和隔离启动接通后，经正式聊天入口补验 API key 对照。回环仅替换远端授权与推理，核对流式 `POST /v1/chat/completions`、两轮回复、获准工具的同一调用 ID 与结果回放、取消后进程回收，以及撤权后零新增推理请求。分别采集两架构的源码版本、进程版本、制品摘要、退出码、有效用例数和脱敏请求结果。零请求场景的实际推理协议与认证记为不适用。回环与获授权的真实账户分别留证。
