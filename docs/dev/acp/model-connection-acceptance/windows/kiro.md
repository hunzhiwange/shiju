# Kiro CLI · Windows 模型连接静态记录

| Rust host | 制品与启动状态 |
| --- | --- |
| `x86_64-pc-windows-msvc` | 合约为 `pending`。任务 45 固定了 Kiro CLI 3.0.0 MSI 和其中的 `kiro-cli.exe`，入口 SHA-256 为 `60367fedd9f679f00c6f0d19e7c676b9ec8879514527a0917250fc06c3eff9f2`。托管安装缺少受审 MSI/CAB 路径。 |
| `aarch64-pc-windows-msvc` | 合约为 `pending`。缺 3.0.0 原生制品及摘要。 |

候选参数为 `acp --agent-engine v3 --auth-method cli`。生产启动会先验证 Windows 托管入口与参数。Kiro 驱动从 `acp` 基础参数追加引擎和鉴权参数，其私有目录实现也依赖 Unix 权限。Windows 原生引擎入口、参数接线、受保护 DACL、重解析点和 Job 隔离仍待前序任务确认。 [前序静态记录](../../windows/kiro.md) · [Windows 制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/kiro.json) · [Kiro 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kiro.rs)

共享修复 `5fe52fb082` 已将旧 `stream_inner` 的 ACP 绑定连接通用拒绝替换为按平台能力、模型能力和协议准入。Kiro 的正式分派固定使用 Responses。新增单测覆盖工具可用时的原生 `/v1/responses` 路由、模型锁与 Bearer 合同、缺少工具能力时的路由拒绝，以及双模型来源的平台门槛。 [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Windows 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kiro_windows_tests.rs)

| 双架构对照 | 预期阶段 | 上游推理请求预期 |
| --- | --- | --- |
| 合成 API key，Responses → Responses | 回环供应商连接建好后，选模返回 `UnsupportedCli`。这个分支独立于 ChatGPT 登录。 | 0 |
| ChatGPT GPT-6.1 Sol，Responses → Responses | 当前 Windows 夹具在创建连接时预期返回 `unsupported model connection method`。任务 6 的 Windows 原生授权链路接通后，按当时的制品门槛补验选模或会话结果。 | 0 |
| 独立 `cli_local` | 当前待受审制品。就绪后用隔离的 Kiro 原生配置验收。 | 待取证 |

## 统一回归

已登记 `acp_bound_windows_kiro`。夹具包含两个启动前拒绝场景，双架构均缺可填写的托管制品。当前共有解析器会先报 `missing reviewed runtime metadata`。任务 136 需接通无制品的连接和选模拒绝场景，并对可启动的场景保留受审制品校验。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/kiro.json) · [测试登记](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_kiro_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_kiro -- --ignored --exact --nocapture
```

每个原生架构预期命中两项单测和一项集成测试。受审安装和私有启动接通后，从正式聊天入口补验两轮 Responses SSE、两轮保持同一绑定模型、工具调用 ID 与结果回放、取消关闭上游流、错误来源及撤权后零新增请求。回环和获授权真实账户分别记录 OS、Rust host、源码和运行时版本及摘要、退出码、有效测试数、实际协议和脱敏认证布尔值。 [macOS 原生 Responses 对照夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/kiro.json)

本轮完成静态核对和用例编写。Cargo、单元测试、红绿灯、Windows 原生回环与真实账户均未执行，实际执行用例数为 0。
