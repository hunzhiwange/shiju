# Qwen Code 0.26.7 Windows 回执


## 本轮：Windows 权限闭环与 ARM64 生产组合安装

本轮实现代码并编写独立测试，未运行 Cargo、单元测试、打包或实机。双架构 `cli_local` 已接线：默认 Node/绝对 JS 入口和完整文件树必须匹配当前架构的固定身份，账户路径不附加受管模型标志、不改写本机登录凭据。x64 的受管模式由并行共享接线维护；ARM64 的 `session_model` 继续关闭，技能挂载公共门禁继续拒绝，不将安装或本机来源当作深度共存通过。

- 权限指纹区分原版与受管补丁树，原版只能作为本机来源，不能冒充受管入口。x64 固定 1,418 文件；ARM64 固定 1,403 文件。Windows `initialize` 同时核对供应商名称、0.26.7 版本、启动环境及完整身份后，才设置 `qwen_runtime_verified`，进入现有模式回读、授权和撤权屏障。Node 名称、相对 JS 或额外启动标志不能取得权限。
- 启动 pin 现在从经验证的 JS bootstrap 推导，修复把 `node.exe` 填作 `QWEN_CODE_MANAGED_NPM_PIN.bootstrap` 而未锁住上游自更新入口的问题。Windows 清除继承/显式启动重定向及大小写别名，拒绝本机来源混入请求模型/挂载标志，保留本机 `QWEN_HOME` 和认证配置。未对本机来源注入中继或模型锁。
- MCP 选集构建改用完整 command/args 指纹，补齐原先仅校验 command 会拒绝 Node 入口的问题。Qwen 所有普通工具审批选择一次性选项；MCP 仍要求已选服务、真实工具元数据、活动 prompt 与原调用 ID。现有拒绝优先、活动回合先取消再撤权、回读不符阻断和进程退出失效路径继续生效。此接线不放宽网关尚未支持的技能或 MCP 挂载入口。

### ARM64 实际生产输入

ARM64 使用现有固定 ZIP + 追加固定归档的同一生产原子安装路径，没有修改任务 41 占用的 `windows.rs` 或 `install.py`。主包必须自行提供受审 Node，追加组件不能覆盖解释器；因此选择官方 ARM64 Node ZIP 作主包，四个官方 npm 归档只按精确成员映射提供 CLI 和依赖。npm 原包的 OpenTUI 非 Windows 资源带有共享门禁不接受的路径，清单选择与上游 Windows ACP 包一致的资源范围，没有改名、放宽路径规则或运行生命周期脚本。

| 输入 | 固定版本 | 归档 SHA-256 |
| --- | --- | --- |
| 官方 Node ARM64 ZIP | 22.23.4 | `a8b8cd79cbbb3062435f449591d98dd63730bbbf30ce2d7cc3a6376c236cb111` |
| `@qwen-code/qwen-code` | 0.26.7 | `4cb0587ce0eb368230b128ffd4ff999e7b517865145a26fdab14b7e744c307f0` |
| `@lydell/node-pty` | 1.2.0-beta.10 | `e8e6bd4907394bcb4551dafd7b6e10d524625cd76e78027e1574e4b214a5c509` |
| `@lydell/node-pty-win32-arm64` | 1.2.0-beta.10 | `10c0c1ae65408d50d0891fa6f6a5cb34353dc844e2c06df8c30fd0f3f1335592` |
| `@vscode/ripgrep-win32-arm64` | 1.18.0 | `d234572a1a7f2e76ab9ee4ad0dc707ed0506d5673e9cefc084bbcff3485295ea` |

