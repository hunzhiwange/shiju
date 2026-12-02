# Pi · Linux 模型连接

2026-12-02 静态记录。已接入双架构选模夹具、驱动单测和前序原生探针的当前拒绝断言。Cargo 检查、编译、单元测试、红绿灯、原生回环及真实账户验收均未执行，实际测试数为 0。

| 原生 Rust host | 正式安装入口 | 托管构建清单 | 原生回执 |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | npm `pi-acp@0.0.22`，引擎 `@mariozechner/pi-coding-agent@0.73.1` | `@esbuild/linux-x64@0.27.2` | 待验 |
| `aarch64-unknown-linux-gnu` | npm `pi-acp@0.0.22`，引擎 `@mariozechner/pi-coding-agent@0.73.1` | `@esbuild/linux-arm64@0.27.2` | 待验 |

两种架构的官方 Pi ACP 入口均通过 PATH 发现，以空参数启动。清单固定适配器 `dist/index.js` 的 SHA-256 为 `f9a00a801269ecaabbfb977cdabac6dae9dacd1f8f27e39905217cf84b4b87d5`，引擎 `dist/cli.js` 的 SHA-256 为 `e959f463b06ddd15ed882783ac02f39ecaeef950ef967da86380f39dda6595fa`。这两个值来自包合同，实际架构、版本和摘要待现场核对。Linux 托管修订 `pi-0.0.22-model-source-linux-v1` 缺少两架构构建后完整 `managed_files` 摘要、正式受审发现入口及网关启动隔离证据。Linux 依旧只公开 `cli_local`。 [制品清单](../../../../../patches/acp-model-source/pi/linux.json) · [Linux 发现配置](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/pi.rs) · [前序原生探针](../../mcp-acceptance/linux/pi.md)

旧聊天入口对 ACP 绑定连接统一拒绝。共享提交 `5fe52fb082` 接入受审启动能力与原生协议检查。当前正式选模先检查平台能力，再解析连接和协议。夹具分别保存合成 API key 的 Chat 模型与模拟 ChatGPT 授权的 GPT-6.1 Sol Responses 模型，经网关选模，预期均返回 `UnsupportedCli`，回环推理零请求。选模拒绝阶段不产生 ACP 会话、实际推理协议或认证布尔值。 [正式选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/pi.json)

- **绑定 API key**。共有驱动为所选模型设置私有 `session-provider`，通过 `openai-completions` 请求回环 `/v1/chat/completions`，下发短期中继令牌。Linux 驱动要求同一受审目录内的引擎和固定摘要。补齐安装与隔离后，参照同 key 的 Chat 夹具验证正式聊天两轮、同一原生 `read` 调用 ID 与读取结果的续轮回放、取消关闭上游流、撤权后拒绝且零新增请求。 [Pi 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/pi.rs) · [已有 Chat 工具场景](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/pi.json)
- **ChatGPT 协议合同**。Pi 绑定客户端使用 Chat，当前该 ChatGPT 连接只提供原生 Responses。正式平台准入具备后，再独立验证协议拒绝及零推理请求。真实账户回执待独立采集。
- **原生本地配置对照**。前序探针已有固定版本、隔离 `models.json` 和 `settings.json`、只读工具结果、续轮、取消、重启恢复和权限检查。两种架构的原生回环及获授权真实账户回执待采集。 [本地配置和原生对照](../../mcp-acceptance/linux/pi.md)

## 统一回归

在两个 GNU 原生目标分别用 `rustc -vV` 核对 host，记录 OS、glibc、源码修订、Node 和 Pi 版本及实际制品摘要。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据暂存树。保留 npm 包结构，将官方安装前缀的 `lib` 放入暂存树的 `bin/lib`，在 `bin/pi-acp` 使用指向 `lib/node_modules/pi-acp/dist/index.js` 的相对链接。将该架构的 Node 放入 `bin/node`。整个暂存树的 `bin` 内链接均须在该子树内解析。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_pi_keeps_chat_wire_and_gates_session_model
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_pi -- --ignored --exact --nocapture
```

红灯和绿灯在对应源码版本使用同一绑定命令。每种架构预期精确命中 1 项绑定用例，包含两个隔离连接场景。记录实际命中数、退出码、脱敏的 `acp-bound-runtime`、`acp-bound-result` 及已执行分支。本地配置另按前序探针回归。
