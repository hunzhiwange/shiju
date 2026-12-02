# Kilocode Linux 模型连接静态记录

2026-12-02。已核对正式安装、选模门控和驱动配置。下表记录清单预期值，两种架构的原生回执均待采集。

| 原生 Rust host | 固定 npm 包 | 补丁 ELF SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `@kilocode/cli-linux-x64-baseline@7.8.18` | `3c37b0e6a23c9ae24d8d78a6a7b25f62fce2a4c9a688e0391b8cdf69a451ad67` |
| `aarch64-unknown-linux-gnu` | `@kilocode/cli-linux-arm64@7.8.18` | `b511073bf0706e06ed93c50e02d9cd13bf0c46743f13e47d79a20bee70800da3` |

正式安装路径为 `config/acp-runtime/kilocode-7.8.18-model-source-linux-v3/reviewed/kilocode`，入口参数为 `acp --pure`。注册表校验 ELF 架构、文件权限与固定摘要，提供安装发现。该 Linux 档案的 `discover_host` 为空，受管模型发现返回空，夹具通过 `installed` 核对实际安装入口。 [制品清单](../../../../../patches/acp-model-source/kilocode/linux.json) · [Linux 运行时](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/kilocode.rs) · [注册表发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs)

旧聊天入口统一拒绝 ACP 绑定连接。共享修复 `5fe52fb082` 已改为按当前平台驱动和连接协议准入。Kilocode 共有驱动使用 `@ai-sdk/openai-compatible` 导入 Chat Provider，流式调用 `POST /v1/chat/completions`。主模型与辅助模型均锁到会话别名，私有回环只使用短期中继令牌。Linux 正式绑定仍要求受审启动驱动和隔离证据，现有受限启动器依赖 macOS Seatbelt。 [选模门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/mod.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [会话模型配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kilocode.rs) · [前序任务 29](../../mcp-acceptance/linux/kilocode.md)

- **绑定 API key**。Chat 到 Chat 符合驱动协议。双架构夹具预期正式网关在选模阶段按 `UnsupportedCli` 拒绝，推理上游请求数为零。受审 Linux 绑定入口就绪后，再验证会话锁、两轮回复、获批工具的同一调用 ID 与结果回放、取消和撤权后零新增请求。 [绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/kilocode.json)
- **ChatGPT GPT-6.1 Sol**。该连接提供原生 Responses，当前 Kilocode 绑定合同要求原生 Chat。夹具预期先命中同一个平台门控，推理上游请求数为零。正式入口具备后另行采集协议级拒绝回执。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)
- **本地配置 `cli_local`**。前序 Linux 探针使用隔离的 XDG 目录与合成 Chat 凭据，覆盖正式网关的全访问授权、两轮回复、取消和重启恢复。探针中的工具调用 ID 与结果回放属于独立 ACP 候选分支。两种架构的原生回环及获授权真实账户对照均待验。 [Linux 原生探针](../../../../../scripts/acp_skill_coexistence/kilocode_linux_acceptance.py)

## 统一回归

在两种非 root GNU 原生主机上分别记录 `rustc -vV` 的实际 host，并将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向仅含对应架构受管制品的无凭据暂存树。核对入口的 `--version` 和 SHA-256。绑定入口应精确命中 1 项，执行两个相互隔离的拒绝场景。CLI 本地对照沿用前序任务 29 的命令。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_kilocode_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_kilocode -- --ignored --exact --nocapture
```

本轮 Cargo、单元测试、红绿灯和实机均未运行，执行测试数为零。实际系统、Rust host、版本回显、源修订、退出码、请求协议、认证布尔值和分支结果待按架构记录。真实账户回执在已获授权的私有环境单独留存。
