# Kimi Code CLI macOS 模型连接静态记录

本轮完成制品校验、原生回归夹具和断言单测的编写。Cargo 检查、编译、红灯、绿灯、单测、原生运行和真实账户验收均待统一回归，实际执行用例数为 0。

| 原生目标 | 固定制品与正式门控 | 夹具预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 官方 2.5.0 的 `kimi-code-darwin-arm64`，SHA-256 为 `d4dd02d40f18f3a784699fc37ae0c55d676a4704c37a3b91ab96541b0db673a1`。允许已选连接通过受审 `kimi acp` 原生入口启动。 | 合成 API key 走 Messages，模拟 ChatGPT 授权走 GPT-6.1 Sol 的 Responses，两条路径各自验证两轮、工具回放、取消和撤权。 |
| `x86_64-apple-darwin` | 官方 2.5.0 的 `kimi-code-darwin-x64`，SHA-256 为 `e4adcc5b567c7e51ccf3d97e0f4a5e9e0942d91947ac356a337135e8c358d09a`。生产只公布 `cli_local`。 | 核对 Intel 制品后，两个绑定连接均在选模阶段拒绝，推理请求为零。 |

[制品清单](../../../../shiju/acp-model-source/cli-versions.json) · [既有原生回执](../../../../shiju/acp-model-source/evidence/kimi.md) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/kimi.json)

共享提交 `5fe52fb082` 移除了旧聊天入口对绑定连接的统一拒绝。Kimi 的协议按选中模型配置决定，Apple 芯片能通过选模，但启动仍进入要求制品合同的校验分支。通用补丁制品清单缺少 Kimi，旧路径会返回 `ACP connection requires a reviewed executable contract`。本次按 Kimi 原生制品校验绝对路径、文件类型、执行权限和内容摘要，并为 macOS 内置配置解析已安装的 `kimi` 路径。绑定启动只接受固定摘要的 Apple 芯片原生二进制，`npm` 的 JavaScript 入口没有对应原生制品摘要。 `cli_local` 仍走 Kimi 的本地配置链路。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [启动校验](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/kimi_macos.rs) · [Kimi 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kimi.rs)

Kimi 的原生 Messages 和 Responses 分别由 `anthropic` 和 `openai_responses` 配置发起。私有配置仅保存回环地址与环境变量名，ACP 子进程从该变量获取短期中继令牌。两条 Apple 芯片路径预期各收到四个已认证推理请求，包括 `Read` 读取合成 `models.json`、同一工具调用 ID 和结果的同轮与续轮回放，以及挂起后断流。撤权后记录连接拒绝及上游请求总数。夹具把 SDK 帧和工具请求位置作为待原生验证的断言。 [官方 Provider 文档](https://moonshotai.github.io/kimi-code/en/configuration/providers)

Kimi Code 订阅键使用独立的 `kimi-code-key` 连接方法。国内和国际分别绑定 `https://api.kimi.com/coding/v1` 和 `https://api.kimi.ai/coding/v1`。账号模型目录决定允许的模型、协议与上限。现有网关回环用例分别使用国内 Messages 和国际 Chat，核对所选区域凭据、账号模型限制及错误部署的零越界推理。该用例覆盖区域合同和部署绑定。本卡的 Messages 原生用例使用独立合成供应商，两区域通过真实 Kimi ACP 对话的回执待采集。历史 Apple 芯片回执覆盖原生 Chat 与隔离 `cli_local`。两个架构的当前 `cli_local` 和真实账户分别留证。 [区域连接实现](../../../../../crates/vw-agent/src/provider/connections/kimi_code.rs) · [区域连接用例](../../../../../crates/vw-agent/src/provider/connections/kimi_code_tests.rs)

## 统一回归

分别在 Apple 芯片与 Intel 主机执行 `rustc -vV`，记录实际 OS 和宿主。将对应的官方 2.5.0 裸二进制以可执行的 `bin/kimi` 放入专用无账号暂存树。核对版本输出、进程退出码和 SHA-256，再将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该树。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_kimi_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_kimi -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support model_connection_kimi_code_gateway_routes_selected_account -- --exact
```

静态预期每个架构命中 2 个驱动单测、1 个绑定回归用例和 1 个区域连接用例。绑定回归用例各包含两个隔离场景。记录当前源码版本、退出码、实测用例数，以及脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。真实供应商推理、真实 ChatGPT 授权和原生本地配置的验证使用各自已授权的隔离环境。
