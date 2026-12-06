# 任务 18 Qoder CLI 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 18。任务 17 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/18-qoder.md`。本项使用 `ACP_AGENT=acp-qoder`、后端 `qoder` 和目标 `acpdemo/qoder/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/qoder/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `qoder` 受管安装、`acp-qoder` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/qoder/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 开发网关、受管安装与订阅

- 第 17 项已恢复。使用 Rue.js 原工作区，`acpdemo/qoder/` 起初不存在。复用桌面的授权范围与共享网关 PID 58890（42617），仅临时启用 `acp-qoder`。连接、供应商、默认模型、安装状态、预设与模型来源的初始查询均为 HTTP 200、curl 0。
- 项目已选中可推理的 `openai / chatgpt-token-sharing`，`/v1/provider` 标记 `gpt-6.2-sol` 为 active。默认 `/v1/models` 未列出该模型，使用会话和中继账本读回实际选模及推理。
- 初始受管安装为 true，模型来源拒绝 `session_model`。受管安装 POST 返回 HTTP 200、curl 0、3.549763 秒。核实 `@qoder-ai/qodercli@1.1.88`、`qoder-1.1.88-model-source-v3` 与 `.bin/qodercli --acp`，bundle 和会话模型桥 SHA-256 分别为 `a1f407619fbc3fcf771a2512c385ec318680b407dd1c113d45ec713cd20bd225` 和 `8f7e62c52c13a8ed8449a12a168b4bc9971538f80aaf494eb7924c554974eea8`，与制品合同一致。安装后 `session_model` 可用。

## 请求、会话与中继

| 请求 | HTTP | curl 退出码 | 秒 | SSE 和实际写入 |
| --- | --- | --- | --- | --- |
| 原提示 | 200 | 0 | 0.968747 | 1 个 `chat.error`，选模拒绝，零工具写入 |
| 协议接通后原会话重放 | 200 | 28 | 300.005025 | 原流超时，创建空目标目录 |
| 同请求 ID 与游标续传 | 200 | 0 | 46.391949 | 1 个 `chat.error`，Qoder 原生流终止 |
| 原会话续办 | 200 | 0 | 4.544444 | 1 个 `chat.error`，Qoder 原生会话 ID 无法恢复 |
| 替代会话重放原提示 | 200 | 0 | 259.285623 | 1 个 `chat.error`，重复原生流终止，未写入文件 |
| 保活诊断复验 | 200 | 0 | 132.496883 | 1 个 `chat.error`，同样终止，未写入文件 |
| 新会话分文件续办 | 200 | 0 | 66.959251 | 1 个 `chat.done`，0 个 `chat.error`，两次写入完成 |

- 首个断点是选模拒绝 Qoder 的 Chat → Responses。只为 macOS ARM 受管 Qoder 接通已绑定的官方 OpenAI Token Sharing，复用按连接修订隔离的工具历史与加密推理回放。首次仅查到 `session_model`，中继账本无该会话条目。接通后读回 `acp-qoder / qoder`、`full_access=true`、`session_model / openai/gpt-6.2-sol`。已尝试原生会话恢复并通过 HTTP 200 归档原会话与首次替代会话。
- 两次未发送转换流保活的复验分别记录 24 和 5 条成功的 OpenAI HTTP 200，请求与响应均为 `gpt-6.2-sol`，另有 5 和 6 条 HTTP 200 在流阶段失败。连续失败集中于约 31 至 37 秒，终态为 `acp prompt failed: terminated`。在 10 秒空闲 SSE 注释的诊断构建中仍然复现。撤回保活变更并归档该会话。最终在新会话沿用原提示和固定订阅模型，补充已有本地 Rue 模块的路径，要求逐文件直接写入。五条实际 OpenAI 中继均成功，HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。

## 定向检查

- 构建及定向检查通过槽位入口串行运行，槽位 1 的 `CARGO_TARGET_DIR` 与 `CARGO_BUILD_BUILD_DIR` 均为当前检出的 `target/rust-slot-1`。
- `cargo test -j 1 -p llm-runtime --lib managed_qoder_subscription_requires_bound_official_responses` 实际通过 1 项，退出 0。
- `cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_qoder -- --ignored --exact --nocapture` 在无凭据暂存的 v3 受管安装中实际运行 1 项，退出 101。原生 Chat API key 正向分支到达聊天阶段，在请求字段比对失败。该分支的工具往返断言保留，合成夹具不计为通过。

- `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib qoder_subscription_replays_bound_responses_tool_history` 实际通过 1 项，退出 0。核对工具调用、结果 ID、加密推理状态、取消以及过期连接修订拒绝。
- 最终 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 退出 0。隔离网关二进制 SHA-256 为 `310559b2da74e54f079367c9713450755a28e73c3e5d54aef3ba75064a72669e`。JSON 解析和 `git diff --check` 通过。

## 产物与页面检查

- Qoder 通过两个实际写入工具调用创建 `acpdemo/qoder/index.html` 和 `acpdemo/qoder/README.md`。静态核对 `textarea`、通过 import map 解析本仓库浏览器构建的 `@rue-js/rue`、Rue `ref/effect` 实时统计和 `localStorage` 保存与恢复。Node 内联模块语法检查通过。
- 按 README 从 Rue.js 根目录启动 Python HTTP 服务。页面入口与本地 Rue 模块均返回 HTTP 200，响应字节与本地文件一致。jsdom 复验输入、混合文本计数、读回草稿、清空及本地存储不可用反馈。Qoder 执行的 Node 探针首次失败，调整后退出成功。未运行真实浏览器。
- 普通文件摘要从 6,067 项增至 6,069 项。目标外 Git 状态一致，普通文件差异只剩受忽略的 `.rustcodegraph/daemon.log`。

## 环境恢复

- 删除预设覆写的请求返回 HTTP 400。显式恢复 `acp-qoder` 为停用后请求返回 HTTP 200，有效预设与项目订阅连接均与基线一致。保留显式停用覆写和受管安装。
- 五次临时网关监听均已关闭。一次原会话续办的网关等待退出超时后结束，退出 -9，其余退出 0。共享网关 PID 58890 继续监听，验收启动的 Python 服务、RustCodeGraph 守护进程和 PID 文件已清理。
- 原始证据保存在开发数据目录下的 `acp-qoder-subscription.dOF7MxBZ`，目录权限 0700，请求头权限 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#qoder-回执openai-订阅)
