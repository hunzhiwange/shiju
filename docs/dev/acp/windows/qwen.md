# Qwen Code 0.26.7 Windows 回执

任务 50 已阻塞。双架构候选已固定，生产安装、发现及模型来源仍由 Windows 合约门禁关闭。首个实施断点是受管启动需要把本架构 Node 与已核验的绝对 JS 路径绑定，现有共享安装和发现无法表示这个入口。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.json)

## 固定制品与补丁

| 架构 | 候选 | 身份 |
| --- | --- | --- |
| x64 | 官方独立 ZIP，`node/node.exe lib/cli-entry.js --acp --experimental-skills` | ZIP SHA-256 `e833ff403912a7621cf12669fd5d2014af2f1f6198c07f259ee5d8fc46fc533d`，内置 Node 22.23.4 与原生辅助件 PE 为 `0x8664` |
| ARM64 | 固定 npm bundle 搭配同版 `node-win-arm64`，ConPTY 由随包声明的加载器和 ARM64 可选包提供 | Node npm SHA-256 `0d722cd863186c12764c273c73f301c3a79f4a09ec8076d3e519993975e53f64`，Node 与 ConPTY 原生辅助件 PE 为 `0xaa64` |

- Qwen Code npm 归档在两架构共用，SHA-256 为 `4cb0587ce0eb368230b128ffd4ff999e7b517865145a26fdab14b7e744c307f0`。已比对 npm 公布的 SHA-512 完整性、归档中的 Apache-2.0 许可及 `package.json`。普通依赖为空，要求 Node ≥22。x64 ZIP SHA-256 与发布元数据相符，`bin/qwen.cmd` 使用包内 Node 和 JS。该标签的 Windows 发布资产只有 x64 ZIP（另有 x64 OpenTUI 预览）。ARM64 以固定候选组合评估，音频、剪贴板、图像及 OpenTUI 尚未纳入验证，原包随附的 Windows ripgrep 只有 x64 版本。任务 53 须核实 ARM64 搜索工具需要的依赖及其原生身份。npm 注册签名及 Windows Authenticode 信任链待验。 [固定版发行](https://github.com/QwenLM/qwen-code/releases/tag/v0.26.7) · [Qwen npm 归档](https://registry.npmjs.org/@qwen-code/qwen-code/-/qwen-code-0.26.7.tgz) · [ARM64 Node npm 归档](https://registry.npmjs.org/node-win-arm64/-/node-win-arm64-22.23.4.tgz)
- x64 ZIP 与 npm 归档的五个补丁输入逐文件摘要相同，与 Darwin 已审修订的上下文匹配。合约固定补丁描述摘要和五项预期输出。通过静态替换计算输出摘要，未运行供应商程序。修订锁定受管认证和模型、屏蔽项目 dotenv 路由并把会话技能根追加到原生用户层级。补丁写入改用 UTF-8 字节，避免 Windows 文本输出将 LF 转成 CRLF 使已审核摘要失效。ToolSearch 保留上游默认值。 [Qwen 补丁](../../../../patches/acp-model-source/qwen/patch.json) · [Darwin 共存基线](../skill-coexistence/qwen.md)

## 任务 53 共享接线

复核共享提交 `f1695da496` 与 `cdbd137ec0`。验收夹具现在可选择 stdio、HTTP、SSE，安装器新增固定单文件 PE。Qwen 仍缺少生产 Node/JS 绑定，且受管私有配置仍限于 GLM。以下接线缺口继续阻断启用。 [Windows 共享探针](../../../../scripts/verify_acp_windows.py) · [Windows 制品选择](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)

1. `windows::NativeArtifact::validate` 只接受原生 EXE 主入口，路径限制不允许 npm scope 中的 `@`，`verify_native` 只返回固定字面参数，安装器支持 ZIP 和单 PE，尚无受管 Node/JS 组合入口。GLM 的 npm 兼容分支也只允许 GLM。为受审合约增加绝对 Node 与相对 JS 入口的绑定，发现时从已核验运行树生成绝对脚本参数。x64 从固定 ZIP 选择明确的运行文件，ARM64 从固定 npm 归档准备依赖。校验整个实际加载树、补丁前后摘要及本机架构，阻止路径别名、重解析点、设备名、`NODE_OPTIONS`、`NODE_PATH` 以及 `npx` 或 `.cmd` 回退。用私有安装根原子发布，冷装、失败重试、幂等和 MSI 启动后的发现走同一门禁。 [合约分发](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [安装器](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)
2. `AcpLaunchProfile::new_for_agent` 只给 GLM 分配 Windows 私有目录，Qwen 模型驱动已接入共享 DACL 校验函数准备历史目录，并改用固定 Windows 管理员路径；共享启动配置仍只为 GLM 分配私有目录。0.26.7 的 bundle 固定 Windows 默认路径为 `C:\ProgramData\qwen-code\settings.json`，默认配置从同目录的 `system-defaults.json` 读取，两个路径都可由环境覆盖。使用同一受保护 DACL、所有者和重解析点校验准备私有 `QWEN_HOME`、配置文件与分代历史，保留管理员策略，拒绝模型及认证冲突；检查工作区信任与私有配置在实际启动时生效。Qwen 驱动的基础参数校验也须识别已核验的 JS 参数，再拼接受管标志与模型参数。核对 `cli_local` 原版登录路径和 `session_model` 的网关回读及实际模型请求。 [启动配置](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [Qwen 模型驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs) · [固定版设置加载](https://github.com/QwenLM/qwen-code/blob/v0.26.7/packages/cli/src/config/settings.ts)
3. `skill_mounts::validate` 目前拒绝 Windows，Qwen 技能配置已在 Windows 使用共享安装身份接口同时核验 command 与 args；合约保持 pending，因此不会提前允许挂载。ACP 宿主的 Qwen 权限与 MCP 审批也依赖以 `cli-entry.js` 为命令的指纹。注册发现、会话启动、技能挂载及权限判定须共用完整的 Node、JS 和 ACP 参数身份，区分原版与受管入口，保持一次性审批及默认拒绝。接线后按实际 `initialize` 声明用共享夹具覆盖相应传输。 [技能门禁](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [Qwen 技能接线](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/qwen.rs) · [Qwen 权限识别](../../../../crates/libs/acp-access-policy/src/access_policy/qwen.rs)

## 待统一验证

在 Windows 11 x64、ARM64 原生标准用户环境各执行一次。可选的 `SHIJU_ACP_WINDOWS_QWEN_ARTIFACTS` 指向包含本架构候选归档的绝对路径，文件名使用合约 URL 的末段。探针核对归档和补丁摘要、请求生产网关的安装与发现、断言两种模型来源返回明确拒绝，并把当前深度接入断点记录为 `qwen_windows_managed_node_entry_unavailable`。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_qwen_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent qwen --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

提供归档后可另设 `$env:SHIJU_ACP_WINDOWS_QWEN_STOCK = "1"` 并运行同一探针。探针从已验摘要的原始制品中提取所需文件，x64 使用官方 ZIP 的 Node 与 JS，ARM64 使用固定 npm 候选组合。版本进程在私有目录中运行并记录实时架构、退出码和 Job 回收。原版 ACP 诊断经网关的显式命令入口发起，记录连接或需鉴权状态以及 Node 和脚本摘要。诊断使用私有空白管理员设置，范围限于版本与握手，整体结果仍报告生产安装首个断点。

- 接线后补同版原版与受管候选对照。记录 ACP 协商、认证、可信与不可信项目、管理员配置覆盖与冲突、技能根层级、会话与账号隔离。核对私有状态重启恢复、越权失败、真实请求与选模回读，并覆盖软件安装篡改拒绝。独立真实服务验证使用已授权的私有凭据。
- 默认路由使用精确的 `mcp__coexistence__read_probe`，要求 `tool_search` 返回 schema 再经 `tool_call` 提交。直接声明对照仅在另建的可信夹具设置 `tools.toolSearch.enabled=false`，核对同一个完整名作为直接工具呈现。分别覆盖无挂载、挂载、撤除、拒绝、同名服务、提示中取消与恢复更新选集。核对官方只读工具和 MCP 结果以原模型调用 ID 进入续轮，记录 ACP 与 MCP 下游的脱敏关联 ID，拒绝、取消或移除的调用不得执行。 [默认与直接声明对照](../mcp-acceptance/qwen.md)
- 依协商能力覆盖 `session/new`、流式提示、停止、超时、崩溃、`load`、`resume`、原会话 ID、网关重启与 SSE 重连。分别记录两个架构的原生制品标识、有效回环和真实模型用例数、终态、退出码、Job 进程回收和私有目录清理。

两轮快速实施共写入十个单元测试方法，覆盖候选身份、补丁输出、原版解包与启动接线及网关拒绝。Cargo、单元测试、打包、原版握手和 Windows 实机均未运行。x64 与 ARM64 的原生回环和真实模型用例执行数均为 0，终态及回收待取证。

## 本轮快速实施续办

- Qwen 历史目录准备抽成独立函数：Windows 复用 `windows_private_dir::create_or_verify` 校验父目录和会话目录，Unix 保留原有所有者、权限和符号链接校验。Windows 管理员设置路径固定为供应商 0.26.7 的 `C:\ProgramData\qwen-code\settings.json`，不受调用者 `ProgramData` 覆盖影响。
- Windows 技能配置改用 `verify_windows_acp_installation` 校验完整 command/args 身份，避免以后 Node 入口复用时只校验 Node 而漏掉脚本参数。没有受审合约时继续拒绝，未开启模型来源或技能能力。
- 新增四个 `windows_qwen_` 单元测试，覆盖历史保留与重用、继承 ACL 拒绝、文件和相对路径拒绝、固定管理员设置及 defaults 路径。仅编写，未执行。
- 真实实施阻塞仍在任务 53 的共享 `windows.rs` 安装/发现绑定与 `profile.rs` 的非 GLM 私有启动目录门禁；后者当前在调用 Qwen 驱动前拒绝。未私自修改冻结共享文件，也未将候选标记为受审。可选原版诊断无法替代生产入口和私有状态门禁，保持任务 50 已阻塞。
- 统一回归补跑 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_qwen_` 及上文探针；本轮 Cargo、单元测试、打包、实机验收均未执行，双架构原生执行数仍为 0。
