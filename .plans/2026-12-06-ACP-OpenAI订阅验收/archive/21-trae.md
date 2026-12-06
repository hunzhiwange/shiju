# 任务 21 TRAE CLI 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 21。任务 20 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/21-trae.md`。本项使用 `ACP_AGENT=acp-trae`、后端 `trae` 和目标 `acpdemo/trae/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/trae/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `trae` 受管安装、`acp-trae` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/trae/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-06 首次复验

### 网关与受管安装

- 任务 20 已归档。复用开发网关 `127.0.0.1:42617`，PID 50495，入口为当前检出的 `target/rust-slot-1/debug/shiju`，SHA-256 为 `a80c9df85fe97b54d86b4a8a68397d42f0ec4996371c1449c0e97c115e23cbfa`，日志为 `target/rust-slot-1/dev-run/task-execution-gateway.log`。未重启网关，未运行 Cargo。使用 Rue.js 原工作区，目标目录起初不存在。
- 三个目录和连接接口均为 HTTP 200、curl 0。项目选中了可推理的 `openai / chatgpt-token-sharing`。`/v1/provider` 列出 `gpt-6.2-sol`，适配器为 `openai-responses`，支持工具调用，温度能力为 false。默认 `/v1/models` 未列出该模型。
- 安装状态最初为 true，模型来源接口却报告 `session_model: unsupported_cli`。在开发网关执行受管安装后，HTTP 200、curl 0、4.507010 秒，模型来源复查变为 `session_model: supported`。实际受管制品落在 `~/.local/share/shiju/acp-runtime/trae-0.121.3-model-source-v1/`，启动器和两个原生制品的三项 SHA-256 均符合合同。入口为 `traecli acp serve`，版本命令退出 0，读回 0.121.3。独立 ACP 连接诊断 HTTP 200、curl 0、0.807741 秒，结果为 `connected`。仅临时启用 `acp-trae`，启用和读回均为 HTTP 200。

### 原提示与协议阻塞

- 在受管安装复验通过后，按原提示新建会话。请求 HTTP 200、curl 0、1.345473 秒。SSE 依次出现 `chat.model_recovery`（`phase=stopped`）、`chat.failed_turn_persisted`、`chat.error` 各一次，`chat.done` 和 `chat.tool` 均为 0。首个聊天断点是选模准入，原错误为「此 ACP 不支持所选连接的模型协议，请更换模型或连接」。流已终止，失败轮已持久化。
- 同一会话的摘要、ACP 选项和用量账本均返回 HTTP 200、curl 0。摘要绑定 `acp-trae / trae`、`full_access=true`，`call_count=0`。ACP 选项为 `session_model`、`connected=false`，无 `selected_model`。会话账本内推理请求为 0。
- 结果符合 [macOS Trae 连接矩阵](../../../docs/dev/acp/model-connection-acceptance/macos/trae.md)。网关将 TRAE 的受管协议分派为 Chat，当前生产准入未允许它通过订阅桥接至 Responses。TRAE 启动驱动另外要求温度能力，当前指定模型不满足。首轮保持原模型、订阅连接和当时的准入规则。追加授权后的修复与复验见下文。

### 产物与恢复

- `acpdemo/trae/` 仍不存在，无工具写入、编辑器或运行说明，未执行页面检查。Rue.js 前后 Git 状态一致，排除 `.git`、`node_modules` 和 `target` 后，6,076 个普通文件的路径、权限和 SHA-256 均一致。
- 预设恢复请求 HTTP 200、curl 0，读回与基线同为停用，配置由缺省变为显式 `enabled=false`。全量预设和项目订阅连接读回一致。受管安装保留，共享开发网关继续监听。
- 原始回执位于本机私有目录 `~/.shiju-harness-dev/acp-trae-subscription.6sZytHIk/`（0700），请求头文件权限为 0600。首次失败和后续复验记录均保留在本任务卡。

## 授权扩展后的修复