已静态核对 Node 官方 SHASUMS256、npm 完整性、每个所选成员摘要和六个实际安装 Windows PE 均为 `0xaa64`。Node EXE 与已固定 npm Node 候选的摘要相同，ripgrep 安装到供应商 `getBuiltinRipgrep` 的 `vendor/ripgrep/arm64-win32/rg.exe`，不通过 PATH/仿真回退。保留相应许可证；未交付原生麦克风、clipboard 或 OpenTUI。排除原包 x64 ripgrep 和 17 个 OpenTUI 文件，仅把所选固定内容写入生产树。Node 主 ZIP 的 SHA-256 来自[官方校验表](https://nodejs.org/dist/v22.23.4/SHASUMS256.txt)，ARM64 搜索输入来自[微软维护的 npm 包](https://www.npmjs.com/package/@vscode/ripgrep-win32-arm64)。

两个架构消费同一内置 `qwen.patch`，ARM64 五个 JS 输入与 x64 的受审输入逐项相同，并固定相同输出。整树权限摘要：x64 受管 `40010e2b33815279b42595e4ede1f4c31713177e8afd1abfbfead88abec4ecf2`、原版 `80b89bc22d6fc9b2c0126d003f5ab67dd0f1729eb4d7d6ce89186279e7c64df6`；ARM64 受管 `64e27560e97f3193b2bd6dc2c1e0c72f98153e18349b037cdab39a1d9123c08b`、原版 `c19ddfa7fadbca13862a2cec76973d696d31e12383aff1850b1b7e1161c706d8`。摘要包括解释器、JS、原生辅助件和完整运行文件清单，不能跨架构复用。

### 新增用例与统一回归

已编写启动 pin/本机凭据保留与环境冲突、双来源参数和权限摘要、Windows ACP 授权/撤权回读、ARM64 真实生产安装函数、原生 Node/JS 发现与错误摘要拒绝的独立用例。更新探针：双架构均做真实生产冷装、发现、幂等及三类篡改恢复；随后从网关 PUT 选择本机来源并核对选集回读。ARM64 另断言受管模型来源拒绝。所有新增用例未执行，不报告运行通过或有效原生用例。

```powershell
py -3 -m unittest discover -s scripts/tests -p "test_qwen_windows*.py"
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy --lib windows_qwen_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-client --lib windows_qwen_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-client --lib acp_full_access_qwen_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --test acp_qwen_windows qwen_windows_
py -3 scripts/verify_acp_windows.py --agent qwen --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

原生账户首次真实回复、登录/失效/退出、模型回读、取消与 Job 回收仍需授权 Windows x64/ARM64 回归；本轮原生执行数均为 0。原生依赖现已齐备，剩余实施边界是 Windows 技能扫描/挂载和受控 MCP 共存生产接线、ARM64 受管来源逐能力收口；不再把 Node/JS/ConPTY/ripgrep 缺包作为阻塞。以下旧回执为历史阶段记录。


## 2026-12-03 受管 x64 制备与驱动实施

本轮已实际制备受管运行树，不再停留于原版安装：生产 x64 合约固定五个原版输入和补丁输出，新增内置 `qwen.patch`（SHA-256 `220d2f4856963a2e9b0bbb08e9aa6cebec552cb550e0f4d18a3d0a9bfc09590e`）。私有制备目录为 `/tmp/shiju-qwen-windows-managed-20261203-v2`，`runtime/` 内含完整 1,418 文件，`receipt.json` 保存来源、摘要及零供应商进程执行记录。原版输入缓存 `/tmp/shiju-qwen-win.2dJQQI/qwen-win-x64.zip` 已按固定 SHA-256 回读；没有下载新版本或纳入无来源文件。

制备入口 `patches/acp-model-source/qwen/prepare_windows.py` 校验 ZIP、完整原版清单、受审 recipe 和五个输出，再生成生产 unified patch 与合同。首次无上下文 diff 暴露共享补丁器对纯插入行的定位差异，现改为一行上下文，使用生产 `apply_reviewed_patch` 重新制备后 1,418 文件摘要全部一致；这是制品制造步骤，不是单元测试或实机验收。Windows 权限指纹固定整个运行树为 `40010e2b33815279b42595e4ede1f4c31713177e8afd1abfbfead88abec4ecf2`，包括 Node、脚本、权限实现及原生依赖，不只识别 Node 名称。驱动验证完整 Node/JS 安装身份，私有 QWEN_HOME 与请求凭据随 profile 回收，历史按租户/项目/会话持久化并跨模型修订保留；Windows 受管环境使用既有清空继承凭据路径。

已编写 Windows 私有配置正向用例（主辅模型、私有中继、回收）、历史轮换隔离用例、权限身份及制备单元测试；尚未运行。`cli_local` 仍关闭。第一阶段暂不打开 `session_model`，等待本波任务 115 的共有文件写入完成后立即接续以下精确接线，避免并发覆盖：

- `model_source/profile.rs::new_for_agent` 允许 Qwen 分配既有私有目录，但分配前验证空配置环境与完整 Qwen 安装身份；`bind_state_root` 为 Qwen 持有状态父目录 guard。
- `managed_runtime/windows.rs::verify_launch` 对 Qwen 受管参数先调用 `acp_access_policy::access_policy::qwen::verified_entry` 核对完整固定树与精确七项受管后缀，再用前三项基参数核对已发现安装，不放宽其它 key 或本地来源。
- `windows.rs::native_directory` 给 Qwen 受管补丁单独的摘要目录身份，避免旧原版 0.26.7 目录与补丁版冲突；同步本卡回环夹具位置。
- `acp-client/src/client/process.rs` 的 Qwen NPM pin 使用 Windows argv 首项的绝对 JS 作为 bootstrap，不得误把 node.exe 写入 bootstrap。

制备复跑（不执行供应商代码）：

```powershell
py -3 patches/acp-model-source/qwen/prepare_windows.py --archive "$env:SHIJU_QWEN_FIXED_ZIP" --output "$env:SHIJU_QWEN_PRIVATE_OUTPUT"
```

回归沿用下文定向命令，新增 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy windows_qwen_`。完整受管树的权限身份原生静态验证需设 `SHIJU_QWEN_WINDOWS_REVIEWED_RUNTIME` 指向上述 `runtime/`，再单独运行 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy windows_qwen_permission_identity_matches_reviewed_tree -- --ignored --exact`（名称需包含实际模块路径时使用定向过滤并确认命中数）。Cargo、单元测试与原生验收继续留待统一回归。

x64 已按共享提交 `16d86e170a` 接入固定 ZIP 的生产安装与发现，原生命令与 JS 参数共用完整身份核验。当前只开放安装和发现，`cli_local`、`session_model`、技能和正式会话均未开放。ARM64 仍是待审候选。任务 50 保持已阻塞，以下为静态制品核对和已编写接线，运行验证留待统一回归。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.json)

## 固定制品与运行文件

| 架构 | 制品与入口 | 当前范围 |
| --- | --- | --- |
| x64 | 官方 `qwen-code-win-x64.zip`，包内 Node 22.23.4 与 `qwen-code/lib/cli-entry.js --acp --experimental-skills` | `reviewed` 安装合约，两个模型来源均为 false |
| ARM64 | Qwen 固定 npm 与 `node-win-arm64` 22.23.4、ARM64 ConPTY 候选组合 | `pending`，无固定完整 ZIP，安装、发现和两种模型来源继续拒绝 |

x64 ZIP 大小为 73,809,891 字节，SHA-256 `e833ff403912a7621cf12669fd5d2014af2f1f6198c07f259ee5d8fc46fc533d`。本轮从本地同摘要归档读取各项字节并固定 1,418 个文件的 SHA-256；没有运行供应商程序。清单覆盖 CLI 的 chunks、workers、package 元数据、内置技能、资源、原生依赖、原版根目录 manifest、许可证以及包内 Node，不仅固定入口或五个补丁文件。完整清单位于生产合约 `x86_64.files`，按文件名排序后连接 `name<TAB>sha256<LF>` 的 UTF-8 SHA-256 为 `14b7416c313d3193d47b71d3d7c2129562b80a6c3793b27a1e97016772f8d2e2`。 [固定版发行](https://github.com/QwenLM/qwen-code/releases/tag/v0.26.7)

七个 Windows PE 已静态核对为 `0x8664`：Node、ripgrep、clipboard addon、ConPTY 的两个 addon、OpenConsole 与 conpty.dll。合约固定其全部摘要，运行发现继续核验整个安装树及 Node 架构；本地静态 PE 读取不计作原生进程架构回执。供应商签名、Authenticode 信任链和设备上的原生运行仍待验。

生产安装只从同一固定 ZIP 白名单提取文件，不调用 npm、不启动 npx 或 cmd。Node 发行物中的 npm/corepack、命令 shim 不进入安装树。CLI 的可选 `@qwen-code/audio-capture` 包共八个文件也不进入此 ACP 安装树；它仅由原生麦克风采集路径动态加载，供应商 package.json 将其列为 optionalDependency。其原生文件 `@qwen-code+audio-capture.node` 不符合当前共享路径门禁，本轮不放宽共享门禁、不改写供应商代码，也不交付原生麦克风采集能力。该取舍不证明其他音频能力通过。需要麦克风时须由任务 53 补受审路径支持，再由本卡补齐这八个固定文件及验证。

## 生产安装和启动身份

共享安装器在私有暂存目录下载并校验固定 ZIP，逐项核验提取文件，在发布与发现时拒绝遗漏、篡改、额外文件、目录重定向和错架构。生产发现返回绝对 `qwen-code/node/node.exe`，argv 首项为同一安装树内的绝对 `qwen-code/lib/cli-entry.js`，随后仅有固定 ACP 参数。使用共享 `script` 合约，无需再改注册表或共享安装器。

仅核验 Node 命令的旧接口继续拒绝脚本合约。完整安装身份核验必须包含 JS 和参数；共享启动边界清理 Node/OpenSSL 加载器环境。Qwen 技能代码已调用完整身份接口，但公共技能能力门禁仍关闭。生产合约无补丁、`original` 或 `patch_sha256`：此阶段安装的是原版 CLI，不把受管模型补丁误用于本地账户路径。历史补丁及输出摘要继续留在 `candidate.patch`，仅供受管候选审核。ToolSearch 保留供应商默认值。

## 分开的实施断点

| 能力 | 首个实施断点与继续条件 |
| --- | --- |
| x64 安装、发现 | 已接线；冷装、幂等、篡改、重启发现、MSI PATH、取消和失败重试留待原生回归，不能据此宣称可聊天 |
| x64 `cli_local` | `cli_local=false`。Qwen 权限指纹仍按 `cli-entry.js` 为 command 和纯 ACP 参数识别，尚不识别 Node + 绝对 JS 身份；须由任务 53 统一接入完整身份。另需审核原版登录、自更新/重启及配置覆盖、管理员策略、工作区信任、审批拒绝和撤权的 Windows 行为 |
| x64 `session_model` | `session_model=false`。共享 `AcpLaunchProfile::new_for_agent` 尚不允许 Qwen 的 Windows 私有启动目录；Qwen 驱动基础参数尚未接受经核验 JS 首参数。还需接入固定补丁、私有 QWEN_HOME、认证/模型锁与完整请求回读，不能复用原版合约直接开启 |
| Windows 技能/MCP | 完整安装身份校验已具备；技能根、权限指纹、MCP 审批、取消和撤权仍缺 Windows 生产接线及证据，公共门禁继续关闭 |
| ARM64 | 共享层消费固定 ZIP；现有 npm + Node + ConPTY 候选尚未形成带完整依赖的固定 ZIP。上游包内 ripgrep 仅有 x64，需先补原生搜索工具和全部实际加载依赖，再审定安装及来源能力 |

Qwen 驱动已具备 Windows 历史目录 DACL 准备和固定 `C:\ProgramData\qwen-code\settings.json` 管理员路径，四个 Rust 定向测试已编写；这些局部准备不能绕过共享私有启动配置门禁。历史补丁输入在 npm 和 x64 ZIP 一致，写入按 UTF-8 字节避免 CRLF 改写。npm Qwen SHA-256 `4cb0587ce0eb368230b128ffd4ff999e7b517865145a26fdab14b7e744c307f0`，ARM64 Node npm SHA-256 `0d722cd863186c12764c273c73f301c3a79f4a09ec8076d3e519993975e53f64`。 [Qwen 补丁](../../../../patches/acp-model-source/qwen/patch.json) · [Darwin 技能共存基线](../skill-coexistence/qwen.md)

## 待统一验证

本轮另编写六个 Python 测试方法，覆盖合约与能力门禁分离、真实生产安装函数白名单提取及坏脚本拒绝、依赖遗漏/篡改/额外文件拒绝、完整 Node/JS 参数身份、x64 调度断点和冷装/幂等/三类篡改探针。已有 ARM64 探针继续断言安装和两个来源拒绝；Rust Windows 集成测试分别核对 x64 来源拒绝与 ARM64 制品拒绝。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_qwen_windows*.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --test acp_qwen_windows qwen_windows_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_qwen_
py -3 scripts/verify_acp_windows.py --agent qwen --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

使用干净、标准用户的私有网关目录。x64 探针请求生产安装，核对全部安装文件、绝对 Node/JS 发现和幂等，依次修改脚本、chunk、ConPTY addon 的一个字节，验证安装与发现拒绝并恢复原内容；再验证两个模型来源拒绝，深度断点变为 `qwen_windows_model_launch_unavailable`。ARM64 仍报告 `qwen_windows_managed_node_entry_unavailable`。探针不会把安装通过当成深度接入通过。

可选 `SHIJU_ACP_WINDOWS_QWEN_ARTIFACTS` 指向本架构合约 URL 末段命名的候选归档目录，x64 会额外核对完整生产白名单。另设 `SHIJU_ACP_WINDOWS_QWEN_STOCK=1` 可从已核验原版归档运行版本和显式网关握手诊断，使用私有状态与空白管理员配置；结果独立记录，不绕过正式模型来源门禁。

继续沿用 [MCP 基线](../mcp-acceptance/qwen.md) 的默认 tool_search + tool_call 和直接声明对照，覆盖完整服务工具名、同名、取消、上下游 ID 与撤权；恢复、真实模型请求和原生回收另行取证。本轮未执行 Cargo、单元测试、打包、原版握手或 Windows 实机。x64、ARM64 的原生回环和真实模型执行数均为 0，终态、退出码与 Job/目录回收仍无本轮运行证据。
