# siGit Code 1.7.10 Windows 回执

2026-12-02 静态核对了固定源码和 x64、ARM64 官方原版。两架构合约均为 `pending`，当前生产网关的首个预期断点是缺少受审托管制品。共享安装器已支持固定 ZIP 和单文件 PE。官方 EXE 缺少 ShiJu 受审补丁提供的逐次工具审批、关闭文件和终端回调失败后的原生回退，以及禁用环境发现的约束。固定原版摘要可用于来源对照。 [固定发行](https://github.com/getsigit/sigit/releases/tag/v1.7.10) · [受管安装器](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py) · [宿主边界补丁](../../../../patches/acp-model-source/sigit/host-boundary.patch)

| 架构 | 原版制品 | 字节数 | EXE SHA-256 | PE Machine |
| --- | --- | ---: | --- | --- |
| x64 | `sigit-win-amd64.exe` | 73659904 | `332057a6219dfdf2fdce1e515b80a1c75912ec34723b28e4816071e6aa751afc` | `0x8664` |
| ARM64 | `sigit-win-arm64.exe` | 60732928 | `ec2452dc1eef001ed85f7ab0efb58db5cec52dfebcf261021e6d1715a56f92d1` | `0xaa64` |

两个下载的摘要与 GitHub 发行元数据一致，均为 PE32+ 控制台可执行文件，PE 证书目录为空。上游发布工作流分别使用两个 MSVC 原生目标，并检查静态 CRT。版本固定为 1.7.10，对应 `sigit --acp`。原版启动和运行时依赖回读待双架构复测。上游 Apache-2.0 允许构建修改版，分发时保留 LICENSE 和 NOTICE。固定源码归档 SHA-256 为 `088809cfc43ceda419913488390a65e830ac8ff66f1b5dd14a8d833d6b46369e`。既有宿主边界补丁 SHA-256 为 `419c0cc2e4572084c6479cfcaea7f84cd467d362ed97d6bf3037bdb963849ab8`，对该归档的静态适用性检查通过。Windows 衍生 EXE 和平台补丁的摘要待构建并审查。 [上游发布工作流](https://github.com/getsigit/sigit/blob/v1.7.10/.github/workflows/release-github.yml) · [固定源码](https://api.github.com/repos/getsigit/sigit/tarball/v1.7.10) · [LICENSE](https://github.com/getsigit/sigit/blob/v1.7.10/LICENSE) · [NOTICE](https://github.com/getsigit/sigit/blob/v1.7.10/NOTICE)

## 共享接线复查

任务 53 的 `f1695da496` 已接入 Windows 双架构打包准备和只读验收夹具，Windows 能力回读已省略历史 Darwin 验证字段。`cdbd137ec0` 新增固定单文件 PE 安装，复用摘要核验、原生架构校验、私有暂存和原子发布。两种安装格式均可容纳后续受审衍生制品。siGit 的双架构合约仍为 `pending`，共享工作区没有提供含宿主边界补丁的 Windows 候选。新增的反向断言检查安装拒绝原因、发现与启动门禁、模型来源拒绝，以及无原生证据时省略的验证字段。 [打包回执](packaging.md) · [能力注解](../../../../crates/libs/llm-runtime/src/acp/controls.rs) · [Windows 探针](../../../../scripts/acp_windows/sigit.py)

## 仍待接通的生产路径

- **受审入口与私有目录**。本 key 的模型驱动现在先核验 Windows 受审入口、参数及 `session_model` 资格，再为 `SIGIT_CONFIG_DIR` 的适配器目录及会话目录复用 Windows DACL 校验。当前合约在核验期拒绝启动。共享 `AcpLaunchProfile::new_for_agent` 的 Windows 分支也仅接受 GLM。先将固定源码及宿主边界补丁构建成两份可审身份制品，分别固定 EXE、补丁和授权文件；选择 ZIP 时另固定归档摘要，选择单文件 PE 时固定下载长度并保留分发所需授权文件。证实该入口及模型/工具约束后，再将它接入共享私有临时目录、原生 Job 生命周期和仅允许 OS 必需环境变量的启动分支。回归冷装、取消、重试、幂等、重启、安装来源不同的 PATH、错误架构、篡改摘要和环境注入。 [模型驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/sigit.rs) · [私有启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)
- **MCP 与只读索引**。共享 ACP 校验仅接受 siGit 在受管 macOS 启动的显式 stdio；供应商受审分支调用 Seatbelt 和系统 SQLite，原版 stdio 曾继承宿主环境。Windows 现有 LPAC 标准流入口是离线的，缺少此 key 的会话代理和只读索引读访问。最小接线可参考现有受审 Linux 定向投影补丁，给 Windows 受审进程发放会话绑定的工具目录，按调用 ID 持有单次授权，并经现有 Windows 隔离标准流执行。只读 SQLite 边车由宿主在私有副本准备，进程需要的索引读取走受控通路。禁止传递模型凭据、额外网络权能或任意工作区映射给 MCP 进程。Windows 传输和文件授权接线完成后再启用相应供应商分支，验证拒绝无调用、取消立即撤销、清空挂载及进程回收。 [ACP 选择校验](../../../../crates/libs/acp-client/src/client/protocol.rs) · [Windows 隔离标准流](../../../../crates/libs/acp-host-io/src/isolated_stdio/windows.rs) · [Linux 投影补丁](../../../../patches/acp-model-source/sigit/linux-mcp.patch) · [历史 MCP 回执](../mcp-acceptance/sigit.md)
- **技能投影与文件回调**。共享挂载门禁目前拒绝 Windows；siGit 专属挂载代码按链接注册已验证选集，供应商扫描在 Windows 即使收到目录也无可用分支。Windows 最小接线是由宿主用现有工作区文件边界读取有界元数据，按固定顺序合并项目与会话选集，再将其交给受审入口。正文及附件继续逐次审批并走宿主回调。验证同名优先级、拒绝和撤除、重解析点与硬链接、取消、恢复时重新授权。 [共享技能门禁](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [siGit 选集](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/sigit.rs) · [历史技能回执](../skill-coexistence/sigit.md)


## 待回归

在 x64 与 ARM64 原生 Windows 11 标准用户环境分别运行。可将同架构原版 EXE 的绝对路径填入 `SHIJU_ACP_WINDOWS_SIGIT_CANDIDATE`，探针默认核对长度、摘要和 PE 架构。另设 `SHIJU_ACP_WINDOWS_SIGIT_STOCK=1` 时，探针复核私有副本后，在独立 Windows Job 中运行原版 `--version`，记录原生进程架构、版本和回收。ACP 握手与会话仍待受控入口。当前预期深度断点为 `sigit_reviewed_windows_artifact_unavailable`，前置断言失败会优先报告。

```powershell
py -3 scripts/verify_acp_windows.py --agent sigit --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_sigit_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_sigit_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_sigit
```

受审入口接通后，与同版原版对照记录 `initialize`、登录、账户或模型切换、流式回复与权限决策。上游 1.7.10 源码已注册 `session/load` 和 `session/resume`，两者均进入共用恢复实现。网关重启、更新选集、恢复同 ID、SSE 重连以及权限变化仍需在两个原生目标上确认。挂载轮校验官方读取和 MCP 结果都以原调用 ID 进入续轮；无挂载、撤除、拒绝与取消按轮核对下游零调用。原生进程、网关、MCP worker、私有状态与临时目录回收均需观测。回环与获授权真实模型分开计数。 [上游 ACP 实现](https://github.com/getsigit/sigit/blob/v1.7.10/crates/cli/src/main.rs)

本轮完成制品和源码静态核对。Cargo、单元测试、打包和 Windows 原生验收均未运行；回环及真实模型用例数为零，协议终态、进程退出码和回收观测未采集。


## 2026-12-03 继续实施：原生候选构建入口

新增 [候选构建器](../../../../patches/acp-model-source/sigit/build_windows.py) 和
[固定输入清单](../../../../patches/acp-model-source/sigit/windows-candidate.json)。
重新下载固定 1.7.10 源码，归档摘要仍为上表记录值；另固定 Cargo.lock、LICENSE、NOTICE
摘要。构建器沿用现有 Windows 私有 DACL、Cargo 槽位及 Job 回收接口，只接受标准用户与
相匹配的原生 MSVC Rust host。选择 1.99.1 作为候选构建工具链，上游仅声明 stable，
该选择尚待双架构构建确认。源包先完整核查 Windows 路径别名、ADS、保留名、硬链接与
大小写碰撞，再提取普通文件；开发用符号链接不落地。补丁摘要须先匹配，构建前后核对
锁文件及归属文件，保留上游静态 CRT 标志。产物附带 LICENSE、NOTICE 及实际 PE 摘要。
候选回执明确关闭 managed launch、cli_local、session_model、MCP 和 skills。

已编写 8 项独立单测，覆盖不安全归档无落盘、开发链接不落地、双架构 Rust host、
错误 PE 不出回执、补丁篡改不建目录、锁文件和许可篡改、拒绝提权构建。
本轮只做静态解析、输入摘要与补丁适用性检查；未执行这些单测、Cargo、打包或原生验收。

后续获准的两个原生环境分别执行：

```powershell
py -3 -m unittest discover -s scripts/tests -p test_sigit_windows_candidate.py
py -3 patches/acp-model-source/sigit/build_windows.py "$env:TEMP"
```

首个生产断点仍为 `sigit_reviewed_windows_artifact_unavailable`。新增构建入口提供了
替代官方原版的可审候选生成路径，但未产出或批准 EXE，未改变 pending 合约。
候选构建后仍需 Windows 私有启动目录和最小环境接线、逐调用授权 MCP 投影与只读索引、
宿主读取技能元数据及附件的接线，不能直接套用 Linux 补丁或解除生产门禁。
任务 53 负责冻结共享文件的后续接线；需要外部提供两个原生标准用户构建/回归环境及
审查后的 EXE 摘要与依赖回执。本 key 当前没有正向原生执行证据。

补充修复候选生成时的 Git 环境边界：补丁应用使用最小环境并限制仓库向上发现，
避免构建目录位于现有 checkout 之下时静默跳过补丁，或受到 GIT_DIR 与配置注入影响。
新增反向单测已编写，未执行。
