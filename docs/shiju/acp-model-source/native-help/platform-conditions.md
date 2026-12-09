# 平台条件组：原生模型帮助核查

核对日期：2026-12-09。对应 `platform-conditions.json` 的八个 key。帮助是只读说明，不执行登录、不写凭据、不变更启动参数或模型来源策略。所有操作在实际启动 ACP 的网关主机、对应运行账户完成；终端账户、HOME 和启动进程环境必须一致。厂商独立 CLI 的环境设置不自动传入网关服务，更不自动进入隔离运行时。

## 生产依据与共同验收边界

- 注册入口：[agent_registry.rs](../../../../crates/libs/acp-agent-registry/src/agent_registry.rs)。受审版本：[contracts.json](../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)。来源发布：[drivers/mod.rs](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) 的 `capabilities`、`non_windows_model_sources`、`verified_release`。
- Windows 逐项查阅 [合约目录](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/)。本组全部未开放 `cli_local`；`aionrs`、`amp-acp`、`harn` 均为 pending。其余 reviewed 平台条目的 `cli_local=false`、`session_model=false`；Corust ARM64 为 pending。reviewed 安装不等于来源开放。
- 非 Windows：Amp/Harn 恒不开放原生来源；aionrs 在 Linux 不开放；Junie 仅 `LINUX_GNU` 可能开放；Poolside 在 `verified=true` 时关闭原生来源。其他 key 的原生来源也须以实际网关能力和启动前提为准，不能从静态文案推断安装或请求必然成功。
- 「已安装」只证明安装状态；「测试连接」只证明握手或报告认证问题。原生推理需在开放 `cli_local` 的主机上新建原生来源会话并发送无工具短提示。已有 `session_model` 三轮仅证明对应中继路径，不能作为厂商原生账号推理证据。
- 本次没有执行厂商 CLI、实际账号授权、付费请求、Cargo、单元或实机测试。网页访问核对的是内容归属和适用范围，不将 HTTP 成功等同于功能验收。

## aionrs

