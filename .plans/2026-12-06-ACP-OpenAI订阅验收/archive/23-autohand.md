# 任务 23 Autohand Code 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 23。任务 22 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `308aff601b` 的 `.plans/2026-11-12-ACP缺失接入/22-Autohand-Code-验收.md`。本项使用 `ACP_AGENT=acp-autohand`、后端 `autohand` 和目标 `acpdemo/autohand/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/autohand/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `autohand` 受管安装、`acp-autohand` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/autohand/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 复验记录

### 开发网关、受管安装与选模

- 前一批 Vibe 已恢复。初次使用共有开发网关 `127.0.0.1:42617`，PID 50495 映射槽位 1 的旧 inode 137855888，沿用其启动摘要 `a80c9df85fe97b54d86b4a8a68397d42f0ec4996371c1449c0e97c115e23cbfa`。日志为 `target/rust-slot-1/dev-run/task-execution-gateway.log`。另一工作随后重启该共有实例，结束时 PID 76469 仍在监听。
- 使用原 Rue.js 工作区，目标目录起初不存在。连接、提供商与模型清单均为 HTTP 200、curl 0。项目已选用可推理的 `openai / chatgpt-token-sharing`，提供商目录含 `openai-responses` 和授权模型 `gpt-6.2-sol`。默认 `/v1/models` 未列出该模型。
- 初查普通安装状态为 true，但 `session_model` 返回 `unsupported_cli`。受管安装 HTTP 200、curl 0、2.366436 秒。复查 `session_model: supported`，使用 `~/.local/share/shiju/acp-runtime/autohand-0.9.11-model-source-v1/node_modules/.bin/autohand --acp`。原生版本为 `0.9.11 (46a28b16)`，固定制品四项摘要匹配。入口 SHA-256 为 `339bdb0c8f4f8b7f9076108434d910b2cd5e14f2593b48c0e5858e04e91950eb`。

### 首个断点与续轮修复

- 首轮 HTTP 200、curl 0、0.686229 秒。SSE 有 1 个 `chat.error`，在订阅模型协议准入时拒绝。无 `selected_model`、推理请求或工具写入。首轮前后 6,087 个普通文件摘要一致。
- 将 macOS ARM 上受管 Autohand 限于已绑定的官方 OpenAI Token Sharing Chat → Responses 中继。驱动按该路由接受由订阅端控制采样的模型，网关验证原生 Chat 温度值。非流式 Chat 请求使用网关缓冲后的 Responses 流。
- 原会话复验 HTTP 200、curl 0、3.692077 秒，SSE 在宿主审批门控结束。临时只将 `acp-autohand` 的 MCP 默认选择设为空后，在原会话重试仍得到同一门控错误，HTTP 200、curl 0、4.119825 秒。会话的服务端绑定保留创建时的默认项。归档原会话后创建替代会话，继续使用原提示、`full_access=true` 和原审批策略。
- 替代会话 HTTP 200、curl 0、20.806064 秒，选模读回成功。账本有 1 个推理成功，首个工具检索完成，随后的 Chat 工具结果转换拒绝 422，SSE 为 1 个 `chat.error`。固定版会在结果附上工具名称，修复复用网关已有逻辑，按调用 ID 验证该名称后转换，并回放中继保存的加密推理项。失败会话标记轮次不可重放，已归档。

### 最终会话、文件与恢复

- 槽位 1 的两个缓存变量指向 `target/rust-slot-1` 的绝对路径。两次 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 均退出 0。最终使用该槽位构建的私有二进制副本，SHA-256 为 `1f58f6be03fb2e2dba7822591a82876f19a702717ed6a0ec723f5bb7ca8e98cc`。最终隔离网关 `127.0.0.1:59884`，PID 81594，日志见私有证据 `final.gateway.log`。
- 原提示在新的替代会话返回 HTTP 200、curl 0、68.331311 秒。SSE 序号 1–61 连续，1 个 `chat.done`、0 个 `chat.error`，54 个工具状态事件、3 次完成的写入。会话摘要绑定 `acp-autohand / autohand` 和 `full_access=true`。运行时 `connected=true`，结束后连接释放，模型仍读回 `session_model / openai/gpt-6.2-sol`。账本按本会话中继标识读到 8 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`，另有 1 条请求取消记录。
- `index.html`、`editor.js`、`README.md` 与三个完成的工具写入逐字节一致。静态核对页面入口、import map、本仓库 Rue 浏览器产物及相应导出、纯文本输入、Unicode 字素实时计数、`localStorage` 保存和恢复，以及运行命令。未启动页面、运行浏览器或构建编辑器。
- 原生会话在目标外初始化 `.autohand/memory/index.json` 并追加 `events/LOG.jsonl`。按最终快照核对原生文件摘要后，已将本轮新建的 `.autohand` 目录移入私有证据。清理后，Rue.js 普通文件快照 6,087 → 6,091，目标外 Git 状态与基线一致，仅有 5 个 Git 忽略的 RustCodeGraph 运行文件存在摘要差异。
- 恢复请求 HTTP 200、curl 0。全量有效预设和项目订阅连接与基线一致，`acp-autohand` 恢复停用及继承 MCP，配置存储保留该内置预设的显式停用覆写。共享实例重启前后的全量配置另外观察到 `channels_config` 变化，本项配置请求限当前 ACP 预设。最终隔离网关退出 0；三个早期隔离网关须终止后退出 137，四个端口均已释放。原始证据留在 `~/.shiju-harness-dev/acp-autohand-subscription.S6WljEvm/`（0700），请求头文件为 0600。

### 定向验证

- `cargo test -j 1 -p llm-runtime --lib autohand_` 退出 0，10 项通过，包括绑定选模、温度边界以及既有私有配置、历史和挂载保护。
- `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib autohand_subscription_buffers_responses_and_replays_tool_history` 退出 0，1 项通过，覆盖非流式续轮、温度与工具名称校验、加密推理回放、取消和连接修订隔离。两条命令均通过槽位运行。原生 Chat API key 的独立端到端夹具仍待回归。

[订阅回执](../../../docs/dev/acp/ACP验收.md#autohand-code-回执openai-订阅)
