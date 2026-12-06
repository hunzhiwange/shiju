# Kilocode macOS 绑定模型连接

2026-12-02 静态记录。已对照当前注册、绑定准入、受限启动和受审制品合同，并静态核对本地缓存的 Apple 芯片 Mach-O 摘要。Cargo 检查、编译、单测、红绿灯、原生运行和真实账户验收均留待统一回归，实际执行测试数为 0。实际 OS、Rust host、CLI 版本回显、退出码、推理计数和认证布尔值待采集。

| 原生目标 | 制品与准入 | 待验场景 |
| --- | --- | --- |
| `aarch64-apple-darwin` | `@kilocode/cli@7.8.18`，受管修订 `kilocode-7.8.18-model-source-v2`。正式发现和受限启动使用受审的 `reviewed/kilocode acp --pure`。 | API key 连接以 Chat 完成两轮、工具结果回放、取消和撤权。自定义 Responses 连接在选模阶段按协议拒绝。官方 OpenAI 订阅使用 Chat → Responses。 |
| `x86_64-apple-darwin` | 当前受管安装器、`session_model` 能力和 Seatbelt 启动合同仅覆盖 Apple 芯片。Intel 夹具仅核对选模阶段，无需启动制品。 | API key 与 ChatGPT 均按平台拒绝，推理零请求。`cli_local` 的原生安装、账户与隔离对照待在 Intel 设备核验。 |

当前受审 Mach-O 的 SHA-256 为 `ffc69891010b026c41d2c04da987d311adc54408b3f83f7d6712243e1c38c88d`。重签前，固定 npm 平台制品的合同 SHA-256 为 `73e6626784cb314308e035f11b8cb8ab251624a593c2a110abeb94869514a237`。运行时由入口路径、包版本和受审文件摘要共同识别。此前的模型来源与技能回执保留原制品及运行条件，本卡的绑定连接回执尚待采集。

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [原生安装器](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py) · [历史模型来源回执](../../../../shiju/acp-model-source/evidence/kilocode.md) · [历史技能验收](../../skill-coexistence/kilocode.md)

旧聊天入口曾统一拒绝绑定连接。共享修复 `5fe52fb082` 以正式驱动、工具能力和已认证的原生协议路由做准入。Kilocode 导入 `@ai-sdk/openai-compatible` Chat Provider，通过会话私有回环请求 `/v1/chat/completions`。主模型与标题使用的辅助模型均映射到同一会话别名，只将短期中继令牌交给子进程。Apple 芯片上的受管 Kilo Code 可以通过 ShiJu 网关向已绑定的官方 OpenAI 订阅连接发送 Responses 请求。中继以会话和连接修订为范围回放加密推理及工具历史。

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [驱动协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [会话模型锁](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kilocode.rs)

绑定回环走正式网关和 ACP，远端授权与推理由回环夹具接替。Apple 芯片场景在与私有状态分离的工作区运行合成 `glob` 探针。工具后的续请求及第二轮检查同一个工具 ID 与探针文件名。标题请求独立核对 Chat 路径、认证及锁定模型，避免异步辅助请求影响主请求顺序。取消轮等待上游流关闭。撤权后重试须被拒绝，主请求及标题计数须保持不变。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/kilocode.json) · [标题路由断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests/kilocode_macos_tests.rs)

## 统一回归

在两种原生架构上先记录 `rustc -vV` 的实际 host。Apple 芯片需要系统 Python 3 与 Seatbelt，且专用无凭据暂存树中须保留受管 v2 包的结构和相对符号链接。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该暂存树，从夹具记录的路径读取受审入口并记录 `--version`。Intel 选模拒绝回归无需暂存树。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_kilocode -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib --features model-connection-test-support kilocode_title_requires_authenticated_chat_and_selected_model
```

绑定入口在每种原生架构应精确命中 1 项并执行两个隔离场景。标题单测仅在 Apple 芯片应命中 1 项。须保留当前源码修订、受审制品摘要、实际测试数、命令退出码和脱敏的 `acp-bound-runtime` 与 `acp-bound-result`。另在获授权的隔离环境记录真实 API key 账户及原生 `cli_local` 对照。分别归档合同拒绝、运行条件缺失、绑定回环和真实账户结果。
