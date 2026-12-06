# VT Code macOS 模型连接静态记录

初始静态核对以 `20f8c0ed88` 为基线，覆盖源码、受管制品合约及已有脱敏记录。下文分别记录受审制品、当前选模范围和平台夹具的执行入口。

| 目标 | 合约与预期 | 待验事项 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 审查版 0.183.0 v3，运行入口 `config/acp-runtime/vtcode-0.183.0-model-source-v3/vtcode`，SHA-256 `1b27c8fd3ee3b58f461db5d61dfccbf4a89c4a03a1efd98c75a9dd828c9d1670`。支持已选 API key 的 Chat Completions 和绑定的 OpenAI Token Sharing。 | 用 v3 执行原生平台夹具，核对 API key 私有回环、工具续轮、取消及撤权。 |
| `x86_64-apple-darwin` | `session_model` 的能力与受管 VT Code 启动均限定为 ARM64。Intel 夹具无制品，API key 与 ChatGPT 两条连接均预期在选模阶段以 `UnsupportedCli` 拒绝，上游推理请求为零。 | 原生网关负向回执与 `cli_local` 对照。 |

VT Code 驱动写入 `openai-chat` 和所选模型目录，通过 Seatbelt 和私有 HOME 将既有 `acp` 启动限制到回环端口。进程使用会话中继令牌，网关负责检查已选连接的实际授权。macOS ARM 上，已绑定的 OpenAI Token Sharing 连接允许将原生 Chat 请求转换为官方 Responses 流。收到完整终态后，中继向非流式客户端返回 Chat JSON，并按调用 ID 回放工具历史。ARM64 夹具以合成模型 ID `gpt-6.1-sol` 检查订阅选模。 [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vtcode.rs) · [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [ChatGPT 传输合同](../../../../../crates/libs/model-transport/src/routing_selection.rs) · [既有 VT Code 共存回执](../../skill-coexistence/vtcode.md)

Intel 生产选模入口识别 `vtcode` 注册项后，先执行 `validate_source_capability`，在模型查找和启动准备前返回 `UnsupportedCli`。Intel 的独立单测覆盖该拒绝以及 `cli_local` 能力。网关夹具先创建并选中合成连接，再调用 `PUT /session/{session_id}/acp-model-source`，核对该拒绝及零上游推理请求。受管启动另有 ARM64 门控。 [网关入口](../../../../../crates/libs/gateway-session/src/acp_options.rs) · [能力判断](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [进程启动](../../../../../crates/libs/acp-client/src/client/process.rs)

## 统一回归入口

平台夹具包含 API key 的两个完成回合、同一工具调用 ID 和结果消息、第三轮取消及撤权后零新增推理，并检查当前平台的订阅选模结果。工具使用现有只读的 `list_files` 和既有审批配置。原生 API key 夹具仍须核实工具消息位置、结果内容及撤权错误片段。

任务 136 的接线已支持 VT Code 非流式 Chat、独立网关工作区，以及通过 `vtcode-bound-probe.txt` 核对工具结果。 [生产入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [隔离运行器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [上游探针](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs) · [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/vtcode.json)

回归时分别用 `rustc -vV` 记录原生主机。ARM64 将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据制品目录。Intel 选模拒绝可直接执行同一网关用例。Intel 的定向单测使用第二条命令。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_vtcode -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_intel_vtcode_rejects_session_model_before_launch
```

每次保留实际源码、原生目标、适配器版本和摘要、退出码、实际命中数以及脱敏的 `acp-bound-result` 和 `acp-bound-runtime`。`cli_local` 需另用私有 VT Code 原生配置做对照。带账号的实测须另外取得授权回执。
