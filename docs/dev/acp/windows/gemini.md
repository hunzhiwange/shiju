# Gemini CLI Windows 回执

任务 41 的双架构生产安装已接线：正常网关安装入口直接下载官方固定 Node 22.22.3、Gemini CLI 0.66.0、ConPTY 1.1.0 与 Node 许可证，在私有暂存内组装并验证后原子发布，无须托管 ZIP。两架构合约现为 `reviewed` 的 `components` 配方，均固定 5 个来源、475 个最终文件。此状态仅开放安装和发现；`cli_local`、`session_model`、工具及技能门禁未升档，编号卡因受管状态和原生证据继续保留。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/gemini.json)

## 制品静态核对

| 候选 | x64 | ARM64 |
| --- | --- | --- |
| Gemini CLI 0.66.0 | 共用 npm 归档，SHA-256 `269734d35287fbd8ed2982534258ecf4a95f184b6e06e6732e0d6850c28701d9` | 同左 |
| Node 22.22.3 | `node.exe` PE `0x8664` | `node.exe` PE `0xaa64` |
| ConPTY 1.1.0 | `@lydell/node-pty-win32-x64`，两项 `.node` 为 PE `0x8664` | `@lydell/node-pty-win32-arm64`，两项 `.node` 为 PE `0xaa64` |

