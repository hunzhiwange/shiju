# 任务 24 DeepAgents 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 24。任务 23 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6a3a49c359` 的 `.plans/2026-11-12-ACP缺失接入/23-DeepAgents-验收.md`。本项使用 `ACP_AGENT=acp-deepagents`、后端 `deepagents` 和目标 `acpdemo/deepagents/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/deepagents/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `deepagents` 受管安装、`acp-deepagents` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/deepagents/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。


## 2026-12-07 复验记录

### 开发网关与受管安装

- 第 23 项已归档，使用原 Rue.js 工作区，目标目录起初不存在。共享开发网关监听 `127.0.0.1:42617`，首轮 PID 86970 对应当前检出目录 `target/rust-slot-1/debug/shiju` 的监听文件。临时网关使用该槽位新构建的独立二进制副本。
- 项目已选用可推理的 `openai / chatgpt-token-sharing`。连接、提供商和模型清单均为 HTTP 200、curl 0；OpenAI 提供商目录授权 `gpt-6.2-sol`，默认 `/v1/models` 未列出。
- DeepAgents 安装状态由 false 变为 true，安装 HTTP 200、curl 0、7.201312 秒。受管目录为 `deepagents-0.1.42-model-source-v5`，npm 包 0.1.42，入口 `node_modules/.bin/deepagents-acp` 指向 `dist/cli.js`，合同中 6 项 SHA-256 全部匹配。后端 `/v1/acp-model-source/deepagents` 读回 `session_model: supported`。系统为 Apple 芯片 macOS，Node v24.22.3。

### 首个断点与复验修复

- 原会话首次 HTTP 200、curl 0、0.953519 秒，1 个 `chat.error`。选模拒绝 Chat → Responses，未得到 `selected_model`，推理和工具写入均为零。
- 接入已绑定的官方 OpenAI Token Sharing 路由后，原会话在 ACP 新会话阶段拒绝不符合受管合同的继承 MCP 配置。两次 HTTP 200、curl 0，分别耗时 4.315822 和 5.135560 秒，均以 1 个 `chat.error` 结束。第二次仅对当前预设临时指定空 MCP 列表，原会话仍保留创建时的继承配置，故归档原会话并以该预设新建会话。
- 替代会话 HTTP 200、curl 0、106.847817 秒，运行中读回 `connected=true` 和 `session_model / openai/gpt-6.2-sol`。账本有 1 次 OpenAI HTTP 200 及 7 次续轮 422；完成 3 个读取类工具事件，未写文件。SSE 以 1 个 `chat.error` 结束，轮次被标记为不可重放，会话已归档。
- 使用受管 CLI 和无真实授权的本地 Chat 夹具重现三工具续轮。请求给助手消息加上固定的 LangChain 图名称 `deepagents`，也在读工具结果上附带工具名称。网关仅在订阅中继中移除该固定助手名称，并按调用 ID 核验冗余工具名称；其他助手名称仍按严格协议拒绝。


### 最终会话与产物

- 新替代会话使用同一原提示，HTTP 200、curl 0、75.914731 秒。SSE 序号 1–91 连续，1 个 `chat.done`、0 个 `chat.error`，78 个工具状态事件和 3 次完成的写入。会话摘要读回 `acp-deepagents / deepagents` 与 `full_access=true`。运行中 `connected=true`，结束后连接释放，模型仍读回 `session_model / openai/gpt-6.2-sol`。账本有 7 条本会话 OpenAI HTTP 200，请求和响应模型都是 `gpt-6.2-sol`。
- `acpdemo/deepagents/` 下的 `index.html`、`main.tsx`、`README.md` 与三个完成工具的写入内容逐字节一致。已静态核对入口、仓库根 Vite 的 Rue 插件和本地 `@rue-js/rue` 别名、受控纯文本输入、非空白 Unicode 码点实时计数、`localStorage` 读写以及运行命令。未启动页面、运行浏览器或构建编辑器。
- 最终会话普通文件快照 6,089 → 6,094。目标外 Git 状态与基线一致，目标外摘要变化限 3 个 Git 忽略的 RustCodeGraph 数据库及运行文件。前几轮均无目标文件写入。

### 定向验证与恢复

- 两次 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 均退出 0。槽位 1 的两个缓存变量都指向 `/Users/xiangmin/worker/code/shiju/target/rust-slot-1`。最终临时网关 PID 93972，监听 `127.0.0.1:49953`，二进制 SHA-256 为 `b735f1dcf2210992fd588df1bf9019114d034159a9f3a467a166e1110a32ff71`。
- `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib managed_deepagents_subscription_requires_bound_official_responses` 退出 0，1 项通过。修复末轮运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib deepagents_subscription_replays_bound_responses_tool_history`，退出 0，1 项通过。覆盖绑定选模、流式与缓冲响应、工具回放、错误名称拒绝、加密推理回放、取消和连接修订隔离。Intel 和原生 Chat API key 回环仍待验证。
- 每次临时修改后均完成恢复。共享开发网关最终读回全部有效预设及项目连接等于基线，`acp-deepagents` 已停用并恢复继承 MCP，存储保留显式停用覆写。受管安装保留。最终临时网关和上一次临时网关退出 0，两个早期网关强制终止后退出 137，四个端口均已释放，Cargo 槽位锁已清理。
- 私有证据位于 `~/.shiju-harness-dev/acp-deepagents-subscription.IVgifDrd/`（0700），请求头文件为 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#deepagents-回执openai-订阅)
