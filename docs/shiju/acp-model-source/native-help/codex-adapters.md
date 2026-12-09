# Codex 等八项原生模型帮助核查

核查日期：2026-12-09。对应 `codex-adapters.json` 的八个稳定注册 key。仅编写只读帮助，不登录厂商账号、不执行厂商 CLI、不发起模型请求。文中“读取源码”指公开 npm 固定版本 tarball 的静态检查，不执行安装脚本；当前网站用来确认用户入口，固定发行源码和仓库证据用来限定适用范围。

## 共用执行主机和验收边界

操作应在实际启动 ACP 的网关主机、相同操作系统账户下进行。桌面主机可能不是网关主机。交互式终端的环境变量、配置根目录和目标项目必须与网关进程相符；修改终端环境不会自动更新已运行的网关进程。厂商凭据只通过官方登录或配置流程处理，不复制认证文件、不改变权限或工作区信任策略。

依据：[当前注册表](../../../../crates/libs/acp-agent-registry/src/agent_registry.rs)、[受控固定发行](../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)、[模型来源能力](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)、[Windows 逐代理合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/)。注册表的 `latest` 或范围启动后备不等于受控安装版；以网关诊断的真实入口和版本为准。

本组八项在非 Windows 的能力判定中均未被禁止 `cli_local`，不代表每个平台已有真实账号验收。Windows x86_64/aarch64 当前 `cli_local`：Copilot、Kilo、Qwen 为 true；Codex、Claude、Gemini、OpenCode、Pi 为 false。此处为静态生产合约快照，最终使用界面的来源可选状态和诊断结果。

安装成功仅说明受控入口可用，测试连接成功仅说明 ACP 握手；配置后应在来源可用的平台新建原生来源会话，发送“只回复 OK，不使用工具”，检查真实回复与会话模型选择。已有 `session_model` 的真实供应商回执不当作 `cli_local` 厂商登录验收；本轮不声称验证了真实账号、付费请求或跨平台行为。已登录 CLI 成功也不足以证明另一引擎或另一账户的 ACP 成功。

## codex