- 固定基线：0.2.11；验收固定提交 `8e61a90329fa9f67c4fdf7e97fe02c24dba33f75`。生产启动 `aionrs-acp`，独立引擎为 `aionrs`。
- 上游已读：[固定 README](https://github.com/iOfficeAI/aionrs/blob/v0.2.11/README.md)、[Providers & Authentication](https://github.com/iOfficeAI/aionrs/blob/v0.2.11/docs/providers.md)。确认 `config path`、`auth login`、provider/model 和 `--profile`。API key 和 OAuth 分属不同认证流程；正文未承诺每个供应商或订阅均可用。
- 平台：Linux 禁止原生来源；Windows 两架构 pending。macOS 来源以实际能力为准。
- 仓库：[MCP 验收](../../../dev/acp/mcp-acceptance/aionrs.md)、[初始接入证据](../../../dev/evidence/acp-onboarding-aionrs.md)。后者早期隔离配置说明与后续受管 v2 的 `session_model` 实现分开；最新验收有 Darwin arm64 真实中继三轮，非原生账号认证证明。
- 未核实：本轮没有真实 `cli_local` 请求、OAuth 授权或各平台原生配置继承验证。

## amp-acp

- 固定基线：适配器 0.12.0，Amp `0.0.1778732631-gc5875c`；生产注册 `amp-acp`，受管实现使用审查后的本地 ThreadWorker。
- 上游已读：[0.12.0 README](https://github.com/tao12345666333/amp-acp/blob/v0.12.0/README.md)，确认独立 `amp login`、`amp --version` 与 `AMP_API_KEY`；[官方 CLI 入口](https://ampcode.com/docs/cli)交叉确认厂商账号登录。账号模式不能转换为任意 Provider 模型配置。
- [ACP registry](https://github.com/agentclientprotocol/registry/blob/main/amp-acp/agent.json) 此次已为 0.13.0，仅核对项目归属，未将其二进制或新增能力套用到固定版。`ampcode.com/manual` 重定向官方 `/docs`，当前文档也不能取代固定版依据。
- 平台：非 Windows `cli_local=false`；Windows 两架构 pending，候选包不是生产支持。
- 仓库：[MCP 验收](../../../dev/acp/mcp-acceptance/amp-acp.md)、[接入证据](../../../dev/evidence/acp-onboarding-amp-acp.md)。有 Darwin arm64 受管 v3 真实 `session_model` 三轮；正文不让用户运行上游 setup 来改受控路径，也不提供解除隔离的操作。
- 未核实：固定引擎的厂商账号实际请求；上游当前模式与固定 ThreadWorker 的全面等价性。

## corust-agent

- 固定基线：0.6.0；生产启动 `corust-agent-acp` 无参数。不能把握手标识 `corust-acp 0.1.0` 误写成安装发行号。
- 上游已读：[0.6.0 发行](https://github.com/rustingai/corust-agent-release/releases/tag/v0.6.0)、[发行仓库](https://github.com/rustingai/corust-agent-release)。仓库没有 README，尝试原始 README 返回不可访问；发行内容仅足以确认产品和版本，未找到可追溯的账号登录、凭据路径、Provider 或模型设置文档。
- 因此保留真实帮助条目，明确要求向厂商索取安装版本说明，使用卡片诊断及脱敏错误核对；不猜 `login`、环境变量或配置目录，也不声称上游不支持认证/选模。
- 平台：Windows x86_64 reviewed 但两来源关闭，ARM64 pending；非 Windows 按网关能力。
- 仓库：[MCP 验收](../../../dev/acp/mcp-acceptance/corust-agent.md) 有 Darwin arm64 指定中继模型正常终态，MCP 能力缺口不等于原生认证失败。没有本轮原生请求证据。

## cortex-code

- 固定基线：1.2.46（Windows `1.2.46+175654.6f8561fd271f`）；注册 `cortex acp serve`。
- 上游已读：[官方 ACP 文档](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-acp)，确认 `cortex auth login`、`~/.snowflake/connections.toml`、ACP 不交互认证、默认 `cortexAgentConnectionName`、上游 `-c`/`-m`。网页目前标题为 CoCo CLI，路径和命令仍为 Cortex；正文保留注册产品称呼，不重品牌。
- 帮助只让用户检查默认连接和权限，将参数明确标成独立厂商入口，避免覆盖受控启动命令。当前网页不是 1.2.46 完整版本文档，需按安装版本核对。
- 平台：Windows 两架构 reviewed 但两来源关闭。非 Windows 按能力；默认连接、组织模型权限与区域仍是原生路径前提。
- 仓库：[MCP 验收](../../../dev/acp/mcp-acceptance/cortex-code.md)。其受管中继及 MCP 结果不作为本轮 Snowflake 原生账号认证证明；未执行原生请求。

## grok

- 固定基线：安装 `@xai-official/grok@1.0.77`，生产 `agent stdio`；也记录过本地 1.0.24，二者证据不能互换。
- 上游已读：[Grok Build 终端说明](https://docs.grok.com/build/overview)、[CLI reference](https://docs.grok.com/build/cli/reference)。确认 `grok` 浏览器登录、`grok login --device-auth`、`XAI_API_KEY`、`--model`。域名为厂商文档，导航含 x.ai 官方安装与控制台，标题当前为 SpaceXSI Docs；本轮未遇到跨到无关产品的重定向。
- `--model` 为独立启动参数，不能承诺一次运行会持久影响网关。原生配置实际发现与账号权限需在网关运行账户核对。
- 平台：Windows 两架构 reviewed 但两来源关闭，非 Windows 按能力。
- 仓库：[MCP 验收](../../../dev/acp/mcp-acceptance/grok.md)、[接入证据](../../../dev/evidence/acp-onboarding-grok.md) 明确原生 CLI 保留官方配置；固定版本回环夹具证明选模和错误边界，不冒充本轮 xAI 原生请求。

## harn

- 固定基线：0.10.201；注册 `harn serve acp --session-environment isolated`。
- 上游已读：[固定版供应商说明](https://github.com/burin-labs/harn/blob/v0.10.201/docs/src/llm/providers.md)、[固定版设置向导](https://github.com/burin-labs/harn/blob/v0.10.201/docs/src/provider-setup.md)。确认 `harn quickstart`、`harn models list` 和 `harn doctor --check-providers`。向导写入 `harn.toml`、`.env`、用户 `providers.toml`；正文使用向导，不展示密钥或建议输出凭据变量。
- `doctor` 检查配置/凭据路径，不是实际推理。厂商 `models test` 会发送请求，本次未执行，也未作为必要 UI 步骤引入。
- 平台：非 Windows 原生来源关闭；Windows x86_64 候选包、ARM64 均 pending。不得改 isolated 为继承网关环境来绕过。
- 仓库：[MCP 验收](../../../dev/acp/mcp-acceptance/harn.md)、[接入证据](../../../dev/evidence/acp-onboarding-harn.md) 说明受控私有配置拒绝供应商覆盖，普通诊断可报告 authentication_required；这不代表应向受控入口导入独立 CLI 凭据。已有 `session_model` 证据不等于原生请求。

## junie

- 固定基线：26.11.2（ACP 4100.5），注册 `junie --acp=true`。
- 上游已读：[Quickstart](https://junie.jetbrains.com/docs/junie-cli.html)、[模型选择](https://junie.jetbrains.com/docs/junie-cli-model-selection.html)、[ACP](https://junie.jetbrains.com/docs/junie-cli-acp.html)。当前文档支持欢迎界面账号/API key/BYOK、`/model`、`--model`、`--provider`，但发布时间和功能可能晚于固定 4100.5；正文明确先按安装版本核对，不列新供应商清单或新增默认模型。
- 曾尝试 `junie-cli-authentication.html` 返回 404，改用上述实际 Quickstart，不保留失效链接。ACP 文档当前展示 `--acp true`，正文不要求替换生产注册的单参数布尔形式。
- 平台：`cli_local` 在非 Windows 仅 `LINUX_GNU` 条件成立时开放；macOS 和非 GNU Linux 关闭。Windows 两架构 reviewed 但两来源关闭。
- 仓库：[MCP 验收](../../../dev/acp/mcp-acceptance/junie.md) 有 Darwin arm64 4100.5 受管 v2 真实中继三轮，不能据此宣称 macOS 原生来源开放。没有本轮 Linux GNU 原生账号请求。

## poolside

- 固定基线：1.0.16；注册独立入口 `pool acp`，受管路径保留 Docker sandbox required。
- 上游已读：[固定 README](https://github.com/poolsideai/pool/blob/v1.0.16/README.md)，确认 `pool login`、OpenRouter 登录选项、`pool config`、`POOLSIDE_API_KEY`、`POOLSIDE_STANDALONE_BASE_URL`、`POOLSIDE_STANDALONE_MODEL`。Poolside Platform base URL 为官方 inference 服务；兼容接口并不意味着必须有 Poolside 组织账号，所以正文区分两种路径。
- 上游说非交互运行不自动选择 standalone；帮助没有给无条件 `exec`、自动批准参数或将独立变量注入受控路径的指令。版本 README 是配置依据，不声称实际账户已获准。
- 平台：非 Windows `verified` 成立时原生来源关闭；未成立时仍需实际能力和运行前提，不能建议破坏安装让 verified 失效。Windows 两架构 reviewed 但两来源关闭。
- 仓库：[MCP 验收](../../../dev/acp/mcp-acceptance/poolside.md) 含 Darwin arm64 受管 v2 真实中继三轮；独立配置、Docker 沙箱和会话桥的边界分别记录。没有本轮原生账号或兼容接口请求。

## 本组轻量检查

- 任务指定的 Python 字段与 key 检查：退出 0，`8 entries checked`。
- 额外标准库检查：8 个唯一 key，24 组语言对象；无重复 JSON 字段，必填字段完整，8 个公开 HTTPS 链接；两文件无行尾空白且以单个换行结束。
- 人工逐项检查三语命令、环境变量、路径、平台限制及含义；正文不保留版本核查过程，未包含真实凭据。
- 仅暂存本组两文件，`git diff --cached --check -- <本组 JSON> <本组 Markdown>`：退出 0。检查无行为变更，无单元测试、Cargo 或实机测试；跨组读取和卡片集成留给计划任务 6、7。
