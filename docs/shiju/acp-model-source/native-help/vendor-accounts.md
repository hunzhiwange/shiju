# 厂商账号九项原生模型帮助核查

核对日期：2026-12-09。产物为 `vendor-accounts.json`，含 9 个注册 key 的简中、繁中、英文 `auth`、`model`、`verify`、`limit`。帮助为只读内容，不执行登录或写入凭据。

## 共用主机及证据边界

所有登录、配置及终端命令均在实际运行 ACP 的网关主机、同一操作系统账户下完成。桌面与网关可能不在同一机器；终端 PATH 中的同名 CLI 也可能不是受控安装，应先核对系统设置显示的版本与实际入口。环境变量必须由实际网关进程继承；仅在另一个终端设置不会自动改变已运行的网关。

生产入口依据 [agent_registry.rs](../../../../crates/libs/acp-agent-registry/src/agent_registry.rs)，固定包依据 [contracts.json](../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)、各 key 的 `patches/acp-model-source/` 清单。Kimi 另外对照 [Linux 清单](../../../../patches/acp-model-source/kimi/linux.json)。平台能力依据 [drivers/mod.rs](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) 的 `capabilities`、`non_windows_model_sources` 和 `verified_release`；Windows 另按 [逐代理合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/) 判定。当前非 Windows 判定没有关闭本组九项的 `cli_local`；这不是所有架构均完成真实原生请求验收的声明。实际来源不可选时先查卡片诊断与平台合约。

安装成功只确认受控程序就绪；测试连接只确认 ACP 握手。应在原生来源可选时创建新会话，选取返回的模型并发送无副作用提示，另行确认模型请求。下列历史 MCP 验收多数使用 `session_model` 中继，即使调用了真实模型，也不证明厂商账号原生来源成功。本轮没有执行厂商 CLI、登录、付费请求、Cargo 或实机测试。

## auggie

