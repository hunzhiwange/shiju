# ACP 模型连接三平台回归矩阵

2026-12-02 静态汇总。正式注册表 42 个 key，覆盖 macOS、Linux、Windows 的 126 个组合与六个发布目标。252 个架构格均有已登记夹具，其中本次补齐的 16 格为无制品的选模拒绝覆盖。每行链接到原卡的安装合同、独立 `cli_local` 取证条件和定向命令。 [正式注册表](../../../../crates/libs/acp-agent-registry/src/agent_registry.rs) · [发布目标](../../../../dist-workspace.toml) · [网关回归入口](../../../../crates/vw-agent/tests/model_connections_end_to_end.rs)

- **受审记录／安装记录**表示夹具声明了受审入口或已安装入口及摘要。生产制品回读、原生运行和隔离待验。**缺制品**的现有场景均为启动前拒绝。受管正向所需的固定安装制品和隔离回执按各卡取证。
- **键**使用合成 API key，**订阅**使用合成 ChatGPT 连接。单协议表示客户端与候选上游一致，箭头显示客户端到候选上游的协议。拒绝场景预期上游零推理请求。重复的同类场景在单格合并，实际模型和断言见原卡。
- **回环待验**表示受管 `session_model` 正向用例已定义。正式 `cli_local`、受管原生回环、已授权真实账号、编译及版本握手分别留证。数字员工使用专用账号路径，外部模型与 ChatGPT 连接合同不适用，员工专用回环及账号仍待验。
- 本轮 Cargo 检查、编译、单测、红灯、绿灯、原生回环和真实账号验收均未执行。实际命中 0 项，退出码、实际协议与脱敏认证回执待采集。

## 共有接线与留卡恢复

- 共有解析器允许无制品的连接或选模拒绝场景。可能启动适配器的场景及员工专用路径要求制品。Linux aionrs、Harn、siGit 的拒绝入口已接通。Linux Corust ARM64 已接入 API key 与合成 ChatGPT 的选模拒绝，固定原版 ARM64 制品及受管隔离仍待原卡。
- Windows 的 `config/acp-runtime/windows` 隔离副本使用生产助手建立受保护 DACL，后续仍走生产发现。Windows 的无制品拒绝及暂存接线可独立于任务 6 的原生 ChatGPT 登录取证。待任务 6 的实际开放范围确定后，复核订阅连接阶段的拒绝预期。
- macOS aionrs、OMP、VT Code、Stakpak 的夹具将工作区与制品、HOME 及私有临时目录分开。aionrs 使用短暂存路径。VT Code 的非流式 Chat 用例检查 JSON、取消和工具回放。Stakpak 的一次性审批限于当前会话的固定只读探针，回放要求同一 ID 与探针标记。原生权限载荷、工具结果形状和缺失的 Intel 制品仍待各卡核对。
- macOS MiMo Code 与 Junie 使用同一暂存根下的独立 HOME 与工作区。受审制品和启动临时目录位于 HOME，Junie 的 Seatbelt 写入范围限于工作区与驱动声明的私有状态目录。Intel 两卡分别通过 API key 与合成 ChatGPT 验证选模门槛，预期零推理请求。ARM64 仍需验收受审产物、工具回放、取消、撤权和辅助请求。 [MiMo Code](macos/mimo-code.md) · [Junie](macos/junie.md)
- macOS OMP 已补受管会话重开和同 ID 工具回放断言，另有两架构 `cli_local` 对照。Apple 芯片支持通过受管 Chat → Responses 中继选用已绑定的官方 OpenAI 订阅。无工具能力模型在选模阶段预期拒绝且上游零请求。 [绑定准入](../../../../crates/libs/llm-runtime/src/prompt.rs)
- Linux Kilo Code、Goose、DeepAgents、Mimo Code、Stakpak 仍需各卡的受审制品或受管隔离和启动证据。Windows Codex、Claude、OpenCode、Copilot、Droid 等仍需按原卡补生产私有目录、进程隔离、模型或 MCP 转发与制品。单项所需条件见各行链接。
- macOS Codex 曾在具名 MCP 回环记录工具 ID 回放，OpenCode 有历史 Darwin ARM64 Chat 回环，OMP 有历史原生 Chat 与指定模型回执。当前网关、源码与制品的验收仍待补齐。 [Codex 历史回环](../mcp-policy-audit/coexistence/codex.md) · [OpenCode 原卡](macos/opencode.md) · [OMP 历史回环](../mcp-acceptance/omp.md)

