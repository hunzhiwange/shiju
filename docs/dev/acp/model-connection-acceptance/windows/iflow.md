# iFlow Windows 模型连接静态记录

| 原生 Rust host | 候选 Node 22.22.3 SHA-256 | 候选原生依赖 | 生产合同 | 原生回执 |
| --- | --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | `780f44f2c53c108bae261ada21a525b4bfe733c020ac85e41bfe94479090ac9b` | 随包 x64 ripgrep、x64 ConPTY | `pending` | 待验 |
| `aarch64-pc-windows-msvc` | `65044d409333b941086486545992141d1145198d7f0e0fc0c3bf62080fd8ee51` | 补充 ARM64 ripgrep 15.2.0、ARM64 ConPTY | `pending` | 待验 |

候选两架构均由固定 Node 通过 stdio 启动 `@iflow-ai/iflow-cli@0.5.19` 的 `bundle/entry.js --experimental-acp`。原包归档 SHA-256 为 `4ac4ec1d6e52362c5794bb07213886bafb554d4036752b8af8c8ca08462ab365`。前序 Windows 探针的预期断点为 `iflow_windows_npm_entry_not_bound`。正式安装及启动仍需绑定原生 Node、绝对脚本路径、完整 npm 运行树和固定参数，并在现有私有 DACL、重解析点校验和进程隔离下验明身份。发布的两种模型来源当前均关闭。受管启动还需将 iFlow 接入 Windows 私有启动目录分支，目前该分支只接入 GLM。 [候选制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/iflow.json) · [前序核对](../../windows/iflow.md) · [私有启动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

旧版 `stream_inner` 统一拒绝 ACP 绑定连接。共享提交 `5fe52fb082` 改为按受审平台与连接合同检查。Windows 正式分派先校验启动资格，随后选择协议路由。iFlow 客户端使用流式 Chat Completions。托管驱动要求固定的 ACP 参数和模型 temperature 能力，把会话令牌与模型锁写入私有运行环境，将 `IFLOW_baseUrl` 指向带显式端口的 HTTP 数字回环 `/v1`，并追加 `--shiju-model-source`。历史根和会话目录使用现有 Windows DACL、所有者与重解析点校验。Windows Node 脚本接线就绪后，须将已验明的脚本参数和 iFlow 驱动校验的 ACP 参数对应起来。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [正式分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [iFlow 模型驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/iflow.rs)

| 场景 | 当前双架构静态预期 | 回环推理请求预期 |
| --- | --- | --- |
| API key，Chat → Chat | 网关建立并选中供应商连接，在 `session_model` 选模阶段以 `UnsupportedCli` 拒绝。两端协议匹配，正向会话等待受审 Windows 制品和启动接线。 | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 正式入口在新建连接时返回 `unsupported model connection method`。任务 6 的 Windows 本机授权只影响此分支。接通平台与本机授权后，现行绑定合同仍不接受 Chat → Responses，须独立验证协议拒绝。 | 0 |
| 独立 `cli_local` | 正式安装与启动在受审制品门槛拒绝。届时用隔离的 iFlow 自有配置和获授权供应商账户核对。 | 待验 |

[选模顺序](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [ChatGPT 本机门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/iflow.json)

## 统一回归

两项 Windows 单测已接入 iFlow 自有测试模块，分别覆盖两类上游下的客户端 Chat 协议以及两种来源的制品门槛。预登记的 `acp_bound_windows_iflow` 读取双架构夹具。由于缺少可供正式发现和启动的受审 Windows 制品，夹具只覆盖启动前的拒绝场景，并省略 `runtime`。共有解析器当前返回 `missing reviewed runtime metadata`。任务 136 需接入无制品时的连接及选模拒绝场景，并继续要求任何会启动 ACP 的用例核验受审制品。 [单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/iflow_windows_tests.rs) · [登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

两架构各自核对原生 Rust host 和候选制品。第二条命令预期执行 4 项 Windows iFlow 单测，其中 2 项覆盖既有历史目录保护。共享解析器接通后，第三条命令预期精确执行 1 项集成用例，内部包含 2 个独立场景。红灯与绿灯在相应源码版本使用同一集成命令。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_iflow_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_iflow -- --ignored --exact --nocapture
```

受审制品就绪后，从正式聊天入口补验原生 Chat 两轮回复、同一 `glob` 工具调用 ID 与结果在续请求和第二轮中的回放、取消关闭上游流、错误来源及撤权后零新增推理请求。可沿用合成 `models.json` 与现有同 key 的 Chat SSE 帧；ARM64 需验证补充 ripgrep 的实际工具输出。分别记录实际 OS、Rust host、源码版本、制品版本与摘要、退出码、命中数及已执行分支。记录实际请求协议与认证布尔值，零推理请求时两者标为不适用。分别保存回环和已授权真实账户回执。 [同 key 的正向 Chat 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/iflow.json)

本轮只核对静态合同、编写用例并检查文本。Cargo 检查、编译、单元测试、红绿灯及 Windows 两架构原生验收均未执行，实际用例数为 0，无退出码、推理请求、认证或真实账户回执。
