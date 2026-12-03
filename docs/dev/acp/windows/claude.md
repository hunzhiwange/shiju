# Claude Code Windows 回执

任务 30 已阻塞。双架构已固定供应商候选。生产安装器尚无 Claude 所需的 Node 入口和 npm 归档接线，模型私有状态和技能挂载也受共享门禁约束。两个架构的合约保持 `pending`。[固定 Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/claude.json)

## 制品静态核对

| 路由候选 | ACP / SDK / Code | x64 | ARM64 |
| --- | --- | --- | --- |
| 转换 Chat、原生 Messages | 0.26.0 / 0.2.96 / 2.1.96 | Node 运行 SDK 内置 `cli.js` | Node 运行同一 `cli.js` |
| 原生 Messages | 0.31.0 / 0.2.119 / 2.1.119 | SDK 平台包内 `claude.exe`，PE `0x8664` | SDK 平台包内 `claude.exe`，PE `0xaa64` |

- 两个 GitHub 标签的发布附件仅列源码归档。两版 npm 适配器均为 Apache-2.0，入口是 `dist/index.js`。六个 npm 归档的下载字节均与各自注册表 `dist.integrity` 的 SHA-512 一致。合约另固定每包大小、归档 SHA-256、入口和关键运行文件摘要。适配器和 SDK 文件的摘要与仓库既有版本核验表一致。npm 归档签名及来源证明未作独立验证。[0.26.0 发布附件](https://github.com/agentclientprotocol/claude-agent-acp/releases/expanded_assets/v0.26.0) · [0.31.0 发布附件](https://github.com/agentclientprotocol/claude-agent-acp/releases/expanded_assets/v0.31.0) · [既有版本核验](../../../../crates/libs/acp-access-policy/src/access_policy/claude.rs)
- 0.26.0 固定 ACP SDK 0.18.1 和 Claude Agent SDK 0.2.96。后者声明 Node ≥18，归档自带 Code 2.1.96 的 `cli.js`，Windows sharp 是可选平台依赖。固定版引擎源码包含 Git Bash 发现和 `CLAUDE_CODE_GIT_BASH_PATH`。后续在没有 Git Bash 和带有核验过的 Git Bash 的服务 PATH 分别预检，确认助手启动和工具行为。最新厂商文档中的 PowerShell 替代行为仍需在这两个固定版上复验。[0.26.0 适配器归档](https://registry.npmjs.org/@agentclientprotocol/claude-agent-acp/-/claude-agent-acp-0.26.0.tgz) · [0.2.96 SDK 归档](https://registry.npmjs.org/@anthropic-ai/claude-agent-sdk/-/claude-agent-sdk-0.2.96.tgz) · [厂商 Windows 设置](https://code.claude.com/docs/en/setup)
- 0.31.0 固定 ACP SDK 0.20.0 和 Claude Agent SDK 0.2.119。后者声明 Node ≥18，按架构声明同版的可选平台引擎包。两份 `claude.exe` 均有 PE 证书表，Windows 签名信任、时间戳和实际版本仍待核验。SDK 和平台包附带各自许可条款，重新分发前需确认许可。本轮只读官方注册表归档。[0.31.0 适配器归档](https://registry.npmjs.org/@agentclientprotocol/claude-agent-acp/-/claude-agent-acp-0.31.0.tgz) · [0.2.119 SDK 归档](https://registry.npmjs.org/@anthropic-ai/claude-agent-sdk/-/claude-agent-sdk-0.2.119.tgz) · [x64 引擎归档](https://registry.npmjs.org/@anthropic-ai/claude-agent-sdk-win32-x64/-/claude-agent-sdk-win32-x64-0.2.119.tgz) · [ARM64 引擎归档](https://registry.npmjs.org/@anthropic-ai/claude-agent-sdk-win32-arm64/-/claude-agent-sdk-win32-arm64-0.2.119.tgz)

## 已合入的共享接线

`cdbd137ec0` 增加固定单文件 PE 安装。其合约只接受一个同时为安装物及 ACP 入口的 EXE，Claude 0.31.0 的 `claude.exe` 仅为 SDK 引擎，两个版本的 ACP 入口均为 `dist/index.js`。现有 GLM 兼容入口限定 `glm-acp-agent`。Node 多包安装、完整依赖锁、私有发布和启动核验仍缺。 `f1695da496` 已隐藏 Windows 上的历史版本和平台标签，并让公共验收器支持原生 stdio，后续 Claude 四轮可用 `Context.coexistence(transport="stdio")`。技能入口仍要求逐 key 审定。 [共享安装与探针回执](packaging.md)

## 剩余共享接线

1. **生产安装和发现是首个断点。** `managed_runtime/windows.rs::NativeArtifact::validate` 要求入口为原生 `.exe`，禁止声明引擎版本，`managed_runtime/install.py::install_windows_native` 只处理固定 ZIP 或独立 PE。沿用 GLM 的绝对 Node 启动路径，为受审 npm 运行时固定 Node 架构及版本、完整依赖树和所有可加载文件，禁用 npm 生命周期脚本。安装器校验归档和展开文件，经私有目录原子发布。发现、启动、重启及重试都校验相同身份。精确固定 JS 入口、SDK 和引擎，拒绝 `npx`、`.cmd`、PATH 替换、近端依赖遮蔽和修改后的文件。0.26.0 使用固定 `cli.js`，0.31.0 显式使用已核验的同架构 PE。现有 Claude 补丁仅用于 GNU 下单独的 model-only 候选，Windows 待核候选使用原版包。
2. **共享启动校验和私有状态。** `model_source/profile.rs::new_for_agent` 只允许 GLM 使用 Windows 私有目录，`claude_state_directory` 仅支持 Unix。用共享 DACL、所有者和重解析点检查保护请求配置与按身份分隔的持久状态。私有 HOME 同时覆盖 Windows 用户目录环境。将 `acp-client/src/client/process.rs` 的 Claude 校验接到同一 Windows 根目录、精确入口参数和引擎身份。现有 `verified_entry` 以可解析到 `dist/index.js` 的空参数入口为前提，不能用它核验 Windows `node.exe` 调用。将 `drivers/claude.rs` 的 Windows 分支接入 Windows 企业策略来源，现有非 Linux/macOS 分支读取的是 `/etc/claude-code/managed-settings.json`。0.26.0 引擎源码已包含 HKLM/HKCU `SOFTWARE\Policies\ClaudeCode` 的 `Settings` 值，以及 `C:\Program Files\ClaudeCode` 的文件和 drop-in 查询。读取失败或策略会改写路由时拒绝受管启动，保留项目和企业权限约束。分别检查 `cli_local` 授权登录及账号失效，与 `session_model` 回环令牌、工具环境隔离和零静默回退。[Claude 企业策略文档](https://code.claude.com/docs/en/managed-settings)
3. **选模与协议。** 先用 0.26.0 转换对照验证原请求带 `context_management` 时严格中继返回 422，兼容设置只在转换路由生效。0.31.0 原生 Messages 保留 `context_management` 和 `output_config`，发到转换路由前应明确拒绝。Windows 的版本及平台字段当前省略，取得原生模型请求证据后再按已核验的安装身份发布。以网关 options、实际模型请求和恢复后的会话 ID 核对绑定。[历史 422 对照](../mcp-acceptance/claude.md) · [两版工具续轮对照](../mcp-policy-audit/coexistence/claude.md)
4. **技能与会话回收。** `skill_mounts/mod.rs::validate` 当前拒绝 Windows 挂载。验证两版 SDK 从 Windows 私有会话视图发现 `shiju-session-skills` 后，按实际能力开放该入口。复用公共 Windows stdio 夹具覆盖原生挂载。针对两版运行基线、挂载、撤除与拒绝四轮，逐个核对原生 Read/Skill 和 MCP 的调用 ID、结果、项目权限、拒绝零执行以及全局/项目技能优先级。另核对登录失效、同 ID 续聊及恢复、进程崩溃、取消、停止、超时、网关重启与 Job 清理。记录 x64、ARM64 当前构建的退出码和有效用例数，回环与已授权真实服务分别取证。[历史技能基线](../skill-coexistence/claude.md)

## 待统一执行

可选的 `SHIJU_ACP_WINDOWS_CLAUDE_ARCHIVES` 指向包含本架构五个固定 npm 归档的绝对目录。探针核对归档后检查生产网关的安装、发现及选源拒绝，确认 Windows 未发布历史已验证版本或平台，并以 `claude_managed_npm_install_unavailable` 标记深度验收的首个断点。

归档检查现在还逐包核对 `package.json` 的名称、版本和合约内全部关键文件摘要，拒绝链接、重复名称、Windows 大小写别名、设备名、路径穿越及备用数据流路径。脱敏回执的 `claude_candidate.packages` 保存归档摘要、包内普通文件摘要和三类运行依赖声明，供任务 53 冻结完整 npm 依赖树；不安装包、不执行生命周期脚本。声明中的版本范围没有被解析，记录明确保留 `dependency_lock_complete=false`，不能据此开放受管安装或模型能力。已补独立单测覆盖正常清单、包版本/文件漂移、Windows 路径冲突、链接及非法依赖声明；本轮按快速执行约定未运行。

设置归档目录后，可将 `SHIJU_ACP_WINDOWS_CLAUDE_STOCK_NODE` 指向已核验来源的本机原生 `node.exe` 绝对路径，开启原始引擎版本对照。探针只从固定 SDK 归档复制并验证 `cli.js` 和本架构 `claude.exe`，在独立私有环境与 Job 内执行 `--version`。回执记录 Node、2.1.96 和 2.1.119 的版本、摘要、进程架构及退出回收。这一步不装依赖、不启动 ACP 适配器、不访问账户或模型。完整原版 ACP 握手仍需已冻结的 npm 依赖树及绝对 Node 启动入口。

```powershell
py -3 scripts/verify_acp_windows.py --agent claude --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_claude_windows_probe.py
```

前一轮已核对固定制品。本轮复核最新共享接线，补写原始引擎版本探针、网关身份门禁和对应单元测试，沿用同一批固定归档。Cargo、单元测试、打包和 Windows 实机均未运行。双架构原生回环及真实模型均运行 0 项，进程身份、权限、会话恢复、终态和回收留待取证。

### 2026-12-03 接续实施

本次仅静态复查当前代码，未重新下载或运行供应商制品。首个实施阻塞仍是任务 53 所属冻结共享安装器不接受 Node 多包 ACP 入口。已尝试的可行替代是保留双版本原版包，并先从已固定摘要的归档生成逐文件和依赖声明审计清单；单文件 PE 不能替代 ACP 入口，GLM 专用入口也不能安全复用为 Claude。所需前序输入为任务 53 的受审 Node 多包安装/发现/启动身份合约及完整依赖锁，之后再接私有状态、企业策略和技能。任务 30 仍为已阻塞，不能仅因编写探针改记待回归。
