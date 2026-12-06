# 任务 31 Amp 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 31。任务 30 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `07d166bac0` 的 `.plans/2026-11-12-ACP缺失接入/30-Amp-验收.md`。本项使用 `ACP_AGENT=acp-amp-acp`、后端 `amp-acp` 和目标 `acpdemo/amp-acp/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/amp-acp/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `amp-acp` 受管安装、`acp-amp-acp` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/amp-acp/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。


## 2026-12-07 脱敏回执

### 开发网关与受管安装

- 任务 30 已归档并恢复。共有 macOS ARM 开发网关监听 127.0.0.1:42617，PID 91344，映射槽位 1 旧开发二进制 inode 138477450。项目提供者目录和选中连接读回 OpenAI `chatgpt-token-sharing`、可推理及 `gpt-6.2-sol`。初始 `acp-amp-acp` 为内置停用预设，安装为 false。
- 共享网关安装 POST HTTP 400、curl 0、1.260739 秒。以系统 Python 3.9 在私有暂存目录复现，`Path.write_text(newline=…)` 抛出 TypeError。原二进制用本机 Python 3.13 在临时开发网关经同一 API 安装 v5，HTTP 200、curl 0、1.448428 秒，用于记录修复前真实选模断点。兼容修复以 UTF-8 字节写入保留产物摘要。
- 最终 v6 由修复后的 API 安装，HTTP 200、curl 0、1.300058 秒，入口为本机开发网关受管树的 `node_modules/.bin/amp-acp`。桥接版本为 Amp ACP 0.12.0，固定 Worker 为 Amp 0.0.1778732631-gc5875c。入口、控制桥、启动器和 Worker 四项 SHA-256 匹配契约。最终 `session_model` supported、`cli_local` unsupported。

### 同会话重放与推理证据

- 原提示初次回合 HTTP 200、curl 0、1.563118 秒，1 个 `chat.error`、0 个 `chat.done`。原会话绑定 `acp-amp-acp / amp-acp`、`full_access=true`。首个聊天断点是 Amp Messages 与订阅 Responses 的选模协议门控。
- Apple 芯片受管 Amp 复用官方 Token Sharing 的 Messages 到 Responses 转换。原会话重放 HTTP 200、curl 0、5.570808 秒，选模读回 `session_model / openai/gpt-6.2-sol`，随后原生端报选定模型认证失败。Amp 向已接受 Messages API key 的绑定中继同时发送 Bearer 和 API key，触发单凭据拒绝。
- Amp 控制桥改为只发送 Bearer。原会话重放 HTTP 200、curl 0、6.071910 秒，Worker 报选定模型执行失败，无正常终态。固定 Worker 默认为 Claude 模型发出主动思考配置。仅在绑定的 OpenAI Token Sharing 路径将符合 Worker 合约的默认配置交由所选 Responses 模型处理，保留加密推理与工具历史。
- 最终原会话 HTTP 200、curl 0、69.980358 秒，SSE 1 个 `chat.done`、0 个 `chat.error`、14 个工具事件。summary 读回后端及权限，options 读回 `session_model / openai/gpt-6.2-sol`。同回合中继日志有 7 条 OpenAI HTTP 200，账本按会话标识核对到 7 条对应记录，请求和响应模型均为 `gpt-6.2-sol`。

### 定向验证

- `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 在槽位 1 构建成功，两个 Cargo 缓存路径均指向仓库的 `target/rust-slot-1`。最终网关 SHA-256 为 `1d1af64d945874e20006baaa524b3815fcdeeee6b3664659d5fffa64a3c1f674`。
- 槽位 1 的 `cargo test -j 1 -p llm-runtime --lib managed_messages_subscriptions_require_bound_official_bearer_responses` 退出 0，1 项通过。
- 槽位 1 的 `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib subscription_replays_messages_tool_results_on_bound_responses` 首次有 1 项合成用例因夹具输出上限返回 422。修正夹具模型上限后退出 0，Amp 和 Nova 共 2 项通过。
- `node --test patches/acp-model-source/amp-acp/local.test.mjs` 退出 0，9 项通过。Linux 派生产物和 Windows 候选补丁摘要通过静态核对，未运行 Linux 或 Windows 原生端。

- 槽位 1 的 `cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_fixture_contract -- --exact` 退出 0，1 项契约测试通过。

### Rue.js 产物和环境恢复

- 原 Rue.js 工作区的目标目录初始不存在。工具事件带有 `index.html` 和 `README.md` 的写入请求，编辑器有完成事件，两份文件均落盘。核对了 textarea、Rue 的 ref 和 watchEffect、实时非空白字数、localStorage 写入与恢复，以及静态服务器说明。import map 实际指向仓库内 `packages/rue/dist/rue.esm-browser.js`，所需导出存在，内嵌模块语法检查通过。未运行浏览器、页面构建或原生组合夹具。
- 普通文件 SHA-256 摘要排除 .git、node_modules、target，共 6110 → 6113，目标外差异为四个 Git 忽略的 RustCodeGraph 运行文件，目标外 Git 状态完全一致。
- 全部有效预设和项目订阅选择与基线一致，Amp 恢复停用并继承 MCP。全量配置读回仍有等效停用覆盖，以及与本次 ACP 请求无关的 WeCom 字段差异。Amp v6 受管安装按计划保留。四个临时网关退出 0，共有网关未重启。
- 证据保存在本机私有目录 `~/.shiju-harness-dev/acp-amp-subscription.qqkRY5ep/`，目录权限 0700，请求头权限 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#amp-回执openai-订阅)
