# 任务 37 Stakpak 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 37。任务 36 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6d6f1ed385` 的 `.plans/2026-11-12-ACP缺失接入/37-Stakpak-验收.md`。本项使用 `ACP_AGENT=acp-stakpak`、后端 `stakpak` 和目标 `acpdemo/stakpak/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/stakpak/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `stakpak` 受管安装、`acp-stakpak` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/stakpak/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 脱敏回执

### 受管安装与订阅选模

- 第 36 项已归档并恢复。使用原 Rue.js 工作区，目标初始不存在。为避免 Stakpak 把缺失路径当作文件读取，发请求前只预建空目标目录。开发网关 PID 91344 在本检出下监听本地 42617。项目已选中可推理的 OpenAI `chatgpt-token-sharing`，提供商目录包含 active 的 `gpt-6.2-sol`。
- 基线的连接、模型、安装、预设和来源 GET 均为 HTTP 200、curl 0。受管安装已存在，入口 `stakpak-0.3.88-model-source-v4/stakpak acp`。原生版本 0.3.88，启动器 SHA-256 `4bd47c48b5d0dd2524306ce968f2dced20abd7714ddbe5e7938972671b45b97e`，三个脚本摘要也匹配安装合同。读回 Darwin arm64 支持 `session_model`。基线预设停用并继承 MCP。

### 会话、推理与写入

- 首轮 HTTP 200、curl 0、0.761328 秒，SSE 一个 `chat.error`，受管选模在 ACP 启动前拒绝 Chat → Responses。修复仅在 macOS ARM 接通已绑定的官方 OpenAI Token Sharing 路由。原会话带继承 MCP 再试和切到临时空 MCP 后再试均未过初始化，分别耗时 4.424894、2.873372 秒，HTTP 200、curl 0，无上游推理。随后归档原会话并读回。
- 第一个替代会话以空 MCP 列表正常选模，首个推理被中继以 422 拒绝（HTTP 200、curl 0、3.606223 秒，SSE 一个 `chat.error`）。隔离的合成回环探针捕获首轮和同调用 ID 的工具回放请求，均携带 `temperature: 0.0`。在该订阅路由校验并移除此默认值。切换到修复网关后尝试复用会话，原生进程报告会话不存在（HTTP 200、curl 0、4.755063 秒，SSE 一个 `chat.error`，账本无新增上游推理）。归档并读回后用原提示新建会话。
- 最终 HTTP 200、curl 0、68.629960 秒，SSE 一个 `chat.done`、零个 `chat.error`。最终会话账本五条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。运行中读回 `acp-stakpak / stakpak`、`full_access=true`、`connected=true` 和 `session_model / openai/gpt-6.2-sol`。结束后 `connected=false`，模型选择仍可读回。
- 两条已完成的原生编辑对应 `acpdemo/stakpak/index.html` 和 `README.md`。静态核对 import map 解析到本仓库浏览器构建及其 `effect`、`signal` 导出。页面用 `textarea` 输入纯文本，实时统计非空白字数，启动时从 `localStorage` 恢复并在输入时保存。说明给出从仓库根目录启动本机 HTTP 服务及页面地址。未启动页面、运行浏览器或构建页面。

### 定向验证与恢复

- 通过 `scripts/cargo_slot.py` 在槽位 1 串行运行 `cargo build -p vw-cli --bin shiju`，两轮均完成，最终 SHA-256 为 `2cbada7a2fb2beabb16dd09715988df5ed59f022df655bd28e19bcbbc4f37821`。目标和构建缓存均在当前检出的 `target/rust-slot-1`。初轮包装 shell 使用了 zsh 只读变量，构建成功依据 Cargo 的 `Finished` 和实际启动的新产物确认。最终构建退出 0。
- `cargo test -p llm-runtime --lib managed_chat_subscriptions_require_bound_official_responses` 和 `cargo test -p model-transport --features test-support,tokio-util/rt --lib stakpak_subscription_replays_bound_responses_tool_history` 各通过 1 项，退出码均为 0。未运行原生组合夹具、桌面构建或全仓验证。
- Rue.js 工作区普通文件快照从 6125 项到 6129 项。目标外的差异仅为 Git 忽略的 `.rustcodegraph/` 日志与 PID 文件变化和两个 SQLite 临时文件新增。目录外 Git 状态一致。
- 有效预设恢复停用及继承 MCP。项目连接、安装状态、来源能力均与基线一致。配置存储留下等效的显式停用覆写，另观察到本轮未直接编辑的 `channels_config` 差异。两个临时网关退出 0，原共享网关仍监听。
- 私有证据置于开发数据目录的 `acp-stakpak-subscription.bksXcXLG/`，目录 0700，请求头文件 0600。编辑器产物留在原 Rue.js 工作区。

[订阅回执](../../../docs/dev/acp/ACP验收.md#stakpak-回执openai-订阅)
