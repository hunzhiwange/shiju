# 多供应商八项原生模型帮助核查

核对日期：2026-12-09。对应只读资料：`crates/libs/desktop-settings-agents/src/acp_native_model_help/provider-config.json`。覆盖 deepagents、goose、hermes、omp、openclaw、snow、vibe、vtcode，共 8 项，每项简中、繁中、英文均有 auth、model、verify、limit。

## 共用执行位置和证据边界

配置应在实际启动 ACP 的网关主机、同一运行账户下进行；桌面主机不一定是网关主机。终端导出的变量只有被网关进程及其子进程继承才有效。所有向导和终端命令仅是说明，本次没有登录、写入厂商配置、启动 CLI 或请求模型。配置保存后重启相应 ACP，并在可选时新建原生来源（cli_local）会话，发送无工具的短提示；安装、ACP 握手和模型请求是三层不同证据。卡片诊断只证明其实际检查的层级。

OpenClaw 另有推理 Gateway：ShiJu 启动的 ACP 桥所在位置与 OpenClaw 推理进程所在位置也可能不同，Provider 凭据必须由后者读取。不得把 ShiJu 的 session_model 临时隔离目录当作用户的原生 profile。

生产依据为 [注册定义](../../../../crates/libs/acp-agent-registry/src/agent_registry.rs)、[受控版本清单](../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)、[能力判定](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) 和 [Windows 逐代理合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/)。非 Windows 能力代码没有关闭本组的 cli_local；这不等于安装完成或所有平台实测成功。Windows 本组已审项目的 cli_local=false，其他架构/项目 pending，均不得以厂商支持 Windows 推断 ShiJu 原生来源已开放。正文逐项给出这一限制，运行时仍以网关能力结果为准。

以下历史证据按当时版本和平台引用，不作为本次重新验收。除特别注明，真实 CLI 加本地模型服务夹具仅证明原生调用及配置读取，不能证明真实厂商账户、订阅和额度可用。MCP 挂载的成功或失败也不能替代原生 Provider 认证验证。

## deepagents

