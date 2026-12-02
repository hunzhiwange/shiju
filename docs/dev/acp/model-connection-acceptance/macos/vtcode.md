# VT Code macOS 模型连接静态记录

基线源码为 `e7e550e8f9`。本轮只核对源码、受管制品合约和已有脱敏记录。未运行 Cargo、单元测试或原生验收，红灯和绿灯均未执行，实际测试数为 0。本轮无退出码、请求或认证回执，也未访问真实账户。

| 目标 | 合约与预期 | 待验事项 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 审查版 0.183.0 v3，运行入口 `config/acp-runtime/vtcode-0.183.0-model-source-v3/vtcode`，SHA-256 `1b27c8fd3ee3b58f461db5d61dfccbf4a89c4a03a1efd98c75a9dd828c9d1670`。已选 API key 的 Chat Completions 是正向场景。 | 私有回环接线、工具续轮、取消及撤权。真实账户另行取证。 |
| `x86_64-apple-darwin` | 当前受审合约只有 ARM64 制品，`session_model` 能力和受管 VT Code 启动均有 ARM64 门控。`cli_local` 是独立来源。 | 缺 Intel 受审 VT Code 制品及对应隔离回执。夹具只登记已知目标；Intel 当前拒绝行为和本机原生来源仍待验。 |

VT Code 驱动写入 `openai-chat` 和所选模型目录，通过 Seatbelt 和私有 HOME 将既有 `acp` 启动限制到回环端口。进程使用会话中继令牌，网关负责检查已选连接的实际授权。共享准入现已按受审驱动判定原生协议。VT Code 的 Chat 请求无法直接兑现当前 ChatGPT 连接的 Responses 合约。`validate_acp_model_connection` 只接受本组合的原生协议，通用转换能力没有作为这一准入的放行依据。已有 VT Code 共存探针还显示该 CLI 发送非流式请求，ChatGPT 执行端要求流式。夹具因此以 `gpt-6.1-sol` 作为合成模型 ID 验证选模拒绝及零上游推理请求。 [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vtcode.rs) · [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [ChatGPT 传输合同](../../../../../crates/libs/model-transport/src/routing_selection.rs) · [既有 VT Code 共存回执](../../skill-coexistence/vtcode.md)

## 统一回归入口

平台夹具已写入两个完成回合、同一工具调用 ID 和结果消息、第三轮取消、撤权后零新增推理以及 ChatGPT 拒绝对照。工具使用现有只读的 `list_files` 和既有审批配置。原生首跑仍须确认工具消息位置、结果内容及撤权错误片段。历史 VT Code 回执仅用于确定制品和传输模式。

任务 136 需要补齐两处共用测试接线。`acp_bound_tests.rs` 的 `inspect` 当前把 `stream=true` 作为模型断言，`inference` 总是写 SSE；VT Code 正向场景应校验 `stream=false`，返回 `application/json`，并通过挂起非流式响应观察取消。隔离运行器当前把子进程 HOME 和测试进程当前目录设成同一路径，而 `Gateway::start` 将当前目录设为工作区；VT Code 的 Seatbelt 配置要求工作区不能包含宿主 HOME。应为网关选用独立工作区并保留私有 HOME、受审制品和批准路径，再核对确定性工具结果。 [生产入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [隔离运行器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [上游探针](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs) · [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/vtcode.json)

回归时分别用 `rustc -vV` 记录原生主机。ARM64 在私有环境备妥上述制品与共享接线后，以 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据制品目录，执行：

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_vtcode -- --ignored --exact --nocapture
```

每次保留实际源码、原生目标、适配器版本和摘要、退出码、实际命中数以及脱敏的 `acp-bound-result` 和 `acp-bound-runtime`。`cli_local` 需另用私有 VT Code 原生配置做对照。带账号的实测须另外取得授权回执。
