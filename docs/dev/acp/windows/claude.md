# Claude Code Windows 回执

安装实施已接通，待统一回归；任务 30 的深度能力仍保持阻塞。`claude.json` 两架构使用 `reviewed` 官方组件安装合约，`cli_local=false`、`session_model=false`。本轮未开放企业配置、模型、工具、技能或登录门禁，未运行供应商代码。[生产合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/claude.json)

## 生产安装接线

复用 `9010064a0` 提供的组件安装入口，不修改共享安装器。网关按合约从官方源下载组件，经当前用户私有 DACL 暂存、归档与展开文件核验、PE 架构核验、原子发布，发现及启动复用同一完整树身份。无需托管重打包制品，无 npm、生命周期脚本、`.cmd` 或 `npx` 执行。

| 身份 | x64 | ARM64 |
| --- | --- | --- |
| ACP / SDK / Code | 0.31.0 / 0.2.119 / 2.1.119 | 0.31.0 / 0.2.119 / 2.1.119 |
| Node | 官方 22.22.3 `win-x64/node.exe` | 官方 22.22.3 `win-arm64/node.exe` |
| 原生引擎包 | `@anthropic-ai/claude-agent-sdk-win32-x64@0.2.119` | `@anthropic-ai/claude-agent-sdk-win32-arm64@0.2.119` |
| 固定组件 / 文件 / npm 包 | 101 / 4,942 / 99 | 101 / 4,942 / 99 |
| CLI 入口 | 私有 `node.exe` + 唯一绝对 JS 参数 | 私有 `node.exe` + 唯一绝对 JS 参数 |

固定脚本为 `node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js`，无额外参数；`engine` 固定到对应平台包中的 `claude.exe`。适配器原版源码用 `createRequire(import.meta.resolve("@anthropic-ai/claude-agent-sdk"))` 解析同架构引擎；平台包和 SDK 的 `manifest.json` 固定 Code 2.1.119 及引擎摘要。安装包保持原版，未应用 GNU model-only 补丁。

## 权威依赖锁与来源

完整上游 [package-lock.json](https://github.com/agentclientprotocol/claude-agent-acp/blob/84e05eecc51f354a35205f7b3f9ab6caf0699927/package-lock.json) 来自 ACP `v0.31.0` 指向的提交 `84e05eecc51f354a35205f7b3f9ab6caf0699927`。原字节保存为 [windows-upstream-package-lock.json](../../../../patches/acp-model-source/claude/windows-upstream-package-lock.json)，SHA-256 为 `802edeecfb557de722928cd4fe74443a3a2cee8513b2c6a8c109269f96a6f3f9`；同提交 `package.json` 与既有固定 npm 适配器包元数据摘要一致。

[freeze_windows.py](../../../../patches/acp-model-source/claude/freeze_windows.py) 从该锁的生产依赖、可选依赖和 peer 边构造闭包，沿用 npm 原始嵌套路径，不从版本范围解析活动版本。SDK 内嵌的 Anthropic SDK 固定为 0.81.0；根开发依赖 0.89.0 不进入安装。每架构明确排除七个非目标可选引擎，保留该架构原生包。每个包的版本、来源、npm SHA-512 integrity、包元数据摘要、依赖边和排除原因均写入合约 `dependency_lock`。

- npm 包均直接取自锁指定的 `registry.npmjs.org` URL，读取归档后核对官方锁 SHA-512、固定 SHA-256、实际包名称/版本/依赖声明与所有文件摘要。ACP、SDK、平台引擎另与前序候选摘要逐一对照。源包保留全部普通文件及许可声明。
- Node 来自 [22.22.3 官方目录](https://nodejs.org/dist/v22.22.3/)，核对官方 `SHASUMS256.txt`、既定 Node SHA-256、PE 架构，另固定 [Node 许可](https://github.com/nodejs/node/blob/v22.22.3/LICENSE)。组件从官方源仅在用户网关内组装；不重新分发 SDK 或原生引擎。Anthropic SDK README、平台包 LICENSE 中链接的使用条款随源文件保留。
- 99 个实际源包的 `preinstall` / `install` / `postinstall` 字段经静态读取均未声明脚本；生成器与生产安装器均不执行 npm 或脚本。未独立验证 npm 签名、来源证明或 Windows Authenticode 信任，不能宣称已通过运行或签名验收。

## 探针和独立单测

探针现在检查安装能力为真，通过真实 `/desktop/acp-install/claude?report=true` 安装，核对 defaults 的固定 Node/JS 参数、发现状态、全部文件及 PE 架构，再重复安装确认幂等。安装目录必须位于验收器私有根内。随后保留两种模型来源准确拒绝、历史已验证版本和平台身份不发布的断言；深度验收首个断点改为 `claude_windows_managed_state_unavailable`。

新增独立 `test_claude_windows_components.py`，覆盖权威锁闭包和嵌套版本、平台裁剪、缺锁/开发依赖误入、生产组件清单与门禁、缺包/文件漂移/额外入口参数、npm 完整性与声明漂移，以及用本地无害下载夹具驱动真实组件安装函数。原探针单测改为安装正例，同时保留模型选源负例和原始引擎版本对照。单测已编写但未执行。

可选 `SHIJU_ACP_WINDOWS_CLAUDE_ARCHIVES` 仍仅用于历史 0.26.0 和 0.31.0 五份候选归档对照；其样本依赖声明不等同于当前生产完整锁。`SHIJU_ACP_WINDOWS_CLAUDE_STOCK_NODE` 可配合该目录进行私有 Job 内原始引擎 `--version` 对照；本轮未执行。生产组件安装无需这些环境变量。

## 后续门禁与统一回归

此前首个 Node 多包安装断点已由本轮合约解除。当前深度能力首个实施断点是 Claude 未接入 Windows 私有状态/企业策略：`model_source/profile.rs::new_for_agent` 仍不允许 Claude，现有驱动要求 Unix 风格空参数入口，Windows 企业配置仍落入 `/etc/claude-code/managed-settings.json` 分支。需后续按原生注册表/Program Files 企业策略、私有 HOME、精确 Node 参数和引擎身份接线，不能通过放宽门禁启用。

后续仍需独立核对：0.31.0 原生 Messages、0.26.0 转换路由的 422 负向对照、权限与工具续轮、技能挂载、账户失效、同 ID 恢复、取消/停止/超时、网关重启及 Job 回收。原生模型和真实账户授权独立取证。任务 30 因这些未实施能力保留 `已阻塞`，其中安装子项实施齐备、待统一回归。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_claude_windows_components.py
py -3 -m unittest discover -s scripts/tests -p test_claude_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent claude --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

2026-12-03 本轮仅下载并静态审计官方源、生成双架构合约、检查 Python 语法和差异空白。未运行 Cargo、单元测试、安装、打包、供应商代码或 Windows 实机验收。双架构原生回环与真实模型有效用例均为 0，退出码、签名信任、终态及回收未取得新运行证据。
