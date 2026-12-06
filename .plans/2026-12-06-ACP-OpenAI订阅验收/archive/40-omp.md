# 任务 40 omp 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 40。任务 39 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `f3a90eef41` 的 `.plans/2026-11-12-ACP缺失接入/40-omp-验收.md`。本项使用 `ACP_AGENT=acp-omp`、后端 `omp` 和目标 `acpdemo/omp/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/omp/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `omp` 受管安装、`acp-omp` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/omp/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 脱敏回执

### 受管安装与选模

- 第 39 项已归档并完成环境恢复。本项复用原 Rue.js 工作区，初始目标目录不存在。开发网关 PID 91344 持续监听回环 42617。基线 CLI SHA-256 为 `838fc2bf298fde30062458c9563707f2df1c31c1fb1ad63f3b12e4e9f6c37897`。两次复验使用同一开发数据的独立回环网关，CLI SHA-256 依次为 `386a46bda4851985d155e2d2547084381cb385e3af0e14c3831af9810fc6efd5` 和 `51220d59a9510b956bb5dc8c284a29473347e211d6c38d5bb0b513f6a3eaeb9c`。
- 连接、提供商、兼容模型列表、安装、预设和来源查询均为 HTTP 200、curl 0。Rue.js 项目已选中可推理的 OpenAI `chatgpt-token-sharing` 连接。提供商目录的 `gpt-6.2-sol` 为 active，兼容模型列表未列出该模型。
- 受管安装从 false 变为 true。安装接口 HTTP 200、curl 0、22.397359 秒。读回 Darwin arm64 18.22.0 支持 `session_model`。受管入口为 `omp-18.22.0-model-source-v1/omp acp`，版本命令退出 0，Mach-O arm64 SHA-256 `d185113d63eba23925e5d70ab661a424b827c06c98f8e766c3bf4ad62ddaff9a` 与受审清单一致。

### 请求终态与工具写入

- 原提示首轮 HTTP 200、curl 0、0.768593 秒，SSE 一个 `chat.error`，选模阶段拒绝 Chat → Responses，推理账本零请求。接入已有的受管官方 OpenAI Token Sharing 中继，保留账户、端点、会话和模型能力校验。
- 第一次在同一会话重放，HTTP 200、curl 0、6.213627 秒，一个 `chat.done`、零个 `chat.error`。终态前的内容为 422，账本有 5 条 422，目标目录仍为空。私有本地合成回环取到原生请求字段，确认 OMP 带 `store=false` 和 `reasoning_effort`。合成回环脚本的单请求断言因 OMP 兼容性探测失败，清理检查同时遇到 macOS `ps` 不支持 `sid`。已复核探针无剩余监听。网关只在此受管订阅路径接纳 `store=false`，严格按所选模型目录校验 Chat 推理强度，并转为 Responses `reasoning.effort`。
- 第二次在原会话重放原提示，HTTP 200、curl 0、71.810982 秒，一个 `chat.done`、零个 `chat.error`。运行中读回 `acp-omp / omp`、`full_access=true` 和 `connected=true`，绑定 `session_model / openai/gpt-6.2-sol`。结束后连接已释放，绑定仍可重读。该轮新增 20 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。其中 5 条为主调用，15 条为成功的短探针。另有 5 条短探针 422，归因见下文。
- SSE 的 4 个编辑调用按调用 ID 配对为启动、更新、完成。每个写入内容均与对应的实际文件逐字节一致。

### 产物、定向验证与恢复

- `acpdemo/omp/` 新增 `index.html`、`main.tsx`、`vite.config.mts`、`README.md`。静态核对页面入口、仓库内 Rue 源码别名和共享 Vite 插件、文本输入时的非空白字素计数、同一 localStorage 键的保存与刷新恢复以及 README 启动命令。未运行页面、浏览器、页面构建或桌面构建。
- 槽位 1 串行执行 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 两次，均退出 0。执行 `python3 scripts/cargo_slot.py cargo test -p llm-runtime --lib managed_chat_subscriptions_require_bound_official_responses` 和 `python3 scripts/cargo_slot.py cargo test -p model-transport --features test-support,tokio-util/rt --lib omp_subscription_replays_bound_responses_tool_history`，各命中 1 项并通过。中继用例在协议接线后和字段修复后分别通过。目标与构建目录均为当前检出的 `target/rust-slot-1` 绝对路径。未运行完整原生平台夹具。
- Rue.js 普通文件摘要从 6131 项增至 6137 项。目标外 Git 状态一致，SHA-256 变化限于 5 个由 Git 忽略的 RustCodeGraph 运行文件。两次复验后均恢复 OMP 预设为停用、MCP 为继承。选中连接与基线一致，受管安装作为本项制品保留。两个临时网关均退出 0 且已释放回环端口，原开发网关继续监听。
- 原始证据保存在开发数据目录 `acp-omp-subscription.OZOmCd8M/`，目录权限 0700，请求头 0600。

### 成功轮 422 定向收尾（2026-12-07）

- 用原会话的账本记录 ID 对比 `retry.latest.json` 和 `wire.latest.json`，排除 05:14:41 的 5 条上一轮记录。成功轮新增的 5 条 422 分别出现在 05:17:28、05:17:34、05:17:42、05:17:53、05:18:28（北京时间）。每秒还有 3 条仅 20 输入 token 的成功短请求，每批之后各有 1 条上下文随工具续轮增长的主调用成功（8,761 至 22,059 输入 token）。四个写入全部完成，最终 SSE 为一个 `chat.done`、零个 `chat.error`，没有 422 文本。此前失败轮则把 422 写进 `chat.delta`，且没有产物。
- OMP 18.22.0 会在主调用前并发试探未验证的推理强度，把 422 记录为该候选不受支持，并禁止探针走客户端重试。主调用的强度回退是另一条分支，基于主请求的 HTTP 错误决定是否重发。本次账本显示 422 属于短探针批次，五次主调用均为 200。 [固定版探针](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/ai/src/thinking-probe.ts#L65-L178) · [固定版主请求回退](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/ai/src/providers/openai-completions.ts#L965-L995)
- 原生合成回环的 `native-shape.log` 确认 OpenAI Chat 探针会发 `reasoning_effort=minimal`，而当时模型目录只授权 `low / medium / high / xhigh / max`。中继在外发前按目录拒绝未授权值，网关日志没有上游订阅拒绝告警。证据指向这道预期校验，历史账本仅保存状态和用量，无法逐条核对 422 的原始字段值。
- 再次对同一原会话读取 summary 和 ACP options，均为 HTTP 200、curl 0。确认 `acp-omp / omp`、`full_access=true`、`session_model / openai/gpt-6.2-sol`，原连接已释放。探针拒绝未影响真实订阅续轮、工具写入或验收结论。本次为证据收尾，未改运行时代码，也未再发推理请求。脱敏时间线为同一私有证据目录的 `followup.redacted-timeline.json`。

[订阅回执](../../../docs/dev/acp/ACP验收.md#omp-回执openai-订阅)
