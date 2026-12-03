# OpenCode Windows 回执

任务 46 接入 OpenCode 1.19.5 的双架构生产网关安装与发现。两份合约固定原版 `opencode.exe`，通过现有内置 ZIP 安装器核验并发布。生产会话仍阻塞于内部 HTTP 服务需要由宿主按进程注入认证，以及 Windows 私有模型配置与受限执行接线。两个模型来源保持关闭。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/opencode.json)

## 制品静态核对

| 原生目标 | 官方 ZIP SHA-256 | `opencode.exe` SHA-256 |
| --- | --- | --- |
| x64 baseline · PE `0x8664` | `e4dac5cd38a182a24e7b3e18853f01d08cdb137e50b3bd1397c1a89e54d28c63` | `6f15c8f241f3df22375f174753193a71c488f6c0a6bbbae3f9fa34d112673b7b` |
| ARM64 · PE `0xaa64` | `5d49139bd917511ff35a3c06065c9f47918346668f05ea020e778286f302fbb7` | `83ced6c9fe84f287768a04bf0abc522489373ebc2f0bfb1de48bb692fb5833ea` |

两份 ZIP 下载后与 GitHub 发行资产摘要一致，均只包含一项 PE32+ 可执行文件。x64 固定官方 baseline 以覆盖缺少 AVX2 的 x64 主机。两份 PE 头均带证书表，Authenticode 签名与信任链留待原生校验。项目及 npm wrapper 使用 MIT 许可。 [固定发行](https://github.com/anomalyco/opencode/releases/tag/v1.19.5) · [资产摘要](https://api.github.com/repos/anomalyco/opencode/releases/tags/v1.19.5) · [上游许可](https://github.com/anomalyco/opencode/blob/v1.19.5/LICENSE)

固定 npm 包 `opencode-ai@1.19.5` 随包的同名 `bin/opencode.exe` SHA-256 为 `21c366f53283d5b5e1cdbbec2aafc98286b4c1075a4c3d5afd5ce1f5c9bf46dd`。其 `postinstall.mjs` 选择并复制或硬链接对应架构的真正二进制。已按 npm 发布的 SHA-512 完整性核对 wrapper 和两个目标 npm 归档，对应架构包内的 PE 与表中 ZIP 入口逐字节同摘要。生产入口通过网关获取固定 ZIP，安装先决条件沿用 Windows 安装器的 `python.exe`，无需 npm 生命周期、Node 或 `npx`。Git、文件搜索等原生工具的实际运行依赖待复验。 [npm wrapper](https://registry.npmjs.org/opencode-ai/1.19.5) · [x64 baseline 包](https://registry.npmjs.org/opencode-windows-x64-baseline/1.19.5) · [ARM64 包](https://registry.npmjs.org/opencode-windows-arm64/1.19.5)

## 任务 53 共享接线

1. **认证内部 HTTP 服务是生产启动的首个实现断点。** 固定上游 `acp` 命令在接受 ACP 帧前先监听内部 HTTP，自带 SDK 会复用 `ServerAuth.headers()`。上游从全局设置读取端口、地址和 mDNS，故合约显式固定 `acp --hostname 127.0.0.1 --port 0 --no-mdns`。上游只有设置非空 `OPENCODE_SERVER_PASSWORD` 时才要求认证。Windows 已核验的启动入口在共享 `AcpClient::spawn_child_at` 内构造，需在最终子进程环境注入一次性密码，确保大小写别名或继承值无法覆盖。密码只存在于该子进程环境，避免流入可持久化的 agent 配置、会话记录与诊断。双架构验证请求无认证或凭据错误时被拒，ACP SDK 仍可连接，关闭后监听和子进程均回收。通过后再开放 `cli_local`，沿用现有全访问授权门禁，验证无授权时的拒绝。探针的隔离诊断单独使用临时密码。 [ACP 入口](https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/cli/cmd/acp.ts) · [监听参数](https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/cli/network.ts) · [上游认证](https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/server/auth.ts) · [宿主启动](../../../../crates/libs/acp-client/src/client/process.rs)
2. **私有模型和登录。** Windows 的共享 `AcpLaunchProfile::new_for_agent` 只给 GLM 建私有目录。OpenCode 驱动已按固定 Windows 合约校验完整监听参数，私有状态目录复用 Windows 私有 DACL、所有权及重解析点校验；管理员策略仍明确拒绝，生产 profile 也尚未接通，不能据此开放模型来源。上游从 XDG 根取配置、缓存、凭据数据和状态，通过 `OPENCODE_TEST_HOME` 定位专属扫描 home。Windows 管理员配置位于 `%ProgramData%\opencode`，应用在内联 JSON 之后。按上游顺序处理 `opencode.json` / `opencode.jsonc` 和继承覆盖，管理员配置不能保真或发生模型、账户冲突时拒绝。用授权账户验证 CLI 登录、失效、退出及切换，用私有回环模型验证 `session_model` 读回、跨租户和项目隔离、持久历史恢复及模型选择无静默回退。 [私有启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [OpenCode 驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/opencode.rs) · [上游目录](https://github.com/anomalyco/opencode/blob/v1.19.5/packages/core/src/global.ts) · [管理员配置](https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/config/managed.ts) · [加载顺序](https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/config/config.ts)
3. **受限模式、技能和工具。** Darwin v2 用受审扫描补丁追加私有技能根并保留同名原生技能优先，运行依赖 Seatbelt 和逐次审批 HTTP 中继。Windows 的 OpenCode 沙箱和共享请求门禁仍限定 Darwin arm64，通用技能门禁亦拒绝 Windows。现有 Windows Job Object 负责回收进程。需先验证 Windows 受控边界能够限制原生工具与 MCP 子进程，再在 Windows 双架构上核验专用扫描产物、受限桥接和审批撤回，之后才开放对应能力。当前原版 Windows 入口保留上游技能扫描，并显式拒绝宿主选中的技能视图。对照原版和受管版验证项目、私有及全局根的同名优先级，追加基线、挂载、撤除、拒绝和取消回合。挂载回合按原调用 ID 核对官方只读与 MCP 的真实结果，拒绝、撤除和取消不得有越权下游调用。恢复时更新选集，并记录原会话 ID、SSE 续传及进程回收。 [Darwin 共存基线](../skill-coexistence/opencode.md) · [宿主技能门禁](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [OpenCode 沙箱](../../../../crates/libs/acp-client/src/client/opencode_sandbox.rs)

### 共享入口复查

任务 53 的 `f1695da496` 已增加只读 stdio、HTTP 夹具及 Windows 共享技能预检查，启动层新增的权限门禁只覆盖 MiMo。当前已核验 Windows 启动分支仍直接带配置环境创建子进程，缺少 OpenCode 一次性认证注入，私有启动目录仍只接受 GLM。第 9 卡的原生隔离入口限制子进程及网络，OpenCode 的内部 HTTP 监听和原生子工具需要其他受审边界。`886ceb1f76` 的 OpenCode 扫描产物是 Linux ELF，`cdbd137ec0` 的单文件 PE 安装扩展无需替换现有官方 ZIP，也未提供受限启动或认证接线。两个模型来源继续关闭。 [共享打包回执](packaging.md) · [原生隔离回执](../mcp-acceptance/windows/native-isolation.md) · [Linux 回执](../mcp-acceptance/linux/opencode.md)

## 待统一执行

### 2026-12-03 快速实施续接

本轮修改限于 OpenCode 独占驱动及独立测试：Windows 接受且仅接受双架构安装合约的完整参数，拒绝裸 `acp`、外网监听、固定端口、mDNS 和重复参数；Unix 仍沿用裸 `acp`。私有状态目录改用现有 Windows 私有目录实现，已有不安全 DACL 或文件占位明确失败，不修改原权限或历史。新增 `opencode_windows_tests.rs` 的 5 个测试覆盖合约参数、防止监听覆盖、私有目录重用、不安全目录/文件拒绝和模型来源门禁。本轮仅编写，实际执行数为 0。

首个生产断点仍是共享 `process.rs::spawn_child_at` 缺少子进程最终环境认证注入。按公共文件归属，本卡不修改任务 53 冻结文件；认证必须在最终环境合并后生成并设置、清除大小写别名，避免配置或继承值替换。共享 `profile.rs` 的 OpenCode 私有启动目录放行也需与管理员策略和受限边界一起接入。驱动中的 Windows 管理员策略拒绝保留，避免仅根据可创建私有目录就错误开放模型能力。将新测试纳入任务 53 的 Windows 双架构统一回归；生产认证、管理员策略处理、专用扫描制品与受限执行仍属实现阻塞，编号卡继续保留 `已阻塞`。未运行 Cargo、单元测试、打包或实机验收。

从仓库根在 Windows 11 x64 和 ARM64 原生标准用户环境分别执行。探针从生产网关检查冷装、发现、幂等、篡改拒绝与恢复，确认原版版本和进程架构。随后从独立 Windows Job 内向原版发出 `initialize`，记录 ACP 版本、加载和恢复声明、HTTP/SSE 声明、认证方法数量、退出码和回收计数，并独立检查网关诊断。两个模型来源被拒绝后，探针预期以 `opencode_windows_authenticated_launch_unavailable` 报告生产会话断点。握手回执仅记录声明，实际 MCP 调用、会话恢复、无认证 HTTP 请求拒绝，以及安装取消与重试、网关重启后发现、MSI PATH 和签名信任链仍待取证。后续深度回归需按架构记录固定制品与网关身份、回环及真实服务用例数、流终态、退出码和 Job 回收。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_opencode_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test opencode_resolution windows_opencode_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_opencode_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib -- opencode
py -3 scripts/verify_acp_windows.py --agent opencode --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

本轮仅静态核对了制品与固定源码，完成安装合约、网关探针和单元测试编写。Cargo、单测、打包、Windows 实机均未运行。双架构原生回环与真实模型执行数均为 0，握手、终态及 Job 回收未观测。
