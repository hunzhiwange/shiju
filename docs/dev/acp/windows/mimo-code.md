# MiMo Code 0.1.17 Windows 回执

网关固定安装 x64 和 ARM64 的原版单文件 ZIP，通过受管目录发现 `mimo.exe acp --pure`。合约只提供安装、制品核验和启动诊断，两个架构的 `cli_local`、`session_model`、原生技能和受管 MCP 均未开放。

## 制品身份

| 架构 | ZIP SHA-256 | `mimo.exe` SHA-256 | PE Machine |
| --- | --- | --- | --- |
| x64 | `0592e55bd48b1441227a00a8bbf5f5a967023d3e01960b799c59ca50abfcda4d` | `6660d301a5d934f6c87ea5039a2a5bf52fe8e088c6c66c40c0ca50c86f575650` | `0x8664` |
| ARM64 | `d8be2fd1e24435f2982bceacfa08e8dfe25a9cf66217e29d1521a5633e78e552` | `3a0c7826b3156193daff3f8bad90c1c3802fcd7646ab63ed4ecc1a3be884b1e4` | `0xaa64` |

两份 ZIP 实际下载并核对了 GitHub 发行摘要、唯一文件、PE32+ 头和架构，PE 证书目录均为空。合约固定 ZIP 和 EXE 的独立摘要，无应用补丁。版本入口由供应商 ZIP 内置，原生 EXE 路径省去 npm、Node 和 npx 包装。网关安装器沿用任务 7 的 `python.exe`、私有目录、白名单解包和安装后复验。上游在固定提交的源码使用 MIT 许可。 [固定发行](https://github.com/XiaomiMiMo/MiMo-Code/releases/tag/v0.1.17) · [固定源码许可](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/LICENSE)

## 共享接线与剩余阻塞

- **原生执行与用户授权**。供应商 `--pure` 只关闭外部插件。原版 `build` 的权限默认包含 `"*": "allow"`，ACP 只把 `permission.asked` 转交宿主。任务 53 的 `f1695da496` 已让 `ensure_desktop_native_access` 对 Windows MiMo 要求当前完全访问授权。网关请求仅在桌面上下文进入这一检查，ACP 客户端启动也仅在绑定桌面工作区时检查。Windows 合约的 `cli_local` 对所有调用者生效，因此仍关闭。启用前需在共享生产入口覆盖无桌面上下文及续接路径，使用现有可信授权并拒绝缺失或撤销授权的启动。原生回归须对照已有、撤销和无授权三种情况。 [固定权限规则](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/agent/agent.ts) · [固定 ACP 审批分发](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/acp/agent.ts) · [网关请求](../../../../crates/libs/llm-runtime/src/acp/request.rs) · [宿主原生启动](../../../../crates/libs/acp-client/src/client/process.rs)
- **会话模型与同端口桥**。原版 `acp.ts` 通过 `Server.listen` 启动 SDK 的内部 HTTP 监听。Darwin 受审补丁改为进程内 `app.fetch`。当前 Windows LPAC 从默认空能力集启动，入口仅接收可执行路径、参数与私有标准句柄，缺少给 MiMo 的私有配置及受控读路径，也无法直接沿用回环 HTTP。现有 MiMo 宿主受管分支硬门禁为 Darwin ARM64 和 Seatbelt，技能分支需要生成并追加 Seatbelt 规则。最小后续接线是复用现有 stdio-only 补丁构建并固定两份 Windows PE，在低权限进程与宿主之间增加请求绑定的私有 IPC，将现有模型/MCP 转发经此通道提供给 MiMo，同时只授予工作区与选中视图需要的读取权。保留独立凭证、目录过滤、逐次审批和取消撤销。完成后才为该路径开启技能门禁和 `session_model`。 [固定 ACP 入口](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/cli/cmd/acp.ts) · [已审补丁](../../../../patches/acp-model-source/mimo-code/stdio-only.patch) · [Windows 隔离宿主](../../../../crates/libs/acp-host-io/src/isolated_stdio/windows.rs) · [现有技能投影](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mimo_code.rs)
- **能力元数据**。任务 53 已让 `annotate_model_source` 在 Windows 省略验证版本和平台。探针断言这两个字段缺席，并对两种来源各发一次实际选择请求，核对网关因缺少已验证的入口而返回 HTTP 400。 [能力注解](../../../../crates/libs/llm-runtime/src/acp/controls.rs)

Linux 提交 `962da9586c` 提供了按调用 ID 绑定审批的候选补丁。Windows 现已移植候选补丁并补构建入口，但没有运行构建，当前共享工作区仍缺 Windows x64/ARM64 补丁 PE 与接收私有配置、限定文件读取和转发模型/MCP 的 AppContainer IPC 入口。 [Linux 候选构建](../../../../patches/acp-model-source/mimo-code/build-linux-candidate.py) · [任务 53 回执](packaging.md)

固定版源码已退役原生 `compose`，历史消息中的该名称会回落到默认代理，显式选择未知代理会拒绝。Windows 回归应以回读的实际模式执行 build 和 plan 目录及权限正反用例，并确认 compose 遗留消息和显式选择的各自行为。原生 shell 依环境在 PowerShell、Git Bash 与 cmd 之间选择，不能把安装或握手证据当作 shell 执行支持。 [固定代理模式](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/agent/agent.ts) · [固定 Windows Shell 选择](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/shell/shell.ts)

## Windows 候选构建实施

新增 [构建入口](../../../../patches/acp-model-source/mimo-code/build-windows-candidate.py)、[独立候选清单](../../../../patches/acp-model-source/mimo-code/windows-candidate.json) 和 [Windows 审批补丁](../../../../patches/acp-model-source/mimo-code/windows-mcp-approval.patch)。源码、锁文件与 stdio-only 补丁沿用已固定摘要；Bun 1.3.14 两架构工具包固定 npm 元数据中的 SHA-512 SRI，下载后校验再解包。来源为 [x64 元数据](https://registry.npmjs.org/@oven/bun-windows-x64/1.3.14) 和 [ARM64 元数据](https://registry.npmjs.org/@oven/bun-windows-aarch64/1.3.14)。固定源码的 `script/build.ts` 已列出 Windows x64、ARM64 原生目标。

入口复用公共探针的 Windows 11 原生进程检查、PE 架构检查和原子 owner-only DACL 目录创建，拒绝提权及仿真宿主。解包拒绝链接、跨根路径、Windows 驱动器/ADS、保留设备名和大小写重名。依赖安装使用冻结锁及禁用安装脚本；构建只选择当前原生目标。产物留在新建私有目录的 `candidate` 下，回执绑定源码、补丁、工具链完整性、目标架构及最终 EXE 摘要，不安装到生产目录。候选回执明确保留 `cli_local=false`、`session_model=false`。

补丁只在 Windows 且存在 `VW_ACP_LAUNCH_REFERENCE` 时约束受管审批：必须有原调用 ID，只接受单次批准，取消或其他选项均拒绝；模型 MCP 调用携带原调用 ID，并拒绝通过会话建立、加载、恢复及分叉参数直连 MCP。它没有提供 AppContainer IPC，也没有改写原版原生工具默认授权。候选不能作为生产来源或隔离替代；共享授权和受控通道接线完成前禁止解除现有门禁。

统一回归时，在两个架构的 Windows 标准用户 PowerShell 分别运行以下命令。`$AcpCandidateParent` 为现有、无重解析点的绝对父目录；脚本在其下新建私有子目录并输出候选路径。上游构建脚本自带版本 smoke test，本轮没有执行。

```powershell
py -3 patches/acp-model-source/mimo-code/build-windows-candidate.py "$AcpCandidateParent"
py -3 -m unittest discover -s scripts/tests -p test_mimo_code_windows_candidate.py
```

新增 7 个单元测试方法，覆盖两架构候选回执、冻结安装参数、输入篡改、Windows 路径与链接拒绝、Bun 入口歧义、非原生宿主及提权拒绝。测试使用本地夹具和 mock，不启动构建或下载。全部尚未执行，不计为通过用例。

## 工具候选 v3（未执行）

消费任务 53 的 `0ec1e5de4` 宿主审批接口，新增 [独立工具消费者](../../../../patches/acp-model-source/mimo-code/windows-tool-channel.mjs) 及 [独立测试](../../../../patches/acp-model-source/mimo-code/windows-tool-channel.test.mjs)。bootstrap 现在将原配置、已选工具的 service/tool/描述/JSON Schema 和无凭证启动引用分开传输。宿主核对定义与审批目录完全一致，只为这些名字设置 `ask` 和 build/plan allowlist，原生默认权限仍为 `deny`。空目录仍走纯模型通道。

固定源码的 prompt 工具目录在受管 Windows 分支消费这些定义，复用原 `ctx.ask` 后的执行与结果归一化流程，不调用原版 MCP 连接或工具发现；禁用该目录的延迟包装，保留原调用 ID。候选在 SDK 读取 ACP 输入前记录实际 session/prompt 身份，工具执行发送 `_shiju/mimo/tool`，包含完整参数、原 callId、sessionId、promptId 和 requestIdentity。模型与工具共用已有继承句柄和同一个递增 RPC 序列，无新监听器、凭证、URL 或直连回退。重复调用 ID 在拒绝后也不能重试；取消、宿主错误和身份改变不发布结果。

宿主严格解析新增身份字段，并在调用已有审批执行器前与当前活动 ACP prompt 及 bootstrap 引用逐项比较。已有审批继续绑定具体工具、原 callId 和完整参数，单次消费，并在选集撤销或 launch 取消后拒绝。`windows-session-pipe.patch` 将固定 ACP 输入观察点与 prompt 目录接到实际消费者；构建入口固定 `windows-tool-channel.mjs` 的额外 SHA-256，复制为供应商源码的 `shiju-windows-tools.mjs`，回执包含该摘要及 v3 修订。固定源提交、依赖锁、三份补丁和其他桥文件继续逐项固定；最终 PE 摘要仅在未来制备时产生。

当前 Windows 网关的已登记消费者中仍没有同时具备该受审 worker、可撤销目录过滤和工具策略约束的 MiMo MCP 执行器；`prepare_mcp_projection` 的非空挂载继续明确拒绝，没有改走 Darwin/Linux 执行器或普通宿主进程。只有将来具备这些既有约束的 `Projection` 才能经 `bind_private_mimo` 提供定义和执行回调。Windows 两架构 PE 未制备，生产双来源与原生技能门禁不变，编号卡保留实施阻塞。

新增 6 个 Node 测试覆盖选中 schema、完整参数和真实 prompt 身份的正向帧、原结果回传、拒绝后重放、缺身份/取消零转发、撤权后的迟到结果和非法目录。Rust 独立测试补当前 prompt/launch 精确匹配、审批目录与定义一致性及仅选中工具 `ask`；Python 制备夹具补新输入摘要回执断言。以上测试及所有构建、打包、实机验证均未运行。统一回归追加：

```powershell
node --test patches/acp-model-source/mimo-code/windows-tool-channel.test.mjs
py -3 -m unittest discover -s scripts/tests -p test_mimo_code_windows_candidate.py
```

## 待回归

### 生产接线续接（未运行）

已消费任务 53 的 LPAC 独立继承会话句柄，并在 Stakpak actor 提交 `cc5ec9ec0d` 落地后接入 MiMo 专属会话租约。网关在创建模型监听器或 MCP 投影前拒绝本路径的工具挂载，随后绑定当前模型 backend/host，普通 ACP actor 经 duplex 连接专属 LPAC runner。runner 重新核验生产制品合约后启动 `acp --pure`，仅将会话 cwd 指向 LPAC scratch，禁止子进程请求文件、终端和审批能力。取消、断连、提示终态均关闭会话句柄并等待 Job 回收，再撤销模型 binding；缺绑定不会回退普通进程。

候选 v2 新增 `windows-session-pipe.ts` 和入口补丁，构建入口固定两者摘要并复制到供应商源码。ACP 启动先从独立句柄领取一次宿主配置；模型流使用递增 RPC ID 和 open/read/close，保留 SSE 原始字节。合成 URL 只在进程内转换为私有 RPC，其他网络目标拒绝。宿主只在活动 prompt 期间转发模型请求，并沿用现有生产模型 handler 的身份、路由、用量和撤销校验。配置不携带真实令牌，所有原生工具及 MCP 默认拒绝。Bun FFI 的 Windows 原生句柄读写尚未运行验证。

Windows MiMo 网关请求现在分别读取桌面上下文和非桌面的宿主作用域上下文；后者复用已核验租户、会话及工作区的 `gateway_native_context`。请求 JSON 中的 cwd/fullAccess 不构成授权。没有宿主上下文直接拒绝；原版原生入口在实际启动参数生成处还必须具备宿主绑定工作区、当前完全访问及 ApproveAll。受管模型入口只能使用隔离 actor，不能借原生授权绕行。

此轮补齐的是生产模型通路及原版原生授权约束。**尚未补齐本 key 的受管文件读取、技能视图和逐次审批 MCP broker**；继承句柄本身不提供这些能力，原审批补丁也不等于工具接线。双架构补丁 EXE 尚未制备，两个生产来源继续关闭，任务保留实施阻塞。上文关于缺少模型/配置 IPC 和非桌面授权的历史记录由本节更新，工具路径缺口继续有效。

新增独立 Rust 测试覆盖普通 ACP 生命周期与等待清理、零 PID、启动错误脱敏、租约撤销、无绑定禁止回退、当前原生授权、一次性配置、RPC 重放与目标拒绝、挂起模型取消和模型身份隔离；扩展候选构建夹具以包含第三份补丁及桥文件。全部未执行，不能计为通过。统一回归追加：

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-client --lib windows_mimo_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-host-io --lib windows_mimo_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p model-relay-http --lib windows_mimo_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_mimo_
```

在 Windows 11 两个原生架构各执行一次。探针通过私有生产网关检查冷装、发现、重装幂等、摘要篡改拒绝、能力回读、EXE 版本和网关握手诊断。当前深度预期的首个能力缺口为 `mimo_windows_process_and_mcp_sandbox_unavailable`，前置断言失败优先报告。握手诊断不发送提示，不能作为逐工具或模型运行证据。

```powershell
py -3 scripts/verify_acp_windows.py --agent mimo-code --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_mimo_code_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_mimo_code
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_mimo_code_
```

接线完成后继续验证实际模式目录、原生读取及目标 MCP 同调用 ID 回传、拒绝零转发、撤除、取消释放桥与子进程、会话恢复、网关重启后发现及账号边界。回环和已授权真实模型分别记数。此次仅静态检查制品和源码，运行验证数为零。Cargo、测试、打包、Windows 标准用户、进程退出和回收皆未执行。
