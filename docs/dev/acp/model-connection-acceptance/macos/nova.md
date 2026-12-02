# Nova macOS 模型连接静态记录

Apple 芯片夹具基于 `1723ba697c`，Intel 夹具沿用 `20f8c0ed88` 接入的启动前拒绝入口。Cargo 检查、编译、红灯、绿灯、原生验收与真实账户验收均未执行，实际运行 0 项。主机、退出码和适用分支的制品摘要、请求协议及认证结果待原生回归采集。

| 原生目标 | 当前生产合同 | 待验证据 |
| --- | --- | --- |
| `aarch64-apple-darwin` | Nova 1.1.65 受管 v3。入口为 `config/acp-runtime/nova-1.1.65-model-source-v3/node_modules/@compass-ai/nova/scripts/bin-wrapper.mjs`，参数为 `acp`，入口合同 SHA-256 为 `82f4ea07714bc0227d9c7206420acc1fdb41cd2f4a2886d1146db47af456119b`。生产发现须核对完整制品合同。 | 已选 API key 的 Messages 两轮、工具调用与结果 ID 回放、取消、撤权以及 ChatGPT 的选模拒绝。 |
| `x86_64-apple-darwin` | 生产选模在解析模型或准备适配器前以 `UnsupportedCli` 拒绝 `session_model`，保留 `cli_local`。 | Messages API key 和 ChatGPT 回环授权均预期在网关选模阶段被拒，推理上游零请求。CLI 本地来源另用已授权配置隔离复核。 |

旧准入统一拒绝带连接绑定的 ACP 模型。当前共享准入按驱动的原生协议及文本、流式、工具能力检查连接。Nova 受管驱动以 Messages 调用私有回环中继。已授权的 Messages API key 作为正向对照。当前 ChatGPT 的 Responses 端点在原生协议准入处预期被拒，上游推理请求数为零。生产驱动保留私有令牌、制品与环境校验。 [共享准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [能力门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Nova 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/nova.rs) · [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)

受管 v3 的模型描述禁用扩展思考和自适应思考，挂载技能仅允许内联上下文。普通子代理是否沿用同一连接及其取消和撤权行为待原生复核。签名与思考块沿现有协议边界处理。既有技能共存回执提供 v3 与 Messages 的历史依据，本轮夹具的工具消息位置、撤权拒绝及绑定结果待验。 [Nova 模型补丁](../../../../../patches/acp-model-source/nova/session-model.mjs) · [安装补丁](../../../../../patches/acp-model-source/nova/apply.py) · [历史 v3 回执](../../skill-coexistence/nova.md)

## 统一回归入口

两种架构都先用 `rustc -vV` 核对原生 host。Apple 芯片使用 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的受审安装目录树，将原生 Node 放在该树的 `bin/node`，并通过 `ACP_NOVA_TEST_CONSENT` 提供已获授权的独立测试同意文件。夹具仅将该文件复制到每个案例的私有临时目录。用例预期命中 1 项，依次核对 Messages 两轮和取消、撤权，以及 ChatGPT 选模拒绝。 [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/nova.json)

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_nova -- --ignored --exact --nocapture
```

Intel 使用同一网关命令，预期命中 1 项，分别建立并选中合成 API key 连接和回环 ChatGPT 连接。两种场景都断言选模返回生产平台错误、推理上游零请求。Intel 分支无需 Nova 制品、Node 或测试同意文件。定向单测另检查选模能力校验的两个来源，预期命中 1 项。 [生产选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs)

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_nova_intel_keeps_session_model_gated
```

分别记录实际源码、原生 host、退出码和测试数。Intel 留存两个选模拒绝及零推理回执。Apple 芯片另留存制品版本与摘要、脱敏的协议、认证、取消、撤权与零推理拒绝回执。CLI 本地来源按现有独立登录与隔离流程补验。真实账户单独在获授权的私有环境验证。 [CLI 本地来源历史记录](../../../evidence/acp-onboarding-nova.md)