- macOS ARM 的受管 Trae 接入已有的官方 OpenAI Token Sharing Chat → Responses 桥接。原生线缆探针确认 Trae 的 Chat 流未发送温度参数。订阅路径由上游管理采样，原生 Chat 模型仍须满足温度能力。复用现有连接修订隔离、认证、取消和撤权。
- 在原 ShiJu 会话重试，HTTP 200、curl 0、17.711174 秒，成功读回 `session_model / openai/gpt-6.2-sol`，但 Trae 收到 422。重启隔离网关后，同一会话的 native `session/resume` 返回方法不存在，`session/load` 返回会话不存在。失败轮次均已结束并保存，后续使用独立替代会话。
- 替代会话首个订阅 Responses 请求成功，随后工具续轮在 Chat 转换阶段返回 422。诊断确认 Trae 将流式工具调用的 `index` 带入完整消息。修复在受管订阅路径验证并移除这项分片元数据，继续按原调用 ID 转换参数和工具结果。

## 最终订阅复验

- 使用 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 编译，退出 0。槽位 1 的 `CARGO_TARGET_DIR` 与 `CARGO_BUILD_BUILD_DIR` 均为本检出的 `target/rust-slot-1` 绝对路径。复用相同配置和连接启动独立网关 `127.0.0.1:63416`，PID 65182，实际二进制 SHA-256 `6c6cc2ffd46b981469b24b33734e19ad2b3f78e50cec3b19b4dd8ef0372edeea`。
- 新建替代会话并原样发送任务提示。HTTP 200、curl 0、195.483281 秒。SSE 为 1 个 `chat.done`、0 个 `chat.error`、64 个工具事件，4 个编辑工具调用实际完成。会话读回 `acp-trae / trae`、`full_access=true`、`session_model / openai/gpt-6.2-sol`，执行中 `connected=true`。按替代会话的 Trae 中继标识核对账本，13 条记录均为 OpenAI HTTP 200 成功，请求和响应模型均为 `gpt-6.2-sol`。
- 实际新增 `acpdemo/trae/` 下的 `index.html`、`editor.js`、`vite.config.mjs`、`README.md`。静态检查确认页面入口、仓库内 Rue 源码别名、纯文本输入、Unicode 字素计数、`localStorage` 保存恢复和运行说明。Node 对入口脚本及 Vite 配置的语法检查均退出 0。
- 按 README 启动 Vite，独立无头 Chrome 实测 2 项通过，覆盖混合文本实时计数、同源刷新恢复、清空刷新及存储不可用时的继续编辑和提示。首次探针在页面加载完成前发出清空操作，加入导航完成等待后重跑通过。Vite 和临时 Chrome 已关闭。
- 最终任务轮的 Rue.js 普通文件摘要为 6,079 → 6,083。目标目录外 Git 状态一致，文件摘要仅有 3 个受 Git 忽略的 RustCodeGraph 数据库运行文件变化。
- 恢复临时启用返回 HTTP 200、curl 0，预设停用和项目订阅连接均与复验前读回一致。最终独立网关退出 0，共享开发网关仍监听 42617。诊断阶段一个独立网关关闭监听后仍未退出，终止已核实归属的子进程和网关后确认端口已释放。

## 定向验证

- `cargo test -j 1 -p llm-runtime --lib trae_` 实际通过 4 项。覆盖绑定的官方 Responses 准入、未受审入口拒绝和既有技能挂载。
- `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib trae_subscription_replays_bound_responses_tool_history` 实际通过 1 项。覆盖带分片索引的工具历史、无效索引、相同调用 ID、工具输出、加密推理回放、取消及连接修订变更。
- 通过槽位运行 `cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_trae -- --ignored --exact --nocapture`，编译通过，实际执行 1 项。现有原生 Chat API key 正向用例未捕获上游请求，整项退出 101，隔离重跑该用例得到相同结果。单独执行同一测试二进制中的 Responses 型 API key 拒绝用例，实际通过 1 项、退出 0、选模拒绝且推理零请求。订阅工具续轮和真实账号验收分别以中继定向测试与真实替代会话为准。

[订阅回执](../../../docs/dev/acp/ACP验收.md#trae-cli-回执openai-订阅)
