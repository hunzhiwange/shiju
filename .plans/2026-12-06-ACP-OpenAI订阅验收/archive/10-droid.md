# 任务 10 Factory Droid 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 10。任务 9 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/10-droid.md`。本项使用 `ACP_AGENT=acp-droid`、后端 `droid` 和目标 `acpdemo/droid/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/droid/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `droid` 受管安装、`acp-droid` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/droid/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。


## 受管安装与连接

- 2026-12-06 使用原 Rue.js 工作区，`acpdemo/droid/` 起初不存在，无需私有副本。原开发网关为 `127.0.0.1:42617`，PID 58890。
- 受管安装之前列表报告 `droid=true`，模型来源为 `unsupported_cli`。受管安装 HTTP 200、curl 退出 0、29.978856 秒。Darwin arm64 的 1.9.0 v2 入口 `droid exec --output-format acp` 通过版本、签名和合约 SHA-256 核对。安装后 `session_model` 支持读回通过。
- 项目目录范围内已选用 `openai / chatgpt-token-sharing`，可推理，提供商目录的 `gpt-6.2-sol` 为 active。`/v1/models` 公布网关默认模型。项目连接选择保持原值。
- 修复使用独立回环网关。最终网关 PID 14611，监听 `127.0.0.1:49395`，二进制 SHA-256 为 `d69712178d459480d66b6e15d7b6e798407eab89a24b755eadf20c9079fce7dc`。

## 流式请求

| 回合 | HTTP | curl 退出 | 秒 | 结果 |
| --- | --- | --- | --- | --- |
| 新会话原提示 | 200 | 0 | 0.873926 | 1 个 `chat.error`。选模按协议拒绝，未写入 |
| 复用原会话验证协议转换 | 200 | 0 | 5.827054 | 会话选模成功，Droid 的默认温度触发 422，未写入 |
| 复用原会话验证采样处理 | 200 | 0 | 4.819013 | Droid 报原生会话不存在，原会话归档 |
| 替代会话原提示 | 200 | 28 | 300.010396 | 推理和只读工具成功，原生补丁多次拒绝新增文件 |
| 同一请求续传 | 200 | 0 | 20.817547 | 使用原流 ID 和 Last-Event-ID，收到 1 个 `chat.done`、0 个 `chat.error`，未写入 |
| 替代会话补充 Execute 指示 | 200 | 0 | 4.534803 | Droid 无法恢复原生会话，替代会话归档 |
| 新会话带 Execute 指示 | 200 | 0 | 81.248679 | 1 个 `chat.done`、0 个 `chat.error`。Execute 成功写入 3 个目标文件 |

- 中继复用官方订阅 Chat → Responses 转换和连接绑定。Droid 的原生合成回环证实两个请求都会带默认温度，工具续轮会重写调用与结果的 ID。对官方订阅移除固定默认温度，按完整历史和调用顺序匹配重编号的 ID。匹配后在绑定连接内恢复上游原 ID 和经验证的加密推理项。变更参数、取消与撤权的定向断言通过。
- 新增文件的原生补丁失败在独立合成回环也可重现。最终会话沿用订阅连接与模型，在原提示上补充改用 Droid 的 Execute 写入。会话摘要和 ACP 选项确认 `acp-droid / droid`、`full_access=true`、`session_model / openai/gpt-6.2-sol`。同会话账本记录 9 条 HTTP 200 成功推理，请求、响应模型均为 `gpt-6.2-sol`。

## 产物与环境恢复

- 实际写入 `acpdemo/droid/index.html`、`editor.mjs` 和 `README.md`。静态核对 import map 指向仓库自带的 Rue 浏览器 ESM、textarea 输入、基于 Unicode 字素的实时计数以及 `localStorage` 保存和恢复。页面、编辑脚本和 Rue 模块的静态 HTTP 检查均为 200，`node --check` 通过。浏览器交互未运行。
- 目标外 Git 状态与基线一致。普通文件摘要另有 5 个 Git 忽略的 `.rustcodegraph` 运行文件变化，包括 PID、日志和索引数据库。
- 项目订阅选择与预设恢复后同基线一致，Droid 预设停用，保留受管 v2，安装列表和模型来源与补齐 v2 后读回一致。临时网关和静态服务已关闭，检查确认无 Droid 子进程。三次诊断网关在等待退出超时后已终止，最终验收网关正常退出。原网关保持 PID 58890。
- 原始证据位于开发数据目录下 `acp-droid-subscription.NNOQluFU`，目录权限 0700，请求头权限 0600。脱敏记录保留在本卡和 [订阅回执](../../../docs/dev/acp/ACP验收.md#factory-droid-回执openai-订阅)。

## 定向检查

- 槽位 1 的 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均为仓库的 `target/rust-slot-1`。网关构建 `cargo build -p vw-cli --bin shiju` 通过，退出 0。
- `cargo test -p model-transport --lib --features test-support,tokio-util/rt subscription_replays_bound_responses_tool_history` 通过 2 项，覆盖 Droid 重编号、修改工具参数后不复用历史、取消、撤权，以及 OpenClaw 共用路径。
- `cargo test -p llm-runtime --lib managed_droid_subscription_requires_bound_official_responses` 通过 1 项。 `cargo test -p model-protocol --lib acp_bound_chat_responses_tool_roundtrip` 通过 4 项。
- `cargo test -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_fixture_contract -- --exact` 通过 1 项，包含更新后的 Droid 测试夹具校验。受管 API key 原生回环和 Intel 对照未运行。
