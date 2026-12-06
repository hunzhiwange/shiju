# 任务 12 Hermes Agent 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 12。任务 11 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/12-hermes.md`。本项使用 `ACP_AGENT=acp-hermes`、后端 `hermes` 和目标 `acpdemo/hermes/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/hermes/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `hermes` 受管安装、`acp-hermes` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/hermes/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 安装与订阅连接

- 使用原 Rue.js 工作区，目标目录起初不存在。开发网关 PID 58890，监听 `127.0.0.1:42617`。项目已选用可推理的 `openai / chatgpt-token-sharing`，提供商目录中的 `gpt-6.2-sol` 为 active。`/v1/models` 本次返回网关默认模型目录。
- Hermes 装前为 false，模型来源报告 `unsupported_cli`。受管安装 HTTP 200、curl 退出 0、3.839122 秒。重查 Hermes 为已安装，`session_model` 为 supported。`acp-hermes` 为内置预设，基线停用。实际会话启动 `hermes-0.19.0-model-source-v3/bin/hermes acp` 的受管入口，ACP 读回版本 0.19.0，入口 SHA-256 为 `e66a196bceb0124acc9979a4187c8af49dbc48cb8c1cc67b482dfa32b9b33beb`。

## 同一会话复验

各轮均使用相同的原提示和会话，首次请求创建会话。

| 回合 | HTTP | curl 退出 | 秒 | 结果 |
| --- | --- | --- | --- | --- |
| 初次选模 | 200 | 0 | 0.717641 | 1 个 `chat.error`，Chat → Responses 在选模时被拒绝 |
| 接通订阅中继 | 200 | 0 | 22.865507 | 1 个 `chat.done`，工具读取已运行，账本有两次 422，目标为空 |
| 兼容非流式辅助调用 | 200 | 0 | 23.772756 | 1 个 `chat.done`，辅助请求通过，工具结果携带的重复函数名触发 422，目标为空 |
| 核对并移除重复函数名 | 200 | 0 | 153.715985 | 1 个 `chat.done`、0 个 `chat.error`，实际落盘 3 个文件 |

- Darwin arm64 的 Hermes 使用已绑定的官方 token sharing 中继。非流式辅助调用的上游 SSE 经完整校验后返回 Chat JSON。工具续轮先核对重复函数名，再按调用 ID 转换工具结果。临时诊断已移除。
- 会话 `ses_24b5a4f9d001Y11DnWgDBKtlgo` 终态读取 `ui/summary` 与 `acp-options` 均 HTTP 200、curl 退出 0。回读 `acp-hermes / hermes`、`full_access=true`、`session_model / openai/gpt-6.2-sol`。同会话早期成功连接时读到 `connected=true` 和权限状态 `partial`，终态为 `connected=false`。
- 最终网关 PID 49014、端口 61800，二进制 SHA-256 `f0bfcf48bc610dc8e9b1751c98de0562f6cf4889478b75a6d249b91bd9350b32`。同会话本轮中继账本有 13 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`，另有 1 条标记为 cancelled 的记录。

## 文件与页面检查

- SSE 记录 47 条工具事件，含 3 次写入调用。工具写入和最终快照一致，新增 `index.html`、`editor.mjs`、`README.md`。静态核对使用 import map 加载本仓库 Rue 浏览器构建，使用 textarea、`watchEffect`、Unicode 字素计数和 `localStorage` 保存与恢复。README 有 Python 静态服务启动命令。独立执行 `node --check` 通过。
- Hermes 的 Chromium 工具验证均退出 0，覆盖加载本地 Rue、实时字数、刷新恢复、清空后保持空值及禁用存储时继续编辑。一次页面请求记录 `/favicon.ico` HTTP 404。另一次工具回执明确记录无页面异常。浏览器临时目录已清理。
- Rue.js 普通文件快照从 6037 项增至 6040 项。目标目录外 Git 状态一致，普通文件仅 5 个 Git 忽略的 RustCodeGraph 运行文件有变化。预设恢复停用，项目连接选择与基线一致，受管安装保留。三台临时网关端口均闭合，前两台退出超时后终止，最终网关退出 0。原开发网关仍为 PID 58890。
- 本机私有证据目录为开发数据目录下的 `acp-hermes-subscription.vl3q86DQ`。目录权限 0700，请求头权限 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#hermes-agent-回执openai-订阅)

## 定向检查

- 串行使用 Rust 槽位 1。Cargo 两个缓存变量同指本检出的 `target/rust-slot-1`。最终 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 退出 0。
- `cargo test -p model-protocol --lib protocol_bridge_stream::tests::model_protocol_023` 通过 7 项，`cargo test -p model-transport --lib --features test-support,tokio-util/rt subscription_replays_bound_responses_tool_history` 通过 4 项。
- `cargo test -p llm-runtime --lib managed_hermes_subscription_requires_bound_official_responses` 与 `cargo test -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_fixture_contract -- --exact` 各通过 1 项。测试均经槽位入口运行并退出 0。原生 API key 回环及 Intel 对照待回归。