当前已接通共有解析器的无制品原卡

- macOS [aionrs](macos/aionrs.md)、[amp-acp](macos/amp-acp.md)、[corust-agent](macos/corust-agent.md)、[cursor](macos/cursor.md)、[dimcode](macos/dimcode.md)、[droid](macos/droid.md)、[gemini](macos/gemini.md)、[grok](macos/grok.md)、[harn](macos/harn.md)、[hermes](macos/hermes.md)、[junie](macos/junie.md)、[kilocode](macos/kilocode.md)、[kiro](macos/kiro.md)、[mimo-code](macos/mimo-code.md)、[nova](macos/nova.md)、[openclaw](macos/openclaw.md)、[poolside](macos/poolside.md)、[qoder](macos/qoder.md)、[sigit](macos/sigit.md)、[snow](macos/snow.md)、[stakpak](macos/stakpak.md)、[trae](macos/trae.md)、[vibe](macos/vibe.md)、[vtcode](macos/vtcode.md)。
- Linux [aionrs](linux/aionrs.md)、[corust-agent](linux/corust-agent.md)、[harn](linux/harn.md)、[sigit](linux/sigit.md)。
- Windows [aionrs](windows/aionrs.md)、[amp-acp](windows/amp-acp.md)、[auggie](windows/auggie.md)、[claude](windows/claude.md)、[codebuddy](windows/codebuddy.md)、[codex](windows/codex.md)、[cortex-code](windows/cortex-code.md)、[corust-agent](windows/corust-agent.md)、[cursor](windows/cursor.md)、[deepagents](windows/deepagents.md)、[dimcode](windows/dimcode.md)、[dirac](windows/dirac.md)、[gemini](windows/gemini.md)、[goose](windows/goose.md)、[harn](windows/harn.md)、[hermes](windows/hermes.md)、[iflow](windows/iflow.md)、[kiro](windows/kiro.md)、[nova](windows/nova.md)、[openclaw](windows/openclaw.md)、[pi](windows/pi.md)、[poolside](windows/poolside.md)、[qwen](windows/qwen.md)、[sigit](windows/sigit.md)、[snow](windows/snow.md)、[stakpak](windows/stakpak.md)、[vibe](windows/vibe.md)、[vtcode](windows/vtcode.md)。
- Windows 已有受审暂存目录场景 [autohand](windows/autohand.md)、[copilot](windows/copilot.md)、[corust-agent](windows/corust-agent.md)、[droid](windows/droid.md)、[goose](windows/goose.md)、[grok](windows/grok.md)、[junie](windows/junie.md)、[kilocode](windows/kilocode.md)、[kimi](windows/kimi.md)、[mimo-code](windows/mimo-code.md)、[omp](windows/omp.md)、[opencode](windows/opencode.md)、[qoder](windows/qoder.md)、[stakpak](windows/stakpak.md)、[trae](windows/trae.md)、[vtcode](windows/vtcode.md)。

## 统一回归入口

在六种原生 Rust host 分别用 `rustc -vV` 核对架构。共有回归预期每主机精确命中 1 项。它检查全部 126 份夹具各有两个本平台架构，在 Windows 增验暂存 DACL，通过正式普通会话和生产受管中继对照 Chat 模型、授权端点和终帧，并检查错项目、错连接、错端点、过期修订、协议不匹配、取消与撤权。第三方适配器的原生启动和 Responses、Messages、Gemini 的正向回环由各卡入口验证。

macOS、Linux

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_cross_backend_regression -- --exact
```

Windows PowerShell

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_cross_backend_regression -- --exact
```

按原卡的精确用例名和特性执行 `-- --ignored --exact --nocapture`。有制品的用例通过 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 提供独立无凭据安装树，并核对相对入口、版本和摘要。

- macOS ARM64 优先复跑 `acp_bound_macos_mimo_code`、`acp_bound_macos_junie` 和 `acp_bound_macos_omp`。 [OMP 重开与本地对照命令](macos/omp.md)
- macOS Intel 复跑本次补齐的 15 个无制品入口。键为 `aionrs`、`amp-acp`、`corust-agent`、`dimcode`、`grok`、`harn`、`hermes`、`junie`、`mimo-code`、`nova`、`poolside`、`sigit`、`snow`、`stakpak`、`vtcode`。每个入口包含 API key 与合成 ChatGPT 的选模拒绝。
- Linux ARM64 复跑 `acp_bound_linux_corust_agent`。Linux aionrs、Harn、siGit 的两架构拒绝入口沿用原卡命令。 [Corust Linux](linux/corust-agent.md)
- Windows 两架构复跑 `acp_bound_windows_kilocode`、`acp_bound_windows_poolside`、`acp_bound_windows_qoder`。深度探针另查 Kilo Code、Qoder 拒绝选模后的会话状态，以及 Poolside 的原生协议和启动门槛。 [Kilo Code Windows](windows/kilocode.md) · [Poolside Windows](windows/poolside.md) · [Qoder Windows](windows/qoder.md)

