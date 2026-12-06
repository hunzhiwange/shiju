# 任务 13 iFlow 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 13。任务 12 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/13-iflow.md`。本项使用 `ACP_AGENT=acp-iflow`、后端 `iflow` 和目标 `acpdemo/iflow/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/iflow/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `iflow` 受管安装、`acp-iflow` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/iflow/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。


## 受管安装与订阅

- 使用原 Rue.js 工作区，目标目录起初不存在。桌面对应的开发网关为 PID 58890，监听 `127.0.0.1:42617`。项目已选用可推理的 `openai / chatgpt-token-sharing`，`/v1/provider` 中的 `gpt-6.2-sol` 为 active。`/v1/models` 返回默认模型目录，实际选模由会话读回和中继账本核实。
- 受管安装接口返回 HTTP 200、curl 0、0.007772 秒，安装前后均读回 true。实际使用 `iflow-0.5.19-model-source-v2/node_modules/.bin/iflow`，模型来源声明 Darwin arm64、版本 0.5.19，原生版本命令也为 0.5.19。受审入口摘要为 `55710b7cfea2e5aefebfe0acec4eaf3e647d34538ee5835a3d724a49853d1fa6`，引擎摘要为 `e8590e0e5923809928c2c831272fe4d05f917a13e95dfd862fb1c52c4634cd57`，均与合同一致。`acp-iflow` 是内置预设，基线停用。

## 同一请求的 SSE 终态

| 回合 | HTTP | curl 退出 | 秒 | 结果 |
| --- | --- | --- | --- | --- |
| 初次选模 | 200 | 0 | 0.722343 | 1 个 `chat.error`，选模拒绝 Chat → Responses，无推理和工具写入 |
| 接通中继后在原会话重试 | 200 | 0 | 272.685815 | 21 次订阅推理成功，3 次中继 502，以 `chat.error` 结束，仅创建空目标目录 |
| 原会话再次重试 | 200 | 0 | 142.834472 | 3 次中继 502，以 `chat.error` 结束，无文件写入 |
| 替代会话原请求 | 200 | 28 | 300.007344 | 达到客户端限时，保留最后事件 ID 159 |
| 同请求续传 | 200 | 0 | 117.631201 | 事件 ID 160–203，合并后 1 个 `chat.done`、0 个 `chat.error` |

- 原会话两次收到中继 502 后保留失败记录并关闭临时网关，再在空目标目录用原提示开替代会话。该请求用原 `x-vw-stream-request-id` 和 `Last-Event-ID: 159` 续传，响应仍为原替代会话。替代会话 `ses_24b7218aa0012KSigV38N3BWmB` 的运行及终态查询均为 HTTP 200、curl 0。绑定为 `acp-iflow / iflow`，`full_access=true`，选定 `session_model / openai/gpt-6.2-sol`，运行时 `connected=true` 且原生权限为 `partial`，终态 `connected=false`。该回合中继账本有 59 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。
- 修复将 Chat → Responses 接线限定在 Darwin arm64 已受管 iFlow 的已绑定官方 token sharing。网关校验 iFlow 采样及输出参数，按订阅协议使用上游默认值，保留已校验的工具调用和结果历史。iFlow 的非流式调用由网关将完整上游 SSE 转为 Chat JSON。原会话的中继 502 未在替代会话复现，远端原因未确定。临时诊断已从最终源码移除。

## 文件与页面检查

- `edit` 工具成功写入 `index.html` 和 `README.md`。静态核对 textarea、本仓库 Rue 浏览器产物的 import map、`watchEffect`、字素计数、`localStorage` 保存与读取，以及 Python 静态服务命令。提取内联 ES 模块执行 `node --input-type=module --check`，退出 0。
- iFlow 的 Chromium 工具验证本地 Rue 加载、输入和实时计数、刷新恢复、清空后刷新为空、禁用存储时仍可编辑、320px 无横向溢出。两次浏览器求值工具调用失败，随后取得相应页面状态。控制台记录一次 `/favicon.ico` 的 HTTP 404，浏览器页面与静态服务已关闭。
- 工作区普通文件快照从 6039 项增至 6041 项。目录外 Git 状态一致，唯一内容变化为 Git 忽略的 `.rustcodegraph/daemon.log`。期间启动的 Rue.js 索引守护进程已退出，新增 PID 文件已清理。

## 定向检查与恢复

- 串行使用 Rust 槽位 1，两个缓存路径均为本检出的 `target/rust-slot-1`。使用 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 编译网关，移除诊断后最终构建退出 0，二进制 SHA-256 为 `d4fc1e93cef985bf71c2fe79ef8c643a22daeef0fc9c8c2df14af8464e30eb81`。替代会话网关 PID 59772、端口 51681，二进制 SHA-256 为 `1bce07d0cfd11c1f37cdc2044d83fa9a6060f0bafbd48180f1c0a779f0f68a0c`。
- 使用槽位入口运行 `cargo test -p model-transport --lib --features test-support,tokio-util/rt subscription_replays_bound_responses_tool_history` 通过 5 项，`cargo test -p llm-runtime --lib iflow` 通过 10 项，`cargo test -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_fixture_contract -- --exact` 通过 1 项，均退出 0。较早的一次中继夹具标题匹配失败和一次运行时测试调用签名编译失败已修正并重跑。
- 原生 `acp_bound_macos_iflow -- --ignored --exact --nocapture` 命中 1 项，API key 场景在聊天阶段报告上游端点或模型不匹配，进程退出 101。用同一测试二进制及隔离环境单独执行未获准 Responses 对照，命中 1 项并退出 0，选模拒绝且推理请求为零。Intel 对照未运行。
- 预设恢复停用，项目订阅选择与基线一致，受管安装保留。三个临时网关均退出 0，使用的端口已闭合，开发网关仍为 PID 58890。私有证据目录为开发数据目录下的 `acp-iflow-subscription.IG9vGJCJ`，目录 0700，请求头文件 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#iflow-回执openai-订阅)