- 当前受控发行：`@agentclientprotocol/codex-acp` 2.13.0，`@openai/codex` 0.175.0；注册后备是 `npx -y @agentclientprotocol/codex-acp@latest`，实际入口以受控安装为准。Windows 合约仍是另一条 2.5.0 发行线且来源关闭，不能借用非 Windows 版本结论。
- 官方来源：[认证](https://learn.chatgpt.com/docs/auth)、[配置基础](https://learn.chatgpt.com/docs/config-file/config-basic)、[适配器](https://github.com/agentclientprotocol/codex-acp)、[固定适配器包](https://registry.npmjs.org/@agentclientprotocol/codex-acp/2.13.0)。认证文档支持终端登录及 API 凭据；配置文档说明 `CODEX_HOME`、`config.toml` 和项目配置层级。开发者文档旧域名本次跳到上述官方 Learn 地址，用户链接采用最终地址。
- 固定 tarball 的 `dist/index.js` 调用 app-server 的 `configRead` 读取 `model_provider`，并处理配置中的 provider、模型列表和默认模型；公开 README 列出 `CODEX_PATH`、`CODEX_CONFIG`、`MODEL_PROVIDER` 及 API Key 环境入口。底层 app-server 与终端登录必须指向同一配置根和预期引擎，因此正文不承诺桌面账号或独立安装 CLI 的状态自动生效。
- 仓库起点：[MCP 验收](../../../dev/acp/mcp-acceptance/codex.md) 是 2.5.0／0.165.0 的 `session_model`；[历史原生配置清单](../evidence/codex/manifest.json)、[原生来源回执](../evidence/codex/cli-local-formal.json) 是 Darwin arm64 真实 CLI 对本地夹具的配置读取证据。不能当作当前 2.13.0／0.175.0 的真实厂商账号或生产请求验证。
- 可进入卡片：`codex login`、同一 `CODEX_HOME`、配置默认模型及覆盖排查。未核实：当前固定新版的真实账号 ACP 请求、各供应商权限和跨平台完整登录；不提供固定模型名称或自动执行配置。

## claude

- 生产注册 `npx -y @agentclientprotocol/claude-agent-acp@^0.26.0`，本地候选 `claude-agent-acp`。运行时证据覆盖适配器 0.26.0／SDK 0.2.96／Claude Code 2.1.96，以及 0.31.0／SDK 0.2.119／Claude Code 2.1.119；Windows 合约为 0.31.0，原生来源关闭。范围依赖不应被描述成全平台固定同一引擎。
- 官方来源：[认证](https://code.claude.com/docs/en/authentication)、[模型](https://code.claude.com/docs/en/model-config)、[适配器](https://github.com/agentclientprotocol/claude-agent-acp)、固定包 [0.26.0](https://registry.npmjs.org/@agentclientprotocol/claude-agent-acp/0.26.0) 和 [0.31.0](https://registry.npmjs.org/@agentclientprotocol/claude-agent-acp/0.31.0)。当前 README 已涉及更新引擎要求，不将该要求倒推到上述旧版本。
- 两个固定包 `dist/acp-agent.js` 均使用 `CLAUDE_CONFIG_DIR`（默认 `~/.claude`）、`settingSources: ["user", "project", "local"]`，并以 `ANTHROPIC_MODEL`、`settings.model`、默认列表首项的顺序选模，随后调用 SDK `setModel`。0.31.0 的登录方法明确引导 `claude /login`。因此终端临时 `/model` 不能代替适配器默认配置；API 环境凭据与交互登录还须按官方认证优先级核对。
- 仓库起点：[MCP 验收](../../../dev/acp/mcp-acceptance/claude.md) 使用 `session_model` 和独立状态目录；[原生来源回执](../evidence/claude/cli-local.json) 是 Darwin arm64 0.26.0 对 Messages 本地夹具的真实 CLI 请求，证明原生路径未注入 SDK 设置，不证明用户订阅登录。
- 可进入卡片：`claude` 中 `/login`、API Key 官方流程、配置目录及环境/项目覆盖。未核实：用户账号实际认证优先结果、0.31.0 的厂商原生请求及跨平台登录；不声称独立 CLI 和 SDK 引擎版本相同。

## copilot

- 当前受控 `@github/copilot` 1.0.105；生产注册为 `copilot --acp --stdio`。Windows 原生来源开启，会话模型来源仍关闭；两个来源互不代用。
- 官方来源：[登录与组织 CLI 策略](https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/authenticate-copilot-cli)、[模型选择](https://docs.github.com/en/copilot/how-tos/copilot-cli/use-copilot-cli/choose-a-model)、[固定发行](https://registry.npmjs.org/@github/copilot/1.0.105)。文档确认 `/login`、组织 CLI 策略和模型权限；`/model` 选择按当前文档属于当前会话，不保证成为其他会话默认。
- 仓库起点：[MCP 验收](../../../dev/acp/mcp-acceptance/copilot.md) 使用私有 `COPILOT_HOME` 和 `session_model`；[固定发行记录](../evidence/copilot/cli-versions.json)、[原生来源回执](../evidence/copilot/cli-local.json) 验证 Darwin arm64 CLI 对本地夹具的原生配置读取。记录中的 `providers.json` 和 `settings.json` 是夹具上下文，不直接转录为用户 BYOK 教程。
- 可进入卡片：同一账户 `/login`、组织管理员授权、`/model` 列表与会话作用域、环境令牌排查。BYOK 当前文档能力与受控发行有版本条件，只引导对照安装版本官方说明。未核实：真实组织 OAuth、BYOK 厂商请求、Windows 真实账号端到端结果。

## gemini

- 当前受控 `@google/gemini-cli` 0.66.0，注册后备 `npx @google/gemini-cli@latest --experimental-acp`；本地候选 `gemini`／`gemini-cli`，ACP 参数 `--experimental-acp`。帮助不指导用户额外附加免审批或跳过信任参数。
- 官方来源：[认证](https://geminicli.com/docs/get-started/authentication/)、[配置](https://geminicli.com/docs/reference/configuration/)、[固定发行](https://registry.npmjs.org/@google/gemini-cli/0.66.0)。认证区分 Google 登录、Gemini API Key 与 Vertex AI；项目、位置、应用凭据和环境条件按所选方式核查。默认模型字段为 `model.name`，不能把登录成功推导为所有模型可用。
- 仓库起点：[MCP 验收](../../../dev/acp/mcp-acceptance/gemini.md) 的工具信任阻塞是 `session_model` 工具发现问题，不代表原生模型一律不可用；[配置清单](../evidence/gemini/manifest.json) 早期仅版本探针，后续 [原生来源回执](../evidence/gemini/cli-local.json) 已是 Darwin arm64 对本地兼容服务的真实 CLI 请求。夹具的特殊认证类型不是 Google OAuth／Vertex AI 登录验证，不进入用户步骤。
- 可进入卡片：启动 `gemini` 认证向导、`GEMINI_API_KEY`、`/model`、`.gemini/settings.json` 及认证方式排查。未核实：真实 Google／Vertex 账号请求和配额、其他平台登录；Windows 原生来源当前关闭。保留正常工作区信任流程。

## kilocode

- 当前受控 `@kilocode/cli` 7.8.18，生产后备 `npx -y @kilocode/cli acp`，本地 `kilocode acp`；受控验收使用 `acp --pure`。该发行 npm 同时提供 `kilo` 和 `kilocode`，正文用 `kilo` 配置、核对 ACP 的 `kilocode` 入口。
- 官方来源：[CLI 使用与命令表](https://kilo.ai/docs/code-with-ai/platforms/cli)、[固定发行](https://registry.npmjs.org/@kilocode/cli/7.8.18)。文档明确 `kilo` 中 `/connect` 连接供应商、`/models` 选模；不是 IDE 的凭据配置说明。
- 仓库起点：[MCP 验收](../../../dev/acp/mcp-acceptance/kilocode.md)、[固定发行与配置证据](../evidence/kilocode/cli-versions.json)、[原生来源回执](../evidence/kilocode/cli-local.json)。固定发行记录说明 `KILO_CONFIG`／`KILO_CONFIG_CONTENT`，本地夹具写 `XDG_CONFIG_HOME/kilo/kilo.json`、`provider` 和 `model`。Darwin arm64 已有真实 CLI 原生路径对本地服务的请求，不是用户 API Key 认证验收。
- 可进入卡片：Kilo 专属连接和模型入口、`kilo.json` 默认及作用域排查，不把 `OPENCODE_*` 或 OpenCode 的认证存储套给 Kilo。未核实：真实厂商账号及 Windows 原生账号请求；虽然 Windows 合约允许 `cli_local`，不能据此声称已验收厂商请求。

## opencode

- 当前受控 `opencode-ai` 1.19.5，生产入口 `opencode acp`，命令解析还可发现 `OPENCODE_BIN` 或用户安装目录。Windows 当前 `cli_local` 关闭。
- 官方来源：[ACP 与终端认证](https://opencode.ai/docs/cli/acp/)、[模型与项目可见性](https://opencode.ai/docs/models/)、[固定发行](https://registry.npmjs.org/opencode-ai/1.19.5)。ACP 文档明确先在终端 `opencode auth login` 再连接；模型文档要求模型启用且供应商在当前项目可用，`/models` 当前会话选择不修改配置默认值。
- 仓库起点：[MCP 验收](../../../dev/acp/mcp-acceptance/opencode.md) 是 `session_model`；[原生来源回执](../evidence/opencode/cli-local.json) 是 Darwin arm64 真实 CLI 对本地夹具请求。原生配置使用 OpenCode 的 `opencode.json` 和 `provider/model`；不能推定别的项目的供应商认证和可见性完全相同。
- 可进入卡片：`opencode auth login`、`/models`、配置默认与项目覆盖排查。未核实：真实供应商登录、Windows 请求；当前官网新增能力不自动作为 1.19.5 的保证。与 Kilo 的目录和认证严格区分。

## pi

- 当前受控 `pi-acp` 0.0.22，独立底层 `@mariozechner/pi-coding-agent` 0.73.1。注册后备 `npx pi-acp@^0.0.22`；同名 Pi 工具与 Oh My Pi（`omp`）不能混用。
- 官方来源：[适配器与限制](https://github.com/svkozak/pi-acp)、[固定适配器包](https://registry.npmjs.org/pi-acp/0.0.22)、[固定引擎包](https://registry.npmjs.org/@mariozechner/pi-coding-agent/0.73.1)。0.0.22 的 README 及 `dist/index.js` 明确启动 `pi --mode rpc --no-themes`，继承环境，工作目录用会话 `cwd`；引擎由 `PI_ACP_PI_COMMAND` 指定，默认 `pi`。认证探测读取 `PI_CODING_AGENT_DIR` 或 `~/.pi/agent` 下 `auth.json`。
- 引擎 0.73.1 的 README 提供 `/login` 和 `/model`；随包 `docs/settings.md` 定义 `defaultProvider`、`defaultModel`，项目 `.pi/settings.json` 覆盖全局 `~/.pi/agent/settings.json`；`docs/models.md` 定义 `~/.pi/agent/models.json`。据此能确认适配器背后的 Pi 读取相同账户与目录的原生配置。适配器的 `/model` 映射到客户端选择器，不把其他客户端界面描述成 ShiJu 界面。
- 仓库起点：[MCP 验收](../../../dev/acp/mcp-acceptance/pi.md) 是 0.0.22／0.73.1 受管补丁的 `session_model`，最终工具回执通过仍不等于原生登录；本组未找到 `evidence/pi/cli-local.json`，不虚构该证据。
- 可进入卡片：实际 Pi 引擎登录、配置默认、运行目录核对与新会话验证。未核实：真实订阅或 API Key 的 ShiJu `cli_local` 请求；Windows 合约关闭原生来源。上游 `--terminal-login` 会调用实际 Pi 命令，但本帮助不依赖 ShiJu 尚未确认的终端认证 UI。

## qwen

- 当前受控 `@qwen-code/qwen-code` 0.26.7；生产后备 `npx @qwen-code/qwen-code@latest --acp --experimental-skills`，本地 `qwen` 使用同样 ACP 参数。Windows 合约允许原生来源，但不当作真实账号验证。
- 官方来源：[模型供应商](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/model-providers/)、[固定发行](https://registry.npmjs.org/@qwen-code/qwen-code/0.26.7)。当前文档中 OAuth、订阅账号及 API 供应商有独立条件，不把新版默认模型、权益或新增字段推定为所有发行可用。
- 固定包 `chunks/acpAgent-C3CM2WHA.js` 从合并后的 `settings.merged.modelProviders` 加载注册表，保存模型选择时按作用域写配置；相关配置代码读取 `security.auth.selectedType`。文档说明 `modelProviders[authType]` 的模型、`envKey`、`baseUrl` 与环境凭据配合；项目配置优先级与选中的认证类型一起决定实际模型。正文保持 `/auth`、`/model` 交互入口，未给跨版本通用 JSON 模板。
- 仓库起点：[MCP 验收](../../../dev/acp/mcp-acceptance/qwen.md) 是 `session_model` 工具发现及限定目录复验；[原生来源回执](../evidence/qwen/cli-local.json) 是 Darwin arm64 真实 CLI 对本地夹具请求，不是 Qwen OAuth 授权或订阅额度验证。
- 可进入卡片：同账户认证向导、实际作用域 `.qwen/settings.json`、认证类型及环境凭据核对。未核实：真实 OAuth／订阅账号和跨平台模型请求，当前文档与 0.26.7 的全部字段等价性；不提供猜测的厂商 CLI 参数。

## 轻量验收

本轮仅检查两份本组产物：8 个 key 无重复，三语 `auth`、`model`、`verify`、`limit` 均非空；使用拒绝重复对象字段的 JSON 解析器检查格式，检查正文前后空白及行尾空白，检查本地相对链接确实存在。官方 HTTPS 页面人工核对内容和归属；npm 固定包读取只用于资料核查。HTTP 可达本身不计为认证或模型验证。

执行任务指定的 `python3 -c` 覆盖命令，结果 `8 entries checked`，退出 0。补充 JSON 重复字段、24 组译文标识一致性、本地链接及空白检查通过；暂存本任务两文件后的 `git diff --cached --check -- <本组 JSON> <本组 Markdown>` 退出 0。未运行单元测试、Cargo、实机或真实账号请求；集成验证留待后续统一执行。