记录实际 OS、Rust host、适配器版本与摘要、源码修订、命令、退出码、实测命中数、上游协议、脱敏认证布尔值及实际分支。登录、授权和真实推理另留脱敏回执。

## macOS

| 注册 key 和原卡记录 | `x86_64-apple-darwin` | `aarch64-apple-darwin` |
| --- | --- | --- |
| [`aionrs`](macos/aionrs.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 预期拒绝（协议） |
| [`amp-acp`](macos/amp-acp.md) | 缺制品<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（平台） | 受审记录<br>键 Messages 回环待验<br>订阅 Messages → Responses 真实工具回合通过 |
| [`auggie`](macos/auggie.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 预期拒绝（协议） |
| [`autohand`](macos/autohand.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 已接入 |
| [`claude`](macos/claude.md) | 安装记录<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（平台） | 安装记录<br>键 Messages 回环待验<br>订阅 Messages → Responses 预期拒绝（协议） |
| [`codebuddy`](macos/codebuddy.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环通过<br>订阅 Chat → Responses 回环和原会话均通过 |
| [`codex`](macos/codex.md) | 受审记录<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 受审记录<br>键 Responses 回环待验<br>订阅 Responses 回环待验<br>键 Responses → Messages 预期拒绝（协议） |
| [`copilot`](macos/copilot.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>键 Chat → Responses 预期拒绝（协议）<br>订阅 Chat → Responses 预期拒绝（协议） |
| [`cortex-code`](macos/cortex-code.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>支持绑定的 OpenAI 订阅 Chat → Responses |
| [`corust-agent`](macos/corust-agent.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>绑定 OpenAI 订阅支持 Chat → Responses |
| [`cursor`](macos/cursor.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 预期拒绝（协议） |
| [`deepagents`](macos/deepagents.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 实测通过 |
| [`dimcode`](macos/dimcode.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 实测通过 |
| [`dirac`](macos/dirac.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环通过<br>订阅 Chat → Responses 真实账户通过 |
| [`droid`](macos/droid.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>官方订阅 Chat → Responses 实测通过 |
| [`employee-acp`](macos/employee-acp.md) | 员工账号 · 专用 ACP；外部绑定不适用 | 员工账号 · 专用 ACP；外部绑定不适用 |
| [`gemini`](macos/gemini.md) | 缺制品<br>键 Gemini 预期拒绝（平台）<br>订阅 Gemini → Responses 预期拒绝（平台） | 受审记录<br>键 Gemini 回环待验<br>订阅 Gemini → Responses 支持流式文本和工具 |
| [`glm-acp-agent`](macos/glm-acp-agent.md) | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 预期拒绝（协议） | 受审记录<br>键 Chat 回环通过<br>订阅 Chat → Responses 真实账户通过 |
| [`goose`](macos/goose.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>官方订阅 Chat → Responses 已接通 |
| [`grok`](macos/grok.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 回环请求匹配待回归<br>订阅 Chat → Responses 真实账户通过 |
| [`harn`](macos/harn.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审制品<br>Chat 原生合成回环通过<br>订阅 Chat → Responses 真实推理已验证 |
| [`hermes`](macos/hermes.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>官方订阅 Chat → Responses 支持 |
| [`iflow`](macos/iflow.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待回归<br>官方订阅 Chat → Responses 实测通过 |
| [`junie`](macos/junie.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 真实账户通过 |
| [`kilocode`](macos/kilocode.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>官方订阅 Chat → Responses |
| [`kimi`](macos/kimi.md) | 安装记录<br>键 Messages 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 安装记录<br>键 Messages 回环待验<br>订阅 Responses 回环待验 |
| [`kiro`](macos/kiro.md) | 缺制品<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 受审记录<br>键 Responses 回环待验<br>订阅 Responses 回环待验<br>键 Responses → Messages 预期拒绝（协议） |
| [`mimo-code`](macos/mimo-code.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>绑定 OpenAI 订阅 Chat → Responses 已接入 |
| [`nova`](macos/nova.md) | 缺制品<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（平台） | 受审记录<br>键 Messages 回环待验<br>订阅 Messages → Responses 受管中继 |
| [`omp`](macos/omp.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>绑定 OpenAI 订阅 Chat → Responses 已接入<br>键 Chat 预期拒绝（模型能力） |
| [`openclaw`](macos/openclaw.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 回环待验 |
| [`opencode`](macos/opencode.md) | 安装记录<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 受审记录<br>键 Responses 回环待验<br>订阅 Responses 回环待验<br>键 Responses 预期拒绝（模型能力） |
| [`pi`](macos/pi.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 预期拒绝（协议） |
| [`poolside`](macos/poolside.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 选模通过 |
| [`qoder`](macos/qoder.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环请求字段比对失败<br>官方订阅 Chat → Responses 已接通 |
| [`qwen`](macos/qwen.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>键 Chat → Responses 预期拒绝（协议）<br>订阅 Chat → Responses |
| [`sigit`](macos/sigit.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 预期拒绝（协议） |
| [`snow`](macos/snow.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Responses 回环待验<br>键 Chat 预期拒绝（聊天） |
| [`stakpak`](macos/stakpak.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 支持（官方 Token Sharing） |
| [`trae`](macos/trae.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 支持（官方 Token Sharing） |
| [`vibe`](macos/vibe.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>键 Chat → Gemini 预期拒绝（协议）<br>订阅 Responses 预期拒绝（聊天） |
| [`vtcode`](macos/vtcode.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 已接通 |

## Linux

| 注册 key 和原卡记录 | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| --- | --- | --- |
| [`aionrs`](linux/aionrs.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`amp-acp`](linux/amp-acp.md) | 受审记录<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（平台） | 受审记录<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（平台） |
| [`auggie`](linux/auggie.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`autohand`](linux/autohand.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`claude`](linux/claude.md) | 安装记录<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（平台） | 安装记录<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（平台） |
| [`codebuddy`](linux/codebuddy.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`codex`](linux/codex.md) | 安装记录<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 安装记录<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） |
| [`copilot`](linux/copilot.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>键 Messages 预期拒绝（平台）<br>键 Chat → Responses 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>键 Messages 预期拒绝（平台）<br>键 Chat → Responses 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`cortex-code`](linux/cortex-code.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`corust-agent`](linux/corust-agent.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`cursor`](linux/cursor.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`deepagents`](linux/deepagents.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`dimcode`](linux/dimcode.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`dirac`](linux/dirac.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`droid`](linux/droid.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`employee-acp`](linux/employee-acp.md) | 员工账号 · 专用 ACP；外部绑定不适用 | 员工账号 · 专用 ACP；外部绑定不适用 |
| [`gemini`](linux/gemini.md) | 安装记录<br>键 Gemini 预期拒绝（平台）<br>订阅 Gemini → Responses 预期拒绝（平台） | 安装记录<br>键 Gemini 预期拒绝（平台）<br>订阅 Gemini → Responses 预期拒绝（平台） |
| [`glm-acp-agent`](linux/glm-acp-agent.md) | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 预期拒绝（协议） | 受审记录<br>键 Chat 回环待验<br>订阅 Chat → Responses 预期拒绝（协议） |
| [`goose`](linux/goose.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`grok`](linux/grok.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`harn`](linux/harn.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`hermes`](linux/hermes.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`iflow`](linux/iflow.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`junie`](linux/junie.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`kilocode`](linux/kilocode.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`kimi`](linux/kimi.md) | 安装记录<br>键 Messages 预期拒绝（平台）<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 安装记录<br>键 Messages 预期拒绝（平台）<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） |
| [`kiro`](linux/kiro.md) | 安装记录<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台）<br>键 Responses → Messages 预期拒绝（平台） | 安装记录<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台）<br>键 Responses → Messages 预期拒绝（平台） |
| [`mimo-code`](linux/mimo-code.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`nova`](linux/nova.md) | 安装记录<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（平台） | 安装记录<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（平台） |
| [`omp`](linux/omp.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`openclaw`](linux/openclaw.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`opencode`](linux/opencode.md) | 安装记录<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 安装记录<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） |
| [`pi`](linux/pi.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`poolside`](linux/poolside.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`qoder`](linux/qoder.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`qwen`](linux/qwen.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`sigit`](linux/sigit.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`snow`](linux/snow.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） |
| [`stakpak`](linux/stakpak.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`trae`](linux/trae.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |
| [`vibe`](linux/vibe.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>键 Chat → Gemini 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>键 Chat → Gemini 预期拒绝（平台）<br>订阅 Responses 预期拒绝（平台） |
| [`vtcode`](linux/vtcode.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（平台） |

## Windows

| 注册 key 和原卡记录 | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| --- | --- | --- |
| [`aionrs`](windows/aionrs.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`amp-acp`](windows/amp-acp.md) | 缺制品<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（连接） | 缺制品<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（连接） |
| [`auggie`](windows/auggie.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`autohand`](windows/autohand.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`claude`](windows/claude.md) | 缺制品<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（连接） | 缺制品<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（连接） |
| [`codebuddy`](windows/codebuddy.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`codex`](windows/codex.md) | 缺制品<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） | 缺制品<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） |
| [`copilot`](windows/copilot.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>键 Messages 预期拒绝（平台）<br>键 Chat → Responses 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>键 Messages 预期拒绝（平台）<br>键 Chat → Responses 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`cortex-code`](windows/cortex-code.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`corust-agent`](windows/corust-agent.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`cursor`](windows/cursor.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`deepagents`](windows/deepagents.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`dimcode`](windows/dimcode.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`dirac`](windows/dirac.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`droid`](windows/droid.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`employee-acp`](windows/employee-acp.md) | 员工账号 · 专用 ACP；外部绑定不适用 | 员工账号 · 专用 ACP；外部绑定不适用 |
| [`gemini`](windows/gemini.md) | 缺制品<br>键 Gemini 预期拒绝（平台）<br>订阅 Gemini → Responses 预期拒绝（连接） | 缺制品<br>键 Gemini 预期拒绝（平台）<br>订阅 Gemini → Responses 预期拒绝（连接） |
| [`glm-acp-agent`](windows/glm-acp-agent.md) | 受审记录<br>键 Chat 回环待验<br>键 Chat → Responses 预期拒绝（协议）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 回环待验<br>键 Chat → Responses 预期拒绝（协议）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`goose`](windows/goose.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`grok`](windows/grok.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`harn`](windows/harn.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`hermes`](windows/hermes.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`iflow`](windows/iflow.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`junie`](windows/junie.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`kilocode`](windows/kilocode.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`kimi`](windows/kimi.md) | 受审记录<br>键 Messages 预期拒绝（平台）<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） | 受审记录<br>键 Messages 预期拒绝（平台）<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） |
| [`kiro`](windows/kiro.md) | 缺制品<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） | 缺制品<br>键 Responses 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） |
| [`mimo-code`](windows/mimo-code.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`nova`](windows/nova.md) | 缺制品<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（连接） | 缺制品<br>键 Messages 预期拒绝（平台）<br>订阅 Messages → Responses 预期拒绝（连接） |
| [`omp`](windows/omp.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`openclaw`](windows/openclaw.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`opencode`](windows/opencode.md) | 受审记录<br>键 Responses 预期拒绝（平台）<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） | 受审记录<br>键 Responses 预期拒绝（平台）<br>键 Chat 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） |
| [`pi`](windows/pi.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`poolside`](windows/poolside.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`qoder`](windows/qoder.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`qwen`](windows/qwen.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`sigit`](windows/sigit.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`snow`](windows/snow.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>键 Responses 预期拒绝（平台）<br>键 Messages 预期拒绝（平台）<br>键 Gemini 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>键 Responses 预期拒绝（平台）<br>键 Messages 预期拒绝（平台）<br>键 Gemini 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） |
| [`stakpak`](windows/stakpak.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`trae`](windows/trae.md) | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 受审记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
| [`vibe`](windows/vibe.md) | 缺制品<br>键 Chat 预期拒绝（平台）<br>键 Responses 预期拒绝（平台）<br>键 Messages 预期拒绝（平台）<br>键 Chat → Gemini 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>键 Responses 预期拒绝（平台）<br>键 Messages 预期拒绝（平台）<br>键 Chat → Gemini 预期拒绝（平台）<br>订阅 Responses 预期拒绝（连接） |
| [`vtcode`](windows/vtcode.md) | 安装记录<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） | 缺制品<br>键 Chat 预期拒绝（平台）<br>订阅 Chat → Responses 预期拒绝（连接） |