- 基线：`@augmentcode/auggie` 0.37.1，`augment.mjs`；生产本地入口 `auggie --acp`。[仓库验收](../../../dev/acp/mcp-acceptance/auggie.md) 为 Darwin arm64、指定 `session_model` 的真实 MCP 请求，不是 Augment 账号验收。
- 来源：[官方项目](https://github.com/augmentcode/auggie)、[CLI 参考](https://docs.augmentcode.com/cli/reference)、[固定 npm 元数据](https://registry.npmjs.org/@augmentcode/auggie/0.37.1)。本轮只读下载该版 npm 归档并在内存检查 `augment.mjs`：注册 `login`（OAuth、可选 `--headless`）、`model`/`models`，存在 `--model` 的模型 ID 校验。未执行归档。
- 结论：正文使用固定版 `auggie login`，不使用当前文档新增的 `auggie auth login`。新版参考已讲 1.x，不能据此推断 0.37.1 的全部交互选项。正文让用户以实际选择界面和账号默认值为准。
- 未核实：组织具体模型目录、额度、该账号的可用性，以及该版账号配置到真实 ACP 原生请求的完整路径；不宣称任意自定义供应商可用。

## codebuddy

- 基线：`@tencent-ai/codebuddy-code` 2.179.3，`bin/codebuddy`；`codebuddy --acp`。[仓库验收](../../../dev/acp/mcp-acceptance/codebuddy.md) 是 Darwin arm64 的 `session_model` 中继及 MCP 工具验证。
- 来源：[CLI 快速开始](https://www.codebuddy.ai/docs/cli/quickstart)、[模型](https://www.codebuddy.ai/docs/cli/models)、[环境变量](https://www.codebuddy.ai/docs/cli/env-vars)、[固定 npm 元数据](https://registry.npmjs.org/@tencent-ai/codebuddy-code/2.179.3)。元数据确认 `codebuddy`、`codebuddy-code`、`cbc` 入口属于同一包；不等同于任何其他同名项目。
- 结论：启动 CLI 按登录站点或企业方式认证，`/model` 选择账号模型；API 方式另查 CLI 专有环境变量说明，不把订阅与 API 额度混同。当前快速开始出现 WorkBuddy Code 名称，但固定包身份保持不变，帮助不重命名产品。
- 未核实：所有当前站点登录方式是否都适用于固定版，以及组织权益与原生 ACP 配置继承。当前模型文档的较新多模型高级配置不作为固定版能力承诺。

## cursor

- 基线：`@anysphere/agent-cli-runtime`，`2026.11.11-b912975`，`dist-package/cursor-agent`；生产入口 `cursor-agent acp`。[仓库验收](../../../dev/acp/mcp-acceptance/cursor.md) 覆盖固定版握手及 `session_model` 工具请求，不能代替 Cursor 账号原生验证。
- 有效公开入口：[2026-01-08 CLI 官方发行说明](https://cursor.com/changelog/cli-jan-08-2026)。明确 `agent` 为主入口、`cursor-agent` 保留别名，以及 `--list-models`、模型列表及选择能力。正文沿用生产入口，避免混入 IDE 命令。
- 链接归属核查：本轮 `https://cursor.com/docs/cli/reference/authentication` 跳转至 `https://docs.grok.com/build/enterprise`，与初查中旧域名问题一致，因此不放入 `doc_url`，也不据此把 Cursor 改成 Grok。已找到仍归属 Cursor 的发行资料作为替代。
- 未核实：迁移后当前 Cursor 认证参考的稳定地址、固定版账号登录命令的完整选项及组织模型权益。正文只让用户启动固定入口并遵循其登录提示，不编造 API 配置。

## droid

- 基线：`factory-droid` 1.9.0，`droid`；生产 `droid exec --output-format acp`。[仓库验收](../../../dev/acp/mcp-acceptance/droid.md) 的真实工具回路使用 `session_model`。
- 来源：[Factory CLI 快速开始](https://docs.factory.com/droid-cli/quickstart)、[CLI 参考](https://docs.factory.com/droid-cli/cli-reference)、[BYOK](https://docs.factory.com/model-independence/byok)。旧 quickstart 地址已转到同厂商 `droid-cli` 路径，正文链接使用最终地址。
- 结论：启动 `droid` 完成首次登录；`/model` 选择模型；BYOK 须提供供应商、端点、模型及凭据。当前文档描述 `~/.factory/settings.json` / `customModels`，另有旧 `config.json` 迁移说明，故不在帮助中硬编码跨版本 schema。组织策略可限制自定义端点及模型。
- 未核实：1.9.0 是否与当前在线文档的所有设置字段、迁移行为完全一致，及本机真实账号在 ACP 原生来源读取 BYOK 的结果。正文要求使用安装版说明并通过新 ACP 会话核对。

## iflow

- 基线：`@iflow-ai/iflow-cli` 0.5.19，`bundle/entry.js`；生产 `iflow --experimental-acp`。[仓库验收](../../../dev/acp/mcp-acceptance/iflow.md) 与受控清单仅用于已有启动和中继证据。
- 来源：[固定提交 settings 文档](https://github.com/iflow-ai/iflow-cli/blob/4642808afbc6580ac117d930f6c64ac0d84955c7/docs_en/configuration/settings.md)。描述 `~/.iflow/settings.json`、项目 `.iflow/settings.json`、系统配置、`IFLOW_` 覆盖，以及 `selectedAuthType`、`apiKey`、`baseUrl`、`modelName`。
- 结论：采用上述设置字段并核对认证类型，项目/系统/环境可能覆盖个人设置。文档对 `selectedAuthType` 的描述给出 `iflow` / `openai-compatible`，示例却为 `api_key`；优先级表还写 `./iflow/settings.json`，而设置章节写 `.iflow/settings.json`。帮助不复制冲突的认证示例值，项目路径以设置章节为依据。
- 未核实：该固定提交与 npm 0.5.19 全部设置行为是否逐项一致、厂商当前登录服务与账号目录、真实原生模型请求；不能把环境变量设置成功当作认证成功。

## kimi

- 基线：Kimi Code CLI 2.5.0；生产 `kimi acp`，Linux 受控发行另由 `@moonshot-ai/kimi-code` 清单约束。[仓库验收](../../../dev/acp/mcp-acceptance/kimi.md) 只按其中来源和平台解读。
- 来源：[Kimi ACP 参考](https://www.kimi.com/code/docs/en/kimi-code-cli/reference/kimi-acp.html)、[供应商配置](https://www.kimi.com/code/docs/en/kimi-code-cli/configuration/providers)、[官方选模帮助](https://www.kimi.com/en/help/kimi-code/models)。这些均为 Kimi Code，不是其他同名 Kimi 终端软件。
- 结论：交互 `/login` 完成平台认证，`/model` 选择可用模型。官方说明受管登录可配置服务地址和凭据；外部供应商按其类型配置，不能混用其他产品的 API 或订阅。
- 未核实：在线文档较新供应商能力全部回溯至 2.5.0 的适用性、账号地区目录及真实原生 ACP 请求。正文不列当前模型名称，也不承诺所有供应商类型。

## kiro

- 基线：Kiro 3.0.0，`kiro-cli acp`，受控 V3 入口。[仓库验收](../../../dev/acp/mcp-acceptance/kiro.md) 的 ACP 握手和真实 MCP 轮次使用中继模型。
- 来源：[CLI 命令](https://kiro.dev/docs/reference/cli-commands/)、[设置](https://kiro.dev/docs/reference/settings/)。认证章节给出 `kiro-cli login`，组织 Identity Center、区域及设备流程；`chat --model` 为终端会话选择，ACP 的 `--model` 则注明 V2 only。
- 结论：正文明确 chat 参数不等于 ACP 默认值，也不把 V2 参数投射给受控 V3。当前文档对无图形 Linux 自动设备流程注明需 3.2.1，不能据此断言 3.0.0 自动工作；正文要求检查该版设备选项。
- 未核实：各组织/地区当前可用模型、默认设置与 V3 ACP 的全部继承关系、真实账号请求；以会话实际返回的模型为准。

## qoder

- 基线：`@qoder-ai/qodercli` 1.1.88，`bundle/qodercli.js`，ACP `--acp`。[仓库验收](../../../dev/acp/mcp-acceptance/qoder.md) 明确请求私有配置、中继模型与动态 MCP，不证明普通账号配置可复用到所有启动路径。
- 来源：[认证](https://docs.qoder.com/cli/authentication)、[Custom Models](https://docs.qoder.com/cli/custom-models)、[固定 npm 元数据](https://registry.npmjs.org/@qoder-ai/qodercli/1.1.88)。固定包同时公开 `qoder` dispatcher 与 `qodercli`，帮助使用生产本地候选 `qodercli`。初查 ACP 页面本轮无法通过浏览工具读取，改用同厂商可读取的认证章节。
- 结论：交互 `/login`，`/model` 选模。当前 BYOK 文档注明 Individual plan；Custom 向导按当前账号目录列出供应商、模型和凭据字段，要求通过向导配置，不手写 `settings.json`。这只是当前公开能力，未确认固定版提供同样向导，正文加条件与缺入口下一步。
- 未核实：1.1.88 的 Custom 页签与当前目录、组织计划支持，以及真实账号 ACP 原生配置继承。登录凭据与 PAT 优先级可查认证页，但帮助不引导复制凭据。

## trae

- 基线：`trae-cli` 0.121.3，`traecli acp serve`。[仓库验收](../../../dev/acp/mcp-acceptance/trae.md) 记录该版 Darwin arm64、固定 commit 的中继工具轮次。
- 来源：[CLI 1.0 升级说明](https://docs.trae.cn/cli_get-started-with-trae-cli)、[CLI 2.0 快速开始](https://docs.trae.cn/cli_get-started-with-trae-cli-2?lang=zh)。两者为 TRAE CLI 资料，不使用 IDE 模型配置推导终端行为。初查 `cli_config-file` 本轮不可读取，未作为帮助链接。
- 结论：升级说明明确旧账号体系无法使用、需 CLI 2.0；新快速开始包含 `traecli login` 及 PAT 认证，但未证实适用于 0.121.3。帮助保留该项并说明等待 ShiJu 更新受控发行，不引导运行新版安装脚本或替换受控程序。该厂商说明不证明旧版所有自定义端点配置也失效。
- 未核实：0.121.3 与当前服务的真实认证结果、2.0 对 ShiJu 受控接入的兼容性、地区/组织权益及固定版原生模型目录。正文对仍可认证的安装保留实际设置入口，并明确资料缺口。

## 轻量验收

- 任务指定的 `python3 -c` 覆盖检查退出 0，输出 `9 entries checked`。补充 Python 标准库检查退出 0：9 个唯一 key，无重复 JSON 字段，三语 108 个非空字段，前后空白、文件末尾换行、HTTPS 链接与 Markdown 本地链接均通过。
- 逐项人工复核以上登录/选模来源、版本、平台与缺证据边界，代码标识与路径跨语言保持一致。
- `git diff --cached --check` 仅检查本组两个文件。跨组读取与卡片接线由后续编号任务负责；本轮没有行为代码，不运行单测、Cargo 或实机验证。
