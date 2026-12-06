# Auggie · macOS 绑定模型连接

2026-12-02 静态记录。本轮执行测试数为 0。红灯、绿灯、原生回环及真实账户结果待采集，两种架构的实际 OS、Rust host、Node、CLI 版本、摘要、进程退出码和认证布尔值均待回归。

| 原生 Rust host | 制品与现有门控 | 夹具预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受管 `@augmentcode/auggie@0.37.1`、供应商提交 `e8d38687`、安装修订 `auggie-0.37.1-model-source-v2`。`augment.mjs` SHA-256 为 `c8d0c76c7ef7eaa1a4837f7cda2eec3eeecd9d8bf28da2db9697993d98300ba9`，模型桥为 `7d0afac3f9242e473a40a42f75aebf7bc48fd611aee50f375a04d92afc3fe162`。桌面受限启动要求受审 v2 和读取审批。 | API key 经 Chat 中继完成两轮和工具回放，随后验证取消及撤权。ChatGPT 订阅经网关转换到 Responses，验证加密推理项和工具结果在同一会话续接。 |
| `x86_64-apple-darwin` | 缺少已审原生绑定制品与会话证据。选模能力门控仅覆盖 Darwin arm64。Intel 拒绝对照选用 0.37.1 原版 `augment.mjs`，合同中原版的 SHA-256 为 `7d809fef34f9cb0eae57559ced737e225ec74a390cf325ea453871d847d716c9`。 | API key 和 ChatGPT 均在选模阶段按平台拒绝，推理零请求。Intel 的原版 CLI 与 `cli_local` 独立使用供应商原生配置待验。 |

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [平台与驱动门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [历史 ARM64 v2 网关回执](../../skill-coexistence/auggie.md)

旧的流入口统一拒绝所有带连接的 ACP 模型。共享提交 `5fe52fb082` 将其替换为按平台、受审制品、工具能力和协议准入。Auggie 用 `--acp` 启动，受管驱动通过私有 `model.json` 和 `session.json` 交付选定模型、本地端点和临时中继令牌，网关掌握供应商认证。Auggie 模型桥发送 `POST /v1/chat/completions`。macOS ARM 的受管入口可经网关连接 OpenAI 订阅。网关保留通过完整流校验的加密推理项，绑定租户、项目、会话、模型、连接修订和消息历史。工具调用与结果继续按原调用 ID 关联。推理状态保存在网关进程内。

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Auggie 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/auggie.rs) · [Chat 模型桥](../../../../../patches/acp-model-source/auggie/session-model.mjs)

回环工作区与 HOME、运行时和会话私有文件分离，使用真实网关与受管 ACP。首轮通过原生 `view` 读取合成文件并检查关联工具 ID 和返回标记，第二轮在同一会话再次匹配该工具历史。第三轮保持回环流打开，检查停止接口和上游断流。撤权后再次发送，夹具要求拒绝且推理计数保持不变。历史技能共存记录仅作为制品、受限路径和工具契约依据，本次绑定连接的阶段结果以新回执为准。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/auggie.json) · [正式网关回归入口](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

## macOS ARM 实测

2026-12-06 运行下列定向测试，实际命中 1 个测试和 2 个隔离场景。API key 与 ChatGPT 订阅各通过 3 轮及 4 条推理请求，均验证工具结果续接、取消时关闭上游流和撤权后零新增推理。订阅场景核对了网关回放的加密推理项。真实订阅的原会话编辑器验收另见 [任务卡](../../../../../.plans/2026-12-06-ACP-OpenAI订阅验收/archive/7-auggie.md)。

## 统一回归

在两种原生主机分别运行 `rustc -vV`，记录 OS、源码版本、原生 Node 与 `auggie --version` 的输出及固定文件摘要。将专用无凭据暂存树设置为 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。Apple 芯片按夹具路径暂存完整 v2 npm 安装，保留相对入口链接，并使用独立的原生 `bin/node`。Intel 将 `bin/auggie` 指向暂存树内的原版入口，可将包放在 `bin` 的子目录并保留相对链接。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_auggie -- --ignored --exact --nocapture
```

红灯与绿灯沿用同一入口。预期每种架构命中 1 个测试，涵盖 2 个隔离场景。记录命令退出码、实际命中数和脱敏的 `acp-bound-runtime`、`acp-bound-result`，分别补验获授权的真实账户及独立 `cli_local` 路径。
