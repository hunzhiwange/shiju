# 其余八项 ACP 原生模型帮助核查

核对日期：2026-12-09。正文见 [additional-agents.json](../../../../crates/libs/desktop-settings-agents/src/acp_native_model_help/additional-agents.json)。本次只读取公开文档、固定发行包和仓库证据，没有执行厂商命令、登录、启动 ACP 或付费模型请求。

## 共用主机与证据边界

所有设置均在实际启动 ACP 的网关主机，以网关运行账户完成。命令名指该主机上与受控发行对应的 CLI；若 PATH 指向另一版本，应先核对安装诊断中的实际入口，再使用对应可执行文件。桌面主机、登录终端和网关服务可能不是同一账户或环境。终端 export 不会更新已经运行的网关或 ACP。配置修改后重新连接并新建会话；原生来源不可选时按现有来源能力处理，不修改启动或权限门禁。

[生产注册](../../../../crates/libs/acp-agent-registry/src/agent_registry.rs)、[固定发行契约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)、[来源能力](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) 为本次仓库基线。Windows 按 [独立平台合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/) 判定，不能用 macOS 验收替代。安装成功、ACP 握手成功与实际模型请求成功各是独立证据层级。

以下八项均从同名 `docs/dev/acp/mcp-acceptance/` 记录开始核查。这些历史真实模型轮次明确使用 `session_model`，即使经过厂商原生 ACP 也不是厂商账号 `cli_local` 的证明。本组未取得逐项厂商真实账号的 `cli_local` 请求证据，因此帮助只给配置及验证步骤，不声称已验证原生账号可用。新建原生来源会话后发送“只回复 OK，不调用工具”是用户后续验证动作，本次没有执行。

## autohand

