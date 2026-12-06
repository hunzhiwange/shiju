# 任务 11 Goose 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 11。任务 10 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/11-goose.md`。本项使用 `ACP_AGENT=acp-goose`、后端 `goose` 和目标 `acpdemo/goose/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/goose/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `goose` 受管安装、`acp-goose` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/goose/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 受管安装和连接

- 使用原 Rue.js 工作区。目标目录起初不存在。macOS ARM 开发网关监听 `127.0.0.1:42617`，PID 58890。项目已选用 `openai / chatgpt-token-sharing` 且可推理，提供商目录里的 `gpt-6.2-sol` 为 active，`/v1/models` 公布网关默认模型。
- 受管安装 HTTP 200、curl 退出 0、233.754317 秒。安装前 `goose=false`，`session_model` 为 `unsupported_cli`。安装后读回 `goose=true`、`session_model` 可用。入口为 `goose-v1.57.0-model-source-v2/goose acp`。版本命令退出 0，返回 1.57.0，二进制 SHA-256 `b1548b4b371af755dbd0c16e2bac580e77e5eeae487007942c7ee42be6dbf6bf` 与受管回执一致，固定源码和补丁摘要与合约一致。

## 流式请求

| 回合 | HTTP | curl 退出 | 秒 | 结果 |
| --- | --- | --- | --- | --- |
| 新会话原提示 | 200 | 0 | 0.814549 | 1 个 `chat.error`，选模按协议拒绝 |
| 原会话验证订阅中继 | 200 | 0 | 64.758583 | 1 个 `chat.error`。真实推理及读取成功，辅助标题的 `reasoning_effort=low` 触发 422，主轮报告流解码错误 |
| 原会话复验强度转发 | 200 | 0 | 39.269494 | 1 个 `chat.error`，主轮仍报流解码错误。定向测试定位到路由能力检查在强度提取之前返回 422 |
| 原会话复验修复与写入 | 200 | 0 | 106.909744 | 1 个 `chat.done`、0 个 `chat.error`，5 次写入成功 |

- 网关只为 Darwin arm64 的受管 Goose 接入官方 token sharing 中继。独立校验并投射原生客户端的推理强度，复用现有加密推理与工具续轮。成功回合未复现流解码异常，早先异常的上游流原因未单独确认。
- 最终网关 PID 38790，监听 `127.0.0.1:56303`，二进制 SHA-256 `6632ab54d5257fb8f09d0f16589db248d46605290babc44568f307376fbd26a2`。复验辅助诊断只记录固定阶段，最终回合无诊断事件，临时探针已移除。
- 同一会话的摘要和 ACP 选项均 HTTP 200、curl 退出 0。读回 `acp-goose / goose`、`full_access=true`、`session_model / openai/gpt-6.2-sol`。终态查询的 `connected=false`。本轮账本有 6 条 OpenAI HTTP 200，实际请求与响应模型均为 `gpt-6.2-sol`。

## 产物、页面检查与恢复

- 实际写入 `acpdemo/goose/` 下的 `.gitignore`、`README.md`、`index.html`、`main.tsx` 和 `vite.config.mjs`。静态核对本仓库 `@rue-js/rue` 源码别名、textarea 输入、Unicode 字素计数、`localStorage` 保存和恢复、运行说明。配置文件的 `node --check` 通过。
- Goose 首次 Chromium 脚本工具返回失败，第二次 Chromium 脚本通过。实际覆盖纯文本输入、字素计数、空白与换行原样恢复、清空后刷新、文本不作 HTML 执行、存储被禁时的提示，以及页面异常数组为空。Vite 生产构建成功，在目标目录内增加两个 Git 忽略的构建文件。
- 目标目录外 Git 状态一致。普通文件摘要另有 5 个 Git 忽略的 RustCodeGraph 运行文件变化，包括 daemon 日志、PID 文件和索引数据库。Goose 预设已恢复为停用。项目订阅选择与基线一致，受管 v2 安装保留，原网关仍为 PID 58890。
- 专用网关与页面服务均已退出。一个早期排障网关退出超时后已终止，其余网关正常退出。无受管 Goose 子进程。原始证据位于开发数据目录下 `acp-goose-subscription.QOSGZw4r`，目录权限 0700，请求头权限 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#goose-回执openai-订阅)

## 定向检查

- Rust 网关构建与定向测试串行使用槽位 1。两个 Cargo 缓存变量均指向本检出的 `target/rust-slot-1`。 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 退出 0。
- 使用槽位入口执行 `cargo test -p model-transport --lib --features test-support,tokio-util/rt subscription_replays_bound_responses_tool_history`，退出 0，共 3 项通过。覆盖 Goose 强度校验、同连接工具历史、取消与撤权，同时覆盖 Droid 和 OpenClaw 共用路径。
- 使用槽位入口执行 `cargo test -p llm-runtime --lib managed_goose_subscription_requires_bound_official_responses`，退出 0，1 项通过。
- 使用槽位入口执行 `cargo test -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_fixture_contract -- --exact`，退出 0，1 项通过。原生 API key 回环与 Intel 对照未运行。
