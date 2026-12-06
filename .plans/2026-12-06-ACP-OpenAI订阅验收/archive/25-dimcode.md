# 任务 25 DimCode 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 25。任务 24 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `de1828f61a` 的 `.plans/2026-11-12-ACP缺失接入/24-DimCode-验收.md`。本项使用 `ACP_AGENT=acp-dimcode`、后端 `dimcode` 和目标 `acpdemo/dimcode/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/dimcode/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `dimcode` 受管安装、`acp-dimcode` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/dimcode/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 复验记录

### 开发网关、订阅与受管安装

- 第 24 项已收尾。使用原 Rue.js 工作区，`acpdemo/dimcode/` 起初不存在。共有开发网关监听 `127.0.0.1:42617`，PID 91344，监听进程映射当前检出目录的槽位 1 二进制旧 inode 138477450，网关日志为 `target/rust-slot-1/dev-run/task-history-gateway.log`。14682 对应已安装实例，本项请求均使用开发实例。
- 连接、提供商和模型清单均 HTTP 200、curl 0。项目已选用可推理的 `openai / chatgpt-token-sharing`，OpenAI 提供商目录授权 `gpt-6.2-sol`，适配器为 `openai-responses`。
- 初读安装状态为 true，命令指向系统包装器。受管安装 HTTP 200、curl 0、7.730686 秒。回读确认 v3 合同入口 `dimcode-0.5.28-model-source-v3/dim acp`，Darwin arm64、版本 0.5.28，原生二进制 SHA-256 `3bdc0e2ab4b04cfe366a0df3b5c997ae594816466d3a556e75176d3d9d14ebec` 与合同一致。`session_model` 读回 supported。

### 首个断点与复验

- 原会话 HTTP 200、curl 0、0.741766 秒，1 个 `chat.error`，首次选模拒绝 Chat → Responses。会话摘要已有 `acp-dimcode / dimcode` 和 `full_access=true`，无 `selected_model`、推理请求或写入。普通文件变化限两个已忽略的 RustCodeGraph 运行文件。
- 在无真实凭据的本机夹具捕获受管 DimCode 的流式 Chat 请求，确认使用 `stream_options.include_usage`，工具结果沿用调用 ID。macOS ARM 为受管 DimCode 接入已绑定的官方 OpenAI Token Sharing 中继，沿用规模校验、流式转换、连接修订隔离和加密推理项回放。
- 修复后优先复验原会话。HTTP 200、curl 0、3.204525 秒，网关拒绝 DimCode 不支持的 stdio MCP。仅将当前预设 MCP 选择临时设为空，再试原会话仍保留创建时的继承 MCP，HTTP 200、curl 0、3.144364 秒。两次均有 1 个 `chat.error`，推理和写入为零。原会话已归档并读回。
- 首个替代会话 HTTP 200、curl 0、90.686887 秒。运行中读回指定模型，账本有 12 条成功和 1 条流失败的 OpenAI HTTP 200。SSE 有 1 个 `chat.done`，步骤结束原因是 refusal，只创建空目标目录。使用同一会话续跑时，原生 `session/resume` 和 `session/load` 均找不到会话（HTTP 200、curl 0、5.109276 秒，1 个 `chat.error`，零推理）。该会话已归档并读回。

### 最终会话与产物

- 新替代会话使用同一原提示，HTTP 200、curl 0、73.655991 秒。SSE 序号 1–80 连续，1 个 `chat.done`、0 个 `chat.error`，步骤以 stop 结束，52 个工具状态事件含 3 次完成写入。会话摘要读回 `acp-dimcode / dimcode` 与 `full_access=true`。运行中 `connected=true`，结束后连接释放，模型仍读回 `session_model / openai/gpt-6.2-sol`。本会话账本确认 9 条成功的 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。
- `index.html`、`editor.js`、`README.md` 与三次工具写入逐字节一致。静态核对页面入口、import map、仓库 Rue 浏览器产物的 `effect` 和 `ref` 导出、纯文本输入、非空白字素实时统计、`localStorage` 保存及恢复、HTTP 服务和缺少浏览器产物时的构建命令。未启动页面、浏览器或编辑器构建。
- 最终普通文件快照 6,094 → 6,097。目录外 Git 状态与基线一致，摘要变化限三个已被 Git 忽略的 RustCodeGraph 数据库与运行文件。

### 定向验证与恢复

- 槽位 1 的两个缓存变量均指向 `target/rust-slot-1` 的绝对路径。通过 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 构建成功。最终临时网关 PID 2983，监听 `127.0.0.1:55594`，二进制 SHA-256 为 `4fb87665baaa08e957a34f06b336cd44d723d06e22ade1a5ff9a8fabc145adab`。
- 通过槽位运行 `cargo test -j 1 -p llm-runtime --lib dimcode_`，6 项通过。通过槽位运行 `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib dimcode_subscription_streams_bound_responses_and_replays_tool_history`，1 项通过，覆盖流式续轮、加密推理回放、取消及连接修订隔离。
- 通过槽位运行 `cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_dimcode -- --ignored --exact --nocapture`。命中 1 项，退出 101，原生 Chat API key 子用例在上游请求字段比对失败。直接复用该测试二进制复验整组，结果一致。单独试跑订阅正向子用例时，选模及上游路由通过，回复阶段因原生 `session/resume` 和 `session/load` 找不到会话而失败。最终 ARM64 订阅夹具保留缺工具能力的选模拒绝检查，单独运行命中 1 项并通过，推理为零。Intel 回环未运行。
- 共有开发网关最终读回全部有效预设和项目连接均等于基线，`acp-dimcode` 恢复停用和继承 MCP，受管安装保留。两个替代会话的网关退出 0，其余三个隔离网关强制结束后退出 137，五个端口均已释放。
- 私有证据位于 `~/.shiju-harness-dev/acp-dimcode-subscription.f6xxpjx0/`（0700），请求头文件为 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#dimcode-回执openai-订阅)