- 入口和版本：生产为 `npx -y deepagents-acp@0.1.42`，可发现 `deepagents-acp`；受控包为 npm JS 包、`dist/cli.js`，不是 Python `deepagents` CLI。
- 公开来源：[JS 包参考](https://reference.langchain.com/javascript/deepagents-acp)、[固定 npm 元数据](https://registry.npmjs.org/deepagents-acp/0.1.42)。本次读取元数据指向的发行 tarball 中 `README.md` 和 `dist/cli.js`，未执行包。参考页只证明包归属，具体命令以发行文件为准。
- 认证：固定 CLI 声明 ANTHROPIC_API_KEY、OPENAI_API_KEY；ACP authenticate 实现是 no-op，不能把认证声明解释为已完成网页登录。发行 CLI 没有独立配置文件读取入口，因此不提供 Python 配置目录或虚构的 login 命令。
- 选模：CLI 解析 `--model`/`-m`，默认 `claude-sonnet-4-5-20250929`，传给代理配置；`/status` 报告该配置模型。没有 session/set_model 处理器；帮助指导修改启动参数并新建进程/会话，模型格式不冒称通用 provider/model。
- 本地依据：[同名 MCP 记录](../../../dev/acp/mcp-acceptance/deepagents.md)、[原生接入记录](../../../dev/evidence/acp-onboarding-deepagents.md)。后者记录实际 OpenAI `--model gpt-4o` 加环境认证、原生来源同会话两轮/两个 HTTP 请求；Anthropic Messages 未在该证据中实测。后续 MCP 记录主要为 session_model，不混用。
- 未核实：当前真实厂商账号与所有 Provider 模型格式、独立配置文件、会话内切模。Windows 原生来源关闭；其他平台不由 Darwin arm64 记录外推。

## goose

- 入口和版本：`goose acp`，受控 v1.57.0。
- 官方来源：[固定发行](https://github.com/aaif-goose/goose/releases/tag/v1.57.0)、[CLI 分派](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose-cli/src/cli.rs)、[配置向导](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose-cli/src/commands/configure.rs)、[配置读取](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/config/base.rs)、[目录解析](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/config/paths.rs)。本次读取固定 tag 原始文件，确认 `goose configure`、Provider 选择和模型名输入；不存在把聊天斜杠命令当终端配置的步骤。
- 路径：GOOSE_PATH_ROOT 存在时使用其 `config/config.yaml`；否则走平台 app strategy。Linux 常见 `~/.config/goose/config.yaml`；macOS 使用保留的 Block/goose 应用目录，不能统一写成 Linux 路径。向导管理凭据，文件配置可被环境变量覆盖。模型是 GOOSE_PROVIDER 对应的 GOOSE_MODEL，不强加统一组合 ID。
- 本地依据：[MCP 记录](../../../dev/acp/mcp-acceptance/goose.md)、[模型来源说明](../evidence/goose.md)、[原生最终报告](../evidence/goose/cli-local-final.json)、[原生配方](../evidence/goose/manifest.json)。历史 Darwin arm64、真实 CLI + 离线模型服务覆盖 cli_local；其中禁 keyring 的 fixture/secrets.yaml 是验收配方，正文没有要求用户照搬。
- 未核实：本次未重新进行厂商认证、真实账号请求或其他平台运行；公开 Providers 文档地址此次工具访问失败，改以固定发行源码核实。Windows 当前合约原生来源关闭。

## hermes

- 入口和版本：`hermes acp`，PyPI `hermes-agent` 0.19.0（受控状态补丁）。
- 官方来源：[快速开始](https://hermesagent.com/docs/getting-started/quickstart)、[固定 PyPI 元数据](https://pypi.org/pypi/hermes-agent/0.19.0/json)。本次读取元数据所指官方 wheel 中的 `hermes_cli/main.py`、`hermes_cli/config.py`，核对 ~/.hermes/config.yaml、.env、HERMES_HOME、--profile 和 active_profile 的读取。GitHub 猜测的 v0.19.0 README 地址返回 404，未作为用户链接或能力依据。
- 认证/选模：公开 quickstart 确认 `hermes setup`、`hermes model` 的 Provider 登录/密钥及自定义 endpoint 向导。正文不照搬新文档新增的订阅权益、免费模型或 setup --portal。配置层使用 model.provider、default、base_url；由向导选择该供应商模型，不固定斜杠格式。
- 隔离边界：[来源说明](../evidence/hermes.md)、[配方](../evidence/hermes/manifest.json)、[cli_local 正式报告](../evidence/hermes/cli-local-formal.json)、[MCP 记录](../../../dev/acp/mcp-acceptance/hermes.md)。历史 Darwin arm64 的真实固定 CLI + 离线模型服务完成 8 次生成请求，原生来源保留原命令、环境及模型；客户端来源独立 HERMES_HOME。管理员配置可覆盖原生配置，不能引导删除或绕过。
- 未核实：本次没有真实账号请求；其他平台和当前订阅能力不由旧版证明。Windows pending，未开放原生来源。

## omp

- 入口和版本：受控独立 `omp acp`，18.22.0；注册 fallback 是 `npx -y @oh-my-pi/pi-coding-agent@18.22.0 acp`。不是 `pi-acp`。
- 官方来源：[固定 README](https://github.com/can1357/oh-my-pi/blob/v18.22.0/README.md)、[固定 ACP 实现](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/coding-agent/src/modes/acp/acp-agent.ts)、[目录函数](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/utils/src/dirs.ts)、[认证存储](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/ai/src/auth-storage.ts)。本次逐一读取，确认终端 `/login`、`/model`、`omp setup`，`models.yml`、`config.yml` 的 modelRoles.default，以及 ACP `#toModelId` 使用 `${model.provider}/${model.id}`。
- 路径/profile：默认 ~/.omp/agent；PI_CODING_AGENT_DIR 可覆盖，PI_CONFIG_DIR、OMP_PROFILE/PI_PROFILE 和 --profile 也影响目录，Linux 还有 XDG 迁移路径。固定 dirs.ts 的 getAgentDbPath 指向 agent.db（设置及认证 SQLite）；不借用 Pi 的 auth.json/models.json 说明，不要求用户直接编辑凭据数据库。
- 本地依据：[同名 MCP 记录](../../../dev/acp/mcp-acceptance/omp.md)。它记录受控 18.22.0、独立协议探针和后续 session_model 三轮；不能据此声称真实厂商账号 cli_local 已成功。
- 未核实：本次未执行终端向导、原生厂商请求或所有 profile/平台组合。正文以向导和重启原生会话提供下一步。Windows 两架构虽有受审安装，原生来源仍关闭。

## openclaw

- 入口和版本：`openclaw acp`（注册 fallback `npx openclaw acp`），受控 npm 2026.10.10、openclaw.mjs。
- 官方来源：[ACP Bridge](https://docs.openclaw.ai/cli/acp)、[Provider 概念](https://docs.openclaw.ai/concepts/model-providers)、[固定 CLI 参考](https://github.com/openclaw/openclaw/blob/v2026.10.10/docs/cli/index.md)、[固定模型命令](https://github.com/openclaw/openclaw/blob/v2026.10.10/docs/cli/models.md)。本次读取页面及固定源码，确认 ACP 桥将会话交给 OpenClaw Gateway、configure、models list/set/status、provider/model-id 与 profile 规则。默认 ~/.openclaw/openclaw.json，--profile 通常隔离到 ~/.openclaw-<name>，显式 OPENCLAW_CONFIG_PATH/OPENCLAW_STATE_DIR 须另核对。
- 认证/选模：交互终端 `openclaw configure` 在推理进程的账户/profile 配置 Provider；`models set` 修改默认模型。已有会话模型覆盖和实际 Gateway 配置加载须单独检查。`models status` 不默认发起模型请求，不用 --probe 冒充只读本地检查；正文未要求 token 出现在 argv 中。
- 本地依据：[来源说明](../evidence/openclaw.md)、[原生报告](../evidence/openclaw/cli-local.json)、[MCP 记录](../../../dev/acp/mcp-acceptance/openclaw.md)。历史 Darwin arm64 固定版 cli_local 通过真实 Bridge/Gateway 和离线模型服务完成 10 次请求；离线验收自己拥有临时 Gateway，而产品原生来源不会替用户自动创建它。客户端来源的 owned Gateway 与原生来源分开。
- 未核实：真实用户 Gateway 的地址、账号、认证 profile 及模型权限；本次没有启动 Gateway 或变更服务。Windows pending，不开放原生来源。

## snow

- 入口和版本：snow-ai 0.9.14、bundle/cli.mjs，执行 `snow --acp`；与 Snowflake Cortex Code 无关。
- 官方来源：[Snow CLI](https://github.com/MayDay-wpf/snow-cli)、[固定配置说明](https://github.com/MayDay-wpf/snow-cli/blob/a9eba5f9062afbf639829b4992e90a986924f519/docs/usage/en/02.First%20Time%20Configuration.md)。本次读取 README、当前配置说明及固定提交版本；正文采用固定提交可证实的交互设置，不引入新版本的命令控制面。
- 认证/模型/profile：终端启动 snow → API and Model Settings → profile → Base URL、API Key、Request Method、Advanced Model、Basic Model。配置退出保存；模型列表失败可手动输入服务端 ID。默认 ~/.snow/config.json 与 ~/.snow/profiles/，避免旧 ~/.snowcli；SNOW_CONFIG_DIR 存在时以其为准。OpenAI Chat/Responses、Anthropic、Gemini 请求类型和 URL 版本必须匹配。
- 本地依据：[来源说明](../evidence/snow.md)、[固定配方](../evidence/snow/manifest.json)、[正式回归](../evidence/snow/formal-regression.json)、[原生协议记录](../evidence/snow/native-protocols.json)、[MCP 记录](../../../dev/acp/mcp-acceptance/snow.md)。Darwin arm64 原生来源真实固定 CLI + 离线模型服务证据与 session_model 分开，协议夹具不证明真实供应商额度。
- 未核实：当前账号、服务端目录及其他平台；两个模型都须有访问权限。Windows pending，不开放原生来源。

## vibe

- 入口和版本：mistral-vibe 3.0.4；`vibe` 是交互入口，`vibe-acp` 是生产协议入口，受控补丁不等于较新上游能力。
- 官方来源：[配置参考](https://docs.mistral.ai/vibe/code/cli/configuration-reference)、[固定 README](https://github.com/mistralai/mistral-vibe/blob/v3.0.4/README.md)。本次核对 `vibe --setup`、~/.vibe/.env、环境优先级和项目 .vibe/config.toml 优先；[[providers]]/[[models]]、active_model、allowed_models 也有下列固定版配方支持，不将最新参考页所有字段当作旧版能力。
- 认证/模型：Mistral 向导保存 key，其他 Provider 的 api_key_env_var 对应实际环境变量。Provider name 与模型 provider 匹配，模型 name 是 API ID，alias 是 active_model 使用的别名；VIBE_HOME 如有设置须和 ACP 一致。正文不让用户向 ACP stdio 输入终端 --setup 参数。
- 本地依据：[来源说明](../evidence/vibe.md)、[固定配方](../evidence/vibe/manifest.json)、[正式回归](../evidence/vibe/formal-regression.json)、[MCP 记录](../../../dev/acp/mcp-acceptance/vibe.md)。历史 Darwin arm64 有原生来源真实固定 CLI + 离线模型服务生命周期；后续 MCP 结果另有工具/答复边界，不能替代认证证据。
- 未核实：当前真实 Mistral/第三方账号与新版本网页登录能力。Windows x86_64 受审安装的 cli_local=false，aarch64 pending。

## vtcode

- 入口和版本：`vtcode acp`，0.183.0；注册设置 VT_ACP_ENABLED、VT_ACP_ZED_ENABLED，但帮助不要求用户改产品开关或权限。
- 官方来源：[固定 README](https://github.com/vinhnx/VTCode/blob/0.183.0/README.md)、[固定入门](https://github.com/vinhnx/VTCode/blob/0.183.0/docs/user-guide/getting-started.md)、[配置字段](https://github.com/vinhnx/VTCode/blob/0.183.0/docs/config/config_field_reference.md)、[目录与优先级](https://github.com/vinhnx/VTCode/blob/0.183.0/docs/guides/user-data-directories.md)。本次读取，确认 `vtcode secret add <provider>`、`vtcode login openai`、终端 `/model`，以及 [agent].provider/default_model。
- 配置位置：项目 vtcode.toml 与 .vtcode 状态；全局使用平台目录，Linux 常见 ~/.config/vtcode，支持 XDG。`vtcode --version` 显示实际路径。系统、旧 VTCODE_HOME、用户、项目/工作区、显式 VTCODE_CONFIG_PATH/--config、内联与运行时覆盖按优先级合并；不统一写成旧 ~/.vtcode。
- 本地依据：[MCP 记录](../../../dev/acp/mcp-acceptance/vtcode.md)、[原生接入记录](../../../dev/evidence/acp-onboarding-vtcode.md)。MCP 记录中的真实模型和受控补丁主要验证 session_model；本次没有取得真实厂商账号 cli_local 请求证据，因此只给已核实入口及新建原生会话的验证步骤。
- 未核实：用户平台的安全存储实际后端、账号权限、项目覆盖和原生模型请求。本次不要求 vtcode init（会写项目文件）。Windows 受审 x86_64 入口的 cli_local=false，aarch64 pending。

## 本任务轻量检查

- JSON 覆盖命令使用编号任务规定的 Python 标准库断言：退出 0，输出 `8 entries checked`；逐 locale 必填 auth/model/verify 非空。
- 额外 Python 标准库检查退出 0，输出 `8 unique keys; duplicate JSON fields, whitespace, 24 locale records and local source links checked`，覆盖重复 JSON 字段、重复 key、行尾空白、末尾换行及上述本地来源链接存在性；人工复核三语标识、命令的终端/ACP 归属、凭据占位值和平台限制。
- 提交前对且仅对本任务两文件执行 `git diff --cached --check -- crates/libs/desktop-settings-agents/src/acp_native_model_help/provider-config.json docs/shiju/acp-model-source/native-help/provider-config.md`，退出 0、无输出。不运行单元测试、Cargo、桌面构建或实机/账号测试；资料聚合与卡片接线由后续任务验收。

- 八项 doc_url 并发只读访问均返回 HTTP 200，最终 URL 与 JSON 一致；页面内容及归属按逐项记录核查，HTTP 状态不作为配置正确性的证据。