- 基线：`autohand-cli@0.9.11`，注册与本地入口为 `autohand --acp`；不是单独的旧适配器。
- 官方依据：[固定版配置参考](https://github.com/autohandai/code-cli/blob/v0.9.11/docs/config-reference.md)、[固定版 README](https://github.com/autohandai/code-cli/blob/v0.9.11/README.md)、[已归档适配器迁移说明](https://github.com/autohandai/autohand-acp)。迁移说明明确 `autohand --setup` 和内置 ACP；README 列出 `/login`、`/model`。配置参考说明账号认证、供应商独立凭据、`~/.autohand/`、`AUTOHAND_CONFIG`、`AUTOHAND_HOME` 及模型设置。卡片不推荐安装旧适配器。
- [仓库验收](../../../dev/acp/mcp-acceptance/autohand.md) 的“配置边界”确认显式配置可优先于默认目录，受管会话模型会使用私有配置。故要求核对实际路径，不能将私有中继配置作为用户原生配置教程。
- 未核实：用户账号登录、各供应商余额及各平台的真实原生模型请求。官方账号与第三方供应商额度分开；不承诺免费额度或列出随上游变化的模型名。

## dimcode

- 基线：`dimcode@0.5.28`，本地 `dim acp`，npm 回退带固定版本。Darwin arm64 契约取 `dimcode-darwin-arm64` 原生包；发行 README 另列 Linux x64/ARM64、macOS Intel 和 Windows x64，不等于 ShiJu 全平台验收。
- [固定版本元数据](https://registry.npmjs.org/dimcode/0.5.28) 与 [固定包](https://registry.npmjs.org/dimcode/-/dimcode-0.5.28.tgz) 内 `package/README.md` 已读取。包内明确 `dim`/`dimcode` 等价、首次供应商设置、`/connect`、`/models`、`dim provider list`、`dim provider switch <id>`、`dim provider refresh-models` 和 `~/.dimcode/` 的 SQLite/JSON 存储。`dim auth login` 被标为云功能，故不混同供应商认证。
- 文档迁移核查：[原 ACP 地址](https://dimagent.com/en/docs/acp/) 此次返回建筑工程类产品页面；元数据无 repository/homepage 可建立新文档归属。npm 人类可读版本页浏览受限，发行元数据和归档可读取。JSON 因而省略 `doc_url`，不把无关页面或猜测的新域名放进卡片。
- [仓库验收](../../../dev/acp/mcp-acceptance/dimcode.md) 确认固定包原生 ACP 及受管会话模型补丁；HTTP/SSE MCP、stdio 门禁属于另一能力，不改变本组模型帮助。
- 未核实：替代官方配置网站的归属、厂商云登录及实际原生模型请求。没有从当前网站借用新版配置路径，也不建议直接修改 SQLite。

## dirac

- 基线：`dirac-cli@0.5.24`，`dirac --acp`；受管契约入口另有受审包装。
- [CLI 文档](https://github.com/dirac-run/dirac/blob/master/cli/README.md)、[固定包元数据](https://registry.npmjs.org/dirac-cli/0.5.24) 及其中的 [README 归档](https://registry.npmjs.org/dirac-cli/-/dirac-cli-0.5.24.tgz) 交叉核对。元数据的包名、版本、integrity 与契约相符。固定包 README 已包含 `dirac auth` 交互选供应商/模型/密钥、ChatGPT 为可选方式、同一个 `--config` 路径供 setup 和 ACP 使用，以及显式 `DIRAC_*` 覆盖持久默认值。
- [仓库验收](../../../dev/acp/mcp-acceptance/dirac.md) 的历史 `session_model` 请求与上述厂商认证是两条路径。帮助不要求 ACP 客户端实现浏览器或终端认证扩展，直接给主机终端设置入口。
- 未核实：每个供应商的当前授权、订阅权益和真实 `cli_local` 请求。提供环境变量名称而不把凭据放进可复制命令行或诊断日志。

## glm-acp-agent

- 基线：`glm-acp-agent@1.17.1`，命令 `glm-acp-agent`，无额外 ACP 子命令；是 stefandevo 的 TypeScript 代理。
- [项目](https://github.com/stefandevo/glm-acp-agent)、[固定包元数据](https://registry.npmjs.org/glm-acp-agent/1.17.1)、[固定归档](https://registry.npmjs.org/glm-acp-agent/-/glm-acp-agent-1.17.1.tgz) 已核对。包名、版本、integrity 匹配契约。归档 README 及 `dist/llm/credentials.js`、`dist/setup.js` 证明 `--setup`、`Z_AI_API_KEY` 优先于凭据文件，以及 `XDG_CONFIG_HOME` 下的 `glm-acp-agent/credentials.json`。
- 固定包说明 `ACP_GLM_MODEL`、`ACP_GLM_AVAILABLE_MODELS`、`ACP_GLM_BASE_URL`；默认模型是 `glm-5.3`，当前 main 文档已写 `glm-5.4`，因此正文不硬编码最新默认值。候选列表不授予 Coding Plan 权限，地区/端点及订阅仍需匹配。GitHub `v1.17.1` 网页入口未能读取，采用实际固定包而非假设 tag 存在。
- [仓库验收](../../../dev/acp/mcp-acceptance/glm-acp-agent.md) 是受审补丁、会话模型与工具路径证据，不是 Z.AI 真实密钥验证。
- 未核实：实际 Z.AI／智谱账号地区、套餐授权和原生请求；不承诺列表中的模型仍被套餐接受。

## mimo-code

- 基线：注册回退为 `@mimo-ai/cli@0.1.17 acp`，本地 `mimo acp`；受控原生构建包标识 `mimo`，固定源码提交 `3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564`。这些名称有不同角色，不能误用同名 npm 包代替。
- [官方固定源码 README](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/README.md) 明确首次引导、Xiaomi MiMo Platform OAuth、供应商列表和自定义端点；也记载 `/connect`、`mimo models`、模型选择器及 `mimocode.jsonc`。自定义供应商使用 `options.baseURL`、`options.apiKey`、`models`，顶层 `model` 为 `provider/model`，不是无条件只接受 MiMo 模型。
- 同一文件列出全局 `~/.config/mimocode/` 和项目 `.mimocode/`，`MIMOCODE_HOME` 影响路径。认证数据另在 XDG 数据目录，macOS 可为 `~/Library/Application Support/mimocode/`，Windows 按 `%LOCALAPPDATA%`；正文不引导复制 auth 文件。
- [仓库验收](../../../dev/acp/mcp-acceptance/mimo-code.md) 中代理自报 OpenCode 0.1.17 是派生实现，不意味着可用 OpenCode 的配置目录替换 MiMo 目录。
- 未核实：Xiaomi OAuth 登录、第三方账号权益及真实原生请求。终端目录可见不等于远端服务授权。

## nova

- 基线：Compass `@compass-ai/nova@1.1.65`，`nova acp`；与 Amazon Nova 或其他同名 CLI 无关。注册、受控契约和 [仓库共存证据](../../../dev/acp/mcp-policy-audit/coexistence/nova.md) 一致。
- [上游项目](https://github.com/Compass-Agentic-Platform/nova) 及 [固定独立发行包](https://registry.npmjs.org/@compass-ai/nova/-/nova-1.1.65.tgz) 已读取。包内 `package.json` 确认身份；README 给 `nova setup`、`/model`，`dist/cli.js` 的原生环境映射确认 `ANTHROPIC_API_KEY` 和 `COMPASS_MODEL`。继续追踪实际调用，SDK 虽支持 `ANTHROPIC_BASE_URL`，Nova 应用会显式传入 baseURL，因此正文不将该通用变量当成可靠端点入口。原生端点解析涉及自定义模型的 `baseUrl`，受控覆盖 `COMPASS_ANTHROPIC_BASE_URL` 只保留在本工程证据，不作为卡片操作步骤；正文采用 setup 和原生选模。
- [仓库验收](../../../dev/acp/mcp-acceptance/nova.md) 包含握手、受审安装、会话模型及 MCP 历史探针；[共存记录](../../../dev/acp/mcp-policy-audit/coexistence/nova.md) 同样使用指定会话模型。原生 Anthropic 兼容配置需匹配 Messages 协议和服务模型，而不是任意 OpenAI Chat 端点。
- 未核实：真实 Anthropic/Compass 账号、独立 CLI 与当前网关账户配置的一致性及各平台原生请求。setup 与 CLI `/model` 可操作，不构成 ShiJu 卡片自动登录或自动写配置的承诺。

## sigit

- 基线：受控 `@smbcloud/sigit@1.7.10`、`sigit --acp`，固定源码 `v1.7.10`；[固定 README](https://github.com/getsigit/sigit/blob/v1.7.10/README.md) 现列 `@getsigit/sigit` 分发，不能据此替换仓库固定身份。终端代理与桌面/移动应用是独立产品。
- [固定 provider.rs](https://github.com/getsigit/sigit/blob/v1.7.10/crates/cli/src/provider.rs) 的实际解析确认 `OPENAI_BASE_URL` 加 `OPENAI_API_KEY`，模型取 `SIGIT_MODEL`；也读取活动 `~/.config/sigit/providers.toml`，支持 `SIGIT_CONFIG_DIR`。凭据字段为 `base_url`、`api_key`、`model`，没有借用其他工具的配置格式。
- [固定模型选择实现](https://github.com/getsigit/sigit/blob/v1.7.10/crates/cli/src/models.rs) 支持本地模型发现/下载；`local_picker_items` 注释明确云 tiers 是交互 TUI 功能，不能把终端 `/models` 云选项当作 ACP 可选模型。无远端覆盖时可走本地，无需 API Key；仅登录云账号不等于已选择云模型。
- [仓库验收](../../../dev/acp/mcp-acceptance/sigit.md) 为 macOS 受审会话模型。当前 `non_windows_model_sources` 明确在 Linux 关闭 siGit `cli_local`；正文直接说明改选可用会话模型来源。Windows 仍由专用合约判定。
- 未核实：当前主机模型下载、硬件可用性、云账号和实际原生请求。没有建议通过登录或修改变量绕过 Linux 门禁。

## stakpak

- 基线：官方原生 `stakpak` 0.3.88、`stakpak acp`；注册明确不替换为同名 npm 包。
- [固定 README](https://github.com/stakpak/agent/blob/v0.3.88/README.md) 及 [固定 CLI 配置说明](https://github.com/stakpak/agent/blob/v0.3.88/cli/README.md) 已核对。运行 `stakpak` 的浏览器引导用于 Stakpak 账号凭据；原文也提供 `stakpak auth login` 非交互命令，但正文优先交互入口，避免命令行携带密钥。
- BYOK 示例在 `~/.stakpak/config.toml` 中用 `profiles.<name>`、`provider = "local"`、`model = "provider/model"` 和 `providers`。Anthropic/OpenAI/Gemini 的环境凭据分别是 `ANTHROPIC_API_KEY`、`OPENAI_API_KEY`、`GEMINI_API_KEY`。自定义 provider 使用 `type = "custom"`、`api_endpoint`；本地服务的 key 可选，不编造统一登录流程。活动 profile 的选择应沿用实际原生启动设置。
- [仓库验收](../../../dev/acp/mcp-acceptance/stakpak.md) 的真实模型轮次使用受控私有配置和会话模型；不证明用户原生 profile 已被当前运行账户读到。
- 未核实：Stakpak 托管账号、BYOK 密钥及各平台真实原生请求。登录、profile 配置、握手分别说明，不能用其中之一替代推理验证。

## 本组轻量验收

- 检查范围：八个注册 key 精确覆盖且无重复；简中、繁中、英文的 auth/model/verify/limit 均非空；JSON 对象字段无重复；两文件无行尾空白和缺失换行；本地相对链接归属可回查。
- 执行任务指定的 `python3 -c` JSON 覆盖检查（参数为 additional-agents.json 及上述八个 key），退出 0，输出 `8 entries checked`。
- 另用 Python 3 标准库 `json.loads(object_pairs_hook=...)` 检查重复对象字段，检查三语 auth/model/verify/limit、标识与路径一致性、前后空白和 Markdown 本地相对链接，退出 0，输出 `8 entries: unique fields, three locales, identifiers and paths, whitespace, local links checked`。
- 暂存本任务两文件后运行 `git diff --cached --check -- crates/libs/desktop-settings-agents/src/acp_native_model_help/additional-agents.json docs/shiju/acp-model-source/native-help/additional-agents.md`，退出 0，无空白错误。
- 以上为资料轻量审查，不是行为测试。本任务未运行单元测试、Cargo 或实机测试；后续统一回归补接线与集成验证。