- 读取官方下载的 npm 归档，校对注册表 SHA-512 完整性、原包七个补丁输入 SHA-256 和 Node 发布摘要。Gemini 的 Apache-2.0 归档自带 JS bundle，声明 Node ≥20，无常规 npm 依赖。候选入口为已核验的绝对 `node.exe` 加绝对 `bundle/gemini.js`，随后只传 `--experimental-acp`。ConPTY 候选固定 MIT 的 `@lydell/node-pty` 和对应架构预构建包。上游优先加载该实现；传统 `node-pty` 与 `@github/keytar` 为原包另列可选项，候选未纳入。实际 PTY、登录与凭据存储行为待验证。npm 注册表签名和 Node Authenticode 信任链尚未验证。 [固定 npm 包](https://registry.npmjs.org/@google/gemini-cli/-/gemini-cli-0.66.0.tgz) · [上游发布](https://github.com/google-gemini/gemini-cli/releases/tag/v0.66.0) · [PTY 加载顺序](https://github.com/google-gemini/gemini-cli/blob/v0.66.0/packages/core/src/utils/getPty.ts) · [Node 摘要](https://nodejs.org/dist/v22.22.3/SHASUMS256.txt)
- macOS 历史补丁保留同版入口文件，修改其加载的六个 bundle 成员。合约保存补丁摘要与参考产物摘要，探针核对原始输入及参考表。补丁才声明 `--shiju-model-source`、按会话隔离的历史根和可信项目内的技能视图，并为挂载 MCP 与技能确认附带单次审批元数据。Linux v4 另有 Linux 专用 MCP 补丁与摘要。Windows 补丁产出和运行行为待复验。 [历史补丁说明](../../../../patches/acp-model-source/gemini/README.md) · [Linux 回执](../mcp-acceptance/linux/gemini.md)

## 任务 53 共享接线

1. **正式 ZIP 阻塞已移除。** `windows.rs` 校验组件来源、SHA-256、下载长度、完整成员尺寸/摘要、目标路径无冲突及最终整树清单；正常 `install.py --windows-native` 分派到 `windows_components.py`，复用有界严格 TAR 解包。不执行 npm、生命周期脚本、供应商程序或安装后脚本。Node 许可证从官方 v22.22.3 tag 固定，归档内许可证保留。双架构分别固定 Node 与对应 ConPTY 包，完整 argv 为绝对 Node、绝对 JS、`--experimental-acp`。发布前后及发现时复核 475 文件身份、长度和所有 EXE/DLL/Node 原生模块架构，沿用私有 DACL、重解析点拒绝、幂等发现和原子重命名。公共配方当前由 Gemini 实际消费，未改其他 key 的契约或同意路由。
2. **受管启动与管理员配置。** `AcpLaunchProfile::new_for_agent` 的 Windows 私有目录仅对 GLM 开放；Gemini 驱动还限定 `gemini` basename、拒绝非 Unix 私有历史、在 Windows 误用 `/etc`。复用受保护 DACL、所有者和重解析点校验，并按租户、项目、会话、供应商、模型及绑定分代隔离持久历史。改用完整的 Node/脚本/ACP 参数身份，在附加受管标志前锁定入口；统一网关和 ACP 宿主核验。0.66.0 在 Windows 从 `C:\ProgramData\gemini-cli\settings.json` 读取系统设置，默认从同目录读取 `system-defaults.json`，两个路径各有环境覆盖。按上游顺序读取并保留生效的管理员与目录信任策略，再写私有配置；无法核验或有管理员模型/认证冲突时明确拒绝。验证覆盖环境、工作区配置及系统 auth 冲突，确认上游安全文件检查实际加载生成配置并保持回环模型绑定。 [固定版设置实现](https://github.com/google-gemini/gemini-cli/blob/v0.66.0/packages/cli/src/config/settings.ts) · [启动配置](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [Gemini 驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/gemini.rs)
3. **技能、工具与权限。** 共享 `skill_mounts::validate` 目前直接拒绝 Windows。Gemini 技能与 ACP 宿主审批还使用只核验命令的逻辑，两处都需要同一套完整 Node/脚本身份，再限定活动提示、已挂载服务、工具和允许一次/拒绝选项。供应商 MCP 发现先检查项目受信任；继续使用受测私有目录的显式授权，保留未授权项目的失败对照。验收探针共享 MCP 夹具目前固定 SSE，将 stdio 审计接入同一轮次接口，再按实际 `initialize` 能力测 HTTP/SSE。 [技能门控](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [ACP 宿主审批](../../../../crates/libs/acp-client/src/client/event_client.rs) · [供应商 MCP 信任门禁](https://github.com/google-gemini/gemini-cli/blob/v0.66.0/packages/core/src/tools/mcp-client-manager.ts)

## 待统一执行

续办已在 Gemini 独占探针补入固定补丁的实际产物核对。提供候选归档时，探针在完整归档及原始成员摘要通过后，在内存中按精确行号与上下文应用 history 补丁，逐项校验全部参考产物 SHA-256（包含未改动入口），并记录 `gemini_candidate.patch_outputs_checked`。重复文件段按补丁顺序处理；上下文、行数、路径或输出摘要不符均拒绝。该路径不依赖 Windows 上的 `patch`、npm 或 shell，不改动原版对照运行树，也不发布受管能力。未提供归档时该字段为 `false`。新增单测覆盖重复文件段、原版保持、上下文/行数/路径篡改和输出摘要错误，尚未执行。

2026-12-03 续办已复用任务 53 的 Node/JS ZIP 入口，新增 `patches/acp-model-source/gemini/prepare_windows.py`。脚本在同架构 Windows 原生进程中创建 owner-only DACL 私有目录，从固定输入复制并复核 Node 与三个 npm 归档，不联网、不运行 npm 或生命周期脚本。所有归档成员保留在完整运行树，路径须满足共享 scope、设备名与大小写约束；逐项核对 EXE/DLL/Node 模块 PE 架构。`stock` 原样保留，`managed` 预应用受审 history 补丁并核对摘要。ZIP 固定排序、时间戳与元数据，使用 STORED 消除压缩器版本差异。输出完整 `files` 摘要、ZIP 大小/摘要及原生文件清单。

`candidate.json` 保持 `pending`，其 `artifact` 是对接共享 `bin`/`script`/`args` 的草稿，故意缺少尚不存在的 `archive_url`，两个模型来源为 `false`。受管版 ZIP 已预应用补丁，未来发布合约不能再次填 `original`/`patch_sha256` 或安装补丁；Windows 独占 `.patch` 继续为空，来源补丁摘要另留在候选回执。脚本拒绝覆盖已有候选，并清理自有暂存目录。新增 `test_gemini_windows_candidate.py` 覆盖双架构两种 ZIP 的可重复性、全文件摘要、原版保持、源篡改、错架构、覆盖拒绝、scope/设备名及额外原生辅助件。脚本与测试均未执行。

以下命令仅供后续获授权的双架构原生制备；本轮未运行。`$GeminiInputs` 为固定输入绝对目录，`$AcpPrivateParent` 为既有私有目录的父目录。ARM64 改用 `--architecture arm64`；原版与受管版分别制备并审计。

```powershell
py -3 patches/acp-model-source/gemini/prepare_windows.py "$GeminiInputs" "$AcpPrivateParent" --architecture x64 --variant stock
py -3 patches/acp-model-source/gemini/prepare_windows.py "$GeminiInputs" "$AcpPrivateParent" --architecture x64 --variant managed
py -3 -m unittest discover -s scripts/tests -p test_gemini_windows_candidate.py
```

当前首个实施断点转为 Windows 受管状态、管理员设置继承、私有历史 DACL，以及活动提示和工具/技能审批门禁；原生签名、模块解析闭包、安装/取消/重启与登录、真实 ACP/MCP 和 Job 回收仍待统一回归。官方输入安装已不依赖另外发布 ZIP；上方离线 ZIP 脚本保留为可选复核工具。

本轮仅静态读取固定 npm 归档并校对 SHA-256/SHA-512，记录 Gemini 449 个成员、PTY 18 个成员、各架构原生包 6 个成员的完整尺寸与摘要，未解包到运行树。生产入口、Rust 合约及 PE/整树身份测试已编写；Python/Rust 语法及差异检查不等于执行测试。不得将安装可用代码当作模型或权限证据。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_windows_acp_components.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_acp_components_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_gemini_
```

在 Windows 11 x64、ARM64 原生标准用户环境各执行一次。可选的 `SHIJU_ACP_WINDOWS_GEMINI_ARTIFACTS` 指向包含本架构 `node.exe`、`gemini-cli-0.66.0.tgz`、`node-pty-1.1.0.tgz` 和对应 `node-pty-win32-<arch>-1.1.0.tgz` 的绝对目录。探针调用正常安装入口、核对完整安装树及绝对 Node/JS 发现，并检查幂等、两种模型来源的拒绝及版本/平台证据字段，预期以 `gemini_windows_managed_state_unavailable` 标记剩余深度验收断点。设置 `SHIJU_ACP_WINDOWS_GEMINI_STOCK=1` 后，探针额外在自有私有目录中从固定归档准备原版，通过 Job 核对原生进程架构、CLI 版本、受管参数拒绝和探针子进程回收，再调用临时网关的自定义命令诊断取证 ACP 初始化状态。该诊断只返回状态，原始握手传输与会话字段仍须单独取证。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_gemini_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent gemini --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

- 原版同版对照先记录真实入口的版本、原版拒绝受管标志、ACP `initialize` 声明的协议版本、鉴权方式、会话与 MCP 传输。再测冷装、取消、重试、幂等、重启发现、篡改拒绝和 MSI 网关环境。分别测 `cli_local` 登录、失效、退出和重登，以及 `session_model` 管理员认证冲突、回环私有模型的实际请求、网关选模回读和账号/租户隔离。真实服务使用已授权的私有入口。
- 以同版原版与受管候选分别验证可信/不可信项目，覆盖无挂载、挂载、撤除和拒绝四轮，核对同一轮的官方只读工具与 MCP 工具结果按原调用 ID 进入模型续轮。单次许可只执行一次，拒绝或撤除后无未授权调用；另核对项目与全局技能、同名冲突和恢复更新选集。
- 依据实际握手覆盖 `session/new`、流式提示、取消、超时、崩溃、停止以及 `load`/`resume`、恢复后原会话 ID、网关重启与 SSE 重连。分别记录两个架构、回环与真实模型的有效用例数、脱敏调用 ID、流终态、退出码、制品身份和 Job 进程回收。

本轮只做静态资料和归档核对、网关探针及单元测试编写。Cargo、单元测试、打包和 Windows 实机均未运行。两个架构的原生回环与真实模型用例执行数均为 0，终态及进程回收待取证。
