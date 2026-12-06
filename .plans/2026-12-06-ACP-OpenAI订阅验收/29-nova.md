# 任务 29 Nova 订阅复验

先阅读 [公共执行规则](plan.md)。

批次 29。任务 28 已结束并恢复环境后执行。

状态：已阻塞

历史原请求来自 `498ff93866` 的 `.plans/2026-11-12-ACP缺失接入/28-Nova-验收.md`。本项使用 `ACP_AGENT=acp-nova`、后端 `nova` 和目标 `acpdemo/nova/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/nova/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `nova` 受管安装、`acp-nova` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/nova/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 脱敏回执

### 网关、受管安装和订阅

- 第 28 项已恢复。共有 macOS ARM 开发网关监听 `127.0.0.1:42617`，PID 91344，映射槽位 1 开发二进制 inode 138477450。本项使用同一账号和 Rue.js 项目。连接、目录、模型、安装状态、预设和来源能力接口均为 HTTP 200、curl 0。
- 项目已选 OpenAI `chatgpt-token-sharing` 且可推理。项目提供者目录列出 `gpt-6.2-sol` 和 `openai-responses`。通用 `/v1/models` 只列通用模型，订阅模型以项目提供者目录和会话实际读回为准。
- Nova 内置预设初始停用，已安装状态最初为 true，但当前受管合同的 `session_model` 能力初始拒绝。受管安装 API 返回 HTTP 200、curl 0、4.461355 秒。安装后 `session_model` 能力读回 supported。核对了 Nova 1.1.65 v3 的 `scripts/bin-wrapper.mjs acp` 与入口 SHA-256 `82f4ea07714bc0227d9c7206420acc1fdb41cd2f4a2886d1146db47af456119b`。

### 真实回合和阻塞

- 同一原用户提示和 `full_access=true`。首轮 HTTP 200、curl 0、0.645604 秒，SSE 1 个 `chat.error`，0 个 `chat.done`。会话读回 `acp-nova / nova`，模型为空。首个断点在选模，Nova 原生 Messages 与订阅 Responses 协议无法准入。
- 将 Darwin arm64 受管 Nova 限定到已绑定的官方 OpenAI Token Sharing，复用 Messages → Responses 工具历史及加密推理回放。修复后原会话 HTTP 200、curl 0、3.877234 秒，SSE 在新建 ACP 会话时受 MCP 安全校验阻拦。两项继承的 MCP 配置中，一项含环境覆盖。只为 Nova 预设临时选择空 MCP 清单，原会话已固化继承值，重试仍拒绝（HTTP 200、curl 0、2.661956 秒）。将原会话归档（HTTP 200），随后在同一项目开替代会话。
- 替代会话 HTTP 200、curl 0、3.777738 秒，SSE 1 个 `chat.error`，0 个 `chat.done`。读回 `acp-nova / nova`、`full_access=true` 及 `session_model / openai/gpt-6.2-sol`。原生回环探针确认 Nova 会同时发送 Bearer 与 `x-api-key`。绑定驱动改为仅用 `x-api-key`，保留中继的单凭据校验。原生探针和实际子进程环境均确认只配置该种凭据。
- 单凭据修复后在替代会话原样重放，HTTP 200、curl 0、5.350484 秒，仍为 1 个 `chat.error`、0 个 `chat.done`。随后在私有诊断网关同会话复验，HTTP 200、curl 0、4.140060 秒。闭集诊断记录 Nova 原生错误包含 consent、没有上游 HTTP 状态，本轮 Messages 中继入口也没有收到模型请求。诊断后读回绑定、权限和选模仍匹配。
- 重跑条件为取得有效、获授权的 Nova 同意记录，或完成 Nova 的原生同意流程。继续使用替代会话，复验期间只为 Nova 临时选择空 MCP 清单。当前没有 OpenAI 推理成功、工具写入或页面产物。

### 定向验证和环境恢复

- `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 经槽位 1 构建通过。两个 Cargo 缓存路径均为 `target/rust-slot-1`。含单凭据修复的开发二进制 SHA-256 为 `ab8b1985b05d5f1a0c1667e012ae5d97b161db9bbcf01bb4eda5526975b224ca`。临时诊断源码已撤回。
- 槽位 1 运行 `cargo test -j 1 -p llm-runtime --lib managed_nova_subscription_requires_bound_official_bearer_responses` 和 `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib nova_subscription_replays_messages_tool_results_on_bound_responses`，各命中 1 项并通过。中继测试首次使用通用供应商名发生 HTTP 422，改用与生产合同一致的 OpenAI 夹具后通过。未运行原生组合夹具、桌面编译、浏览器或页面构建。
- Rue.js 普通文件摘要排除 `.git`、`node_modules` 和 `target`，6,104 → 6,106。目录外 Git 状态一致，摘要差异限于四个 RustCodeGraph 忽略运行文件。目标目录始终不存在，静态页面检查无产物可验。
- Nova 预设读回已恢复停用并继承 MCP，所有有效预设及项目连接选择与基线相同。四个临时网关均退出 0，共有开发网关未重启。受管 Nova v3 安装由正式安装 API 完成并保留。
- 原始证据保存在本机私有目录 `~/.shiju-harness-dev/acp-nova-subscription.XOMziOwA/`，目录 0700，请求头文件 0600。
- 本任务代码、定向测试与连接矩阵已提交为 `57ae2c302c`。

### 继续执行时的授权核对

- 使用同一 v3 受管入口执行只读的 `nova consent status`，退出 0，明确读回 `Valid: No`、`Version/Granted/Expires: N/A`，原生 CLI 提示通过 `nova setup` 更新。检查了 Nova 全局状态、此前获授权的隔离目录和当前验收目录，未找到可复用的 Nova 同意文件。
- 原生检查要求会话数据收集同意。已请求提供有效的授权文件，或明示同意在本次隔离验收中记录该授权并关闭遥测、分析和错误报告。替代会话与已选模型保留。
- 槽位 1 重建正式开发网关，退出 0，SHA-256 为 `e100ed0d1d7e983c8c450d356e1bd47bae22f4ded78c14cc2c80797d69bda24e`。共有开发网关仍为原 PID，本轮未调整预设或项目连接。
