# Kimi Code CLI · Linux 模型连接

2026-12-02 静态记录。已编写双架构夹具和协议断言，已更新原生探针的选模错误断言。Cargo 检查、编译、单元测试、红绿灯、原生回环和真实账户验收待统一回归，实际执行用例数为 0。

| 原生 Rust host | 固定制品 | 解压后 ELF SHA-256 | 原生回执 |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 2.5.0 `kimi-code-linux-x64.zst` | `289a8d33e5e76d7a280ebf273855b9b2d941c09fa6828cccf993c0666886fd6c` | 待验 |
| `aarch64-unknown-linux-gnu` | 2.5.0 `kimi-code-linux-arm64.zst` | `643ae9a7f1971c39c4d8c7ff0fbaaaf6cdd8e4c35e58f98b9c1be556694dddab` | 待验 |

任务 30 的正式安装将制品发布到 `config/acp-runtime/kimi-2.5.0-linux-cli-<arch>/kimi`（相对于夹具暂存树），发现时复核所有权、可执行权限、摘要及更新暂存目录，使用 stdio `kimi acp` 启动。当前正式入口仅支持带有效项目完整访问授权的 `cli_local`。补丁候选另走隔离探针，缺少两种 GNU 架构的正式受管制品及宿主隔离回执。 [安装清单](../../../../../patches/acp-model-source/kimi/linux.json) · [前序 Linux 探针与门槛](../../mcp-acceptance/linux/kimi.md)

共享提交 `5fe52fb082` 将旧聊天入口的统一拒绝改为按平台和途径校验。现在 Linux Kimi 的选模先判断 `SessionModel` 能力，再解析所选连接和协议，因此预期返回 `UnsupportedCli`。双架构夹具分别用合成 API key 配置 Messages、Chat，再用模拟 ChatGPT 授权选择 GPT-6.1 Sol 的 Responses。三个场景均预期成功保存并选择连接、随后在 ACP 选模阶段拒绝，回环推理请求为零。此阶段没有 ACP 会话启动及推理协议或认证布尔值回执。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/kimi.json)

Kimi 共有驱动按选中模型配置选择原生协议，Messages 对应 `anthropic`，Chat 对应 `openai`，Responses 对应 `openai_responses`。配置只保存私有中继地址和短期令牌的变量名。Linux 的绑定正向会话仍缺正式受管入口，其两轮回复、工具 ID 与结果回放、取消和撤权后的零新增请求均待验。带私有配置的 `cli_local` 隔离对照沿用任务 30，覆盖原生流式 Chat、续轮、取消和重启恢复，原生回执待采集。 [Kimi 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kimi.rs) · [Linux 原生探针](../../../../../scripts/acp_skill_coexistence/kimi_linux_acceptance.py)

供应商区域合同使用 `kimi-code-key`，国内绑定 `https://api.kimi.com/coding/v1`，国际绑定 `https://api.kimi.ai/coding/v1`。账号目录决定允许的模型、协议和上限。已有独立网关回环用例以国内 Messages 和国际 Chat 为样例，校验所选区域凭据和模型目录限制，并拒绝错误部署。Linux 绑定夹具使用通用合成供应商，两区域真实账户、真实 ChatGPT 账号和原生模型请求分别待验。 [区域合同](../../../../../crates/vw-agent/src/provider/connections/kimi_code.rs) · [区域回归用例](../../../../../crates/vw-agent/src/provider/connections/kimi_code_tests.rs)

## 统一回归

分别在两种 GNU 原生主机运行 `rustc -vV`，记录实际 OS、Rust host 和源码版本。按前序任务验证对应制品的版本及摘要，将无凭据安装树设为 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，保留上述相对路径。绑定用例每架构预期精确命中 1 项，包含三个隔离场景。记录退出码、实际测试数、脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。本地配置按前序探针复跑，真实账户使用各自已授权的私有环境。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_kimi_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_kimi -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support model_connection_kimi_code_gateway_routes_selected_account -- --exact
```
