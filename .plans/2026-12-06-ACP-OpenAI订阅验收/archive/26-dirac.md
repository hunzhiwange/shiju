# 任务 26 Dirac 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 26。任务 25 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `308aff601b` 的 `.plans/2026-11-12-ACP缺失接入/25-Dirac-验收.md`。本项使用 `ACP_AGENT=acp-dirac`、后端 `dirac` 和目标 `acpdemo/dirac/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/dirac/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `dirac` 受管安装、`acp-dirac` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/dirac/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 复验记录

### 开发网关与首个断点

- 任务 25 已完成并恢复环境。使用原 Rue.js 工作区，`acpdemo/dirac/` 起初不存在。共有开发网关监听 `127.0.0.1:42617`，PID 91344，进程映射槽位 1 的旧 inode 138477450，日志为 `target/rust-slot-1/dev-run/task-history-gateway.log`。
- 连接、提供商和通用模型清单均 HTTP 200、curl 0。项目已选用可推理的 `openai / chatgpt-token-sharing`。提供商目录确认 `gpt-6.2-sol` 的适配器为 `openai-responses`，通用模型清单只返回 ShiJu 公共模型。
- Dirac 安装接口 HTTP 200、curl 0、2.591661 秒，安装状态前后均为 true。受管入口为 `dirac-0.5.24-model-source-v2/node_modules/.bin/dirac`，解析到 `dist/shiju-dirac.mjs`。实际版本 0.5.24，入口 SHA-256 为 `abbc5f72264b5bf4da8692a93bdcc27e4490d95a9a230632885d77da8fed2096`，与合同一致。能力接口读回 Darwin arm64 与 `session_model=supported`。预设为内置 `acp-dirac / dirac`，基线停用并继承 MCP。
- 原会话 HTTP 200、curl 0、0.654635 秒，1 个 `chat.error`，选模拒绝 Chat → Responses。会话摘要确认 `acp-dirac / dirac` 和 `full_access=true`，模型未绑定，账本和文件快照均零变化。

### 修复与复验

- 为 macOS ARM 上的受管 Dirac 接入已绑定的官方 OpenAI Token Sharing 中继。沿用工具能力及端点校验、流式转换和加密推理项回放。显式 Chat `reasoning_effort` 由现有模型能力校验后映射到 Responses。
- 经槽位 1 构建 `vw-cli --bin shiju`，退出 0。临时网关 PID 9326，监听 `127.0.0.1:60216`，二进制 SHA-256 为 `235e1ad9f0c8456a6feb540ec1a054df417d8634cf89e1dfe06b4a056d1a3a23`。
- 修复后复用原会话。HTTP 200、curl 0、4.582264 秒，Dirac 拒绝继承的 MCP 配置，报告只接受绝对路径的 stdio 入口且不接受环境覆盖。仅将当前预设 MCP 临时改为空列表后重试原会话，HTTP 200、curl 0、3.466619 秒。原会话保留创建时的 MCP 选择，两次均以 1 个 `chat.error` 结束，随后归档并读回。
- 替代会话沿用原提示和临时空 MCP。HTTP 200、curl 0、57.915399 秒。SSE 序号 1–98 连续，1 个 `chat.done`、0 个 `chat.error`，步骤以 stop 结束。会话摘要读回 `acp-dirac / dirac` 和 `full_access=true`。运行中 `connected=true`，结束后为 false，模型始终读回 `session_model / openai/gpt-6.2-sol`。用量账本按该会话对应的 Dirac 中继标识查询，确认 7 次 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。

### 文件与恢复

- Dirac 的三个完成写入事件对应磁盘上的 `index.html`、`main.tsx`、`README.md`。静态核对了页面入口、仓库 Vite 的 Rue 源码别名、纯文本输入、实时统计非空白 Unicode 码点、`localStorage` 读取与保存，以及运行命令。未启动页面、浏览器或页面构建。
- 普通文件快照 6,096 → 6,100。目标目录外 Git 状态一致，摘要变化限五个已忽略的 RustCodeGraph 数据库与运行文件。
- 临时网关与共有网关均读回有效预设、连接与基线一致。Dirac 恢复停用和继承 MCP，受管安装保留。临时网关退出 0，端口已释放。共有网关进程未重启。
- 原始证据存于本机 `~/.shiju-harness-dev/acp-dirac-subscription.aqsgwJIt/`（0700），请求头文件 0600。

### 定向验证

- 通过槽位运行 `cargo test -j 1 -p llm-runtime --lib managed_dirac_subscription_requires_bound_official_responses`，命中 1 项并通过。覆盖平台、官方端点及已绑定连接准入。
- 通过槽位运行 `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib dirac_subscription_maps_chat_effort_and_replays_bound_tool_history`，命中 1 项并通过。覆盖推理强度、加密推理回放、工具结果、取消与连接修订隔离。
- 通过槽位运行 `cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_dirac -- --ignored --exact --nocapture`，命中 1 项、两个隔离场景，退出 0。原生 Chat 完成两轮并通过取消和撤权，缺工具能力的订阅模型在选模阶段拒绝，推理零请求。

[订阅回执](../../../docs/dev/acp/ACP验收.md#dirac-回执openai-订阅)
