# OpenClaw 2026.10.10 Windows 回执

x64 和 ARM64 已固定供应商原包和主要原生依赖。生产安装首个断点是缺少受审的完整 Windows ZIP。两架构合约维持 `pending`，内置安装、发现及两种模型来源均保留现有门禁。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/openclaw.json)

## 制品与原版对照

| 架构 | 候选入口 | Node PE machine | 原生依赖 |
| --- | --- | --- | --- |
| x64 | `bin/node.exe node_modules/openclaw/openclaw.mjs acp` | `0x8664` | fs-safe、proc-safe、ConPTY、sqlite-vec |
| ARM64 | 同一相对入口 | `0xaa64` | fs-safe、proc-safe、ConPTY |

- 静态下载并核对 10 个 npm 归档的 registry SHA-512，记录归档大小、SHA-256 及关键成员摘要。OpenClaw 采用 MIT 许可，固定 GitHub 发布标签指向经签名的 `7dc3350`。npm 入口与 Darwin 合约的 SHA-256 一致。Node 24.22.3 满足该版本 OpenClaw 的 Node 约束。两架构的 Node、fs-safe、proc-safe 和 ConPTY 原生文件的 PE machine 分别与表中架构相符。Node 字节来自 npm 的 `node-win-*`，待与 nodejs.org 签名发行物比对。完整传递依赖、可选功能的依赖闭包及 Authenticode 信任链仍需审核。 [OpenClaw 发布](https://github.com/openclaw/openclaw/releases/tag/v2026.10.10) · [固定 npm 原包](https://registry.npmjs.org/openclaw/2026.10.10) · [Node x64](https://registry.npmjs.org/node-win-x64/24.22.3) · [Node ARM64](https://registry.npmjs.org/node-win-arm64/24.22.3)
- npm 原包附带的 `dist/windows-security-helper.exe` 是 x86 PE（`0x14c`）。当前版本的 `sqlite-vec` 可选依赖没有 Windows ARM64 原包。发布时验证 ACP/私有 Gateway 是否可省略此扩展或固定源码构建原生替代，并追踪安全辅助程序是否进入 ACP 路径。若该程序是必经入口，需受审原生替代和对应的权限行为对照。 [sqlite-vec 0.1.9](https://registry.npmjs.org/sqlite-vec/0.1.9)
- 固定 npm 原包中的 `dist/server-D2T0Amp5.mjs` 在会话设置的三个调用点用 `assertSupportedSessionSetup` 拒绝非空 `mcpServers`，包内 ACP 桥将 Gateway 的 `exec.approval.requested` 映射到命令审批。原版正反对照应对同一私有 Gateway 分别提交空列表和非空列表。Darwin 历史证据覆盖受管 stdio 路径及受限路径的逐次审批，两者均需在 Windows 重取证。 [Darwin MCP 回执](../mcp-acceptance/openclaw.md) · [Darwin 技能与受限回执](../skill-coexistence/openclaw.md)
- 受审补丁和启动器保持现状。`patch.json`、`coexistence-candidate.json` 和 `launcher.py` 的 SHA-256 依次为 `f007852b2a3ee8927896f44f20a3f680f39d7049212fffce1f399b2ade8a4676`、`14f2a9d9c4ef916db47468c8e6a317c0e1f8fd4ac5ca4e9385472412bd51e5c4`、`d2514eaa3a2fbf4b1acb18db9eea0a8ecb036b2d7492c4dbd4b836310b349dd8`。两个 JavaScript 补丁的原始或链式输入摘要与原包及 Darwin 固定合约一致，Windows 补丁施作与效果待验证。 [受审补丁目录](../../../../patches/acp-model-source/openclaw)

## 任务 53 共享接线

1. `managed_runtime/windows.rs` 的生产路径按架构接收完整 ZIP，并验证原生 PE、目录树及精确参数。使用固定依赖和隔离入口准备两套完整的可审 ZIP，按共享安装路径声明全部文件摘要。若入口使用 `node.exe`，注册层需验证其绝对路径和脚本绝对路径，且私有 Gateway 使用同一已验证的 Node 和脚本；另一可行入口是归档中能固定转发参数的首方原生启动器。OpenClaw 驱动当前要求命令文件名为 `openclaw`、基础参数严格为 `acp`，`verify_openclaw_mcp_executable` 从命令父目录找传输文件。对齐已审入口与真正包根，保留原版参数和受管参数的边界，禁止 PATH、环境变量和用户 npm 缓存替换入口。核对冷装、重试、升级、重启、篡改和错误架构，覆盖 MSI 启动的标准用户网关。 [Windows 注册与安装](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [OpenClaw 驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw.rs)
2. `AcpLaunchProfile::new_for_agent` 的 Windows 私有目录只接入 GLM，`openclaw::state_directory` 的非 Unix 分支拒绝状态目录，`OwnedGateway::start` 在非 Unix 明确拒绝进程隔离。为此 key 接入同一套 Windows 私有目录与凭证文件检查，按租户、项目和会话校验持久状态根及子目录的所有者、DACL 与重解析点。使用既有 Job Object 宿主覆盖专属前台 Gateway、ACP 桥和 stdio 孙进程，验证启动争用、回环身份、终止、超时、崩溃和父进程退出后的端口、进程与目录。将 Gateway token、relay token 和启动引用限制在需要的进程内，防止环境和配置泄露至 MCP 或终端。核对重启后原会话 ID、当前模型中继和清除生命周期。 [启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [独占 Gateway](../../../../crates/libs/llm-runtime/src/acp/model_source/gateway.rs)
3. `skill_mounts/openclaw.rs` 的受限分支和 `OpenClawSandbox::command` 只支持 Darwin arm64；固定 Python 启动器依赖 Darwin 沙箱。复用任务 9 的受控宿主，先证实其约束能覆盖 OpenClaw 独占 Gateway 的工作区写入、网络、终端和子进程，随后才接入可审批的会话 MCP 中继。保留要求完全访问的现有启动门禁。Windows 原生投影须拒绝无法兑现的会话工具名单，包含空名单。独立 Windows 测试文件已入库。驱动门禁及测试模块声明曾进入 `8d25d25f16`，后由 `8c3564b6c2` 移出 Linux 提交。复查时该差异已由共享工作区暂存，本轮保留现有索引，门禁与测试注册仍待归入 Windows 提交。实际可执行的名单仍需通过经审中继或经过验证的供应商策略落实。注册层应按已验证的 Windows 制品能力发布，区分独占受管 Gateway 和使用已有供应商状态的 `cli_local`。 [技能接线](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/openclaw.rs) · [受限进程](../../../../crates/libs/acp-client/src/client/openclaw_sandbox.rs)
4. 公共 `Context.coexistence` 固定使用 SSE 夹具，OpenClaw 完全访问的原生投影仅接受 stdio。给公共探针加明确传输选择，验证无挂载、挂载、撤除及拒绝，检查官方读取和 MCP 在相同模型会话内以原调用 ID 返回不同结果，拒绝和撤权下游调用数为零。受限中继、技能优先级、已绑定会话更换选集和启动身份待独立复验。 [公共探针](../../../../scripts/verify_acp_windows.py)

## 共享接线复查

- Windows 注册层已有固定 ZIP 的生产入口，OpenClaw 的 `openclaw.patch` 为空，两个目标仍为 `pending`。候选 npm 归档缺少完整、逐文件固定的发布树和可供网关安装的 ZIP URL 与摘要，因此安装仍止于制品门禁。
- 已有 `windows_private_dir::create_or_verify` 和 `WindowsJob::spawn`、`shutdown`。`AcpLaunchProfile` 在 Windows 仍仅接通 GLM，`OwnedGateway::start` 仍在非 Unix 提前拒绝。共享接线可用私有目录 API 校验 OpenClaw 状态树，并由独占 Gateway 持有 Job，通过现有挂起启动入口启动子进程。将 Job 的清空观测纳入回收，连同两个原生架构的回环隔离单独验证。 [私有目录](../../../../crates/libs/llm-runtime/src/acp/model_source/windows_private_dir.rs) · [进程树宿主](../../../../crates/libs/acp-host-io/src/windows_job.rs)
- 生产安装诊断已提供菜单拒绝原因、带安装 ID 的报告、进度及取消入口。探针新增同一安装 ID 的负向对照，要求报告请求在创建安装任务前返回 HTTP 400 和制品原因，随后进度为 `null`、取消为 `false`。这组断言可复验生产拒绝的终态。 [安装诊断](../../../../crates/libs/gateway-desktop/src/desktop_acp_install.rs)

## 待统一执行

### 2026-12-03 快速接续

- OpenClaw 驱动已为 Windows 状态树接入现有 `DirectoryGuard::open_private`：先验证现有状态根的当前用户所有权、受保护 DACL 和非重解析点路径，再创建或验证命名空间及会话目录。创建期间持有根和已验证子目录的句柄，拒绝不安全的既有目录，不修复用户权限。状态身份沿用租户、项目和会话摘要，切换模型、供应商或连接代次继续复用原历史。
- 新增四个 `windows_openclaw_state_` 单元用例，覆盖历史复用及租户/项目/会话隔离、继承 ACL 拒绝、非私有根及文件叶节点拒绝、junction 拒绝且目标不被写入。测试已编写，尚未执行。
- 当前主线已含 Windows MCP 工具名单门禁及 `openclaw_windows_tests.rs` 模块注册，前述“待归入 Windows 提交”不再是当前断点。
- 仍未开放安装或模型来源：双架构完整受审 ZIP 缺失；`AcpLaunchProfile::new_for_agent` 仍只允许 GLM 的 Windows 私有启动目录，`OwnedGateway::start` 仍拒绝非 Unix。驱动仍要求 `openclaw` 原生入口及 `["acp"]`，与候选 Node/脚本入口不同。这些共享入口修改按任务 53 归属记录，不能仅因状态目录已支持 Windows 就升档能力。
- 已评估替代路径：直接使用候选 npm 包仍缺传递依赖闭包和逐文件固定的完整 ZIP；采用已安装 `npx`、共享供应商 Gateway 或放开完整访问门禁均不能满足固定身份和独占进程树要求。本卡保留 `已阻塞`。所需输入为可审核的双架构完整 ZIP、对应 URL/摘要/文件清单，以及任务 53 的固定入口、私有启动目录与 Job Object 专属 Gateway 接线。
- 本轮仅实施和静态差异审阅；未运行 Cargo、单元测试、打包或实机验收。统一回归沿用下方命令，新增四例包含在 `windows_openclaw_` 过滤内；原生有效用例仍为 0。

探针按架构读取固定候选合约并检查安装、发现和模型来源门禁。可选环境变量 `SHIJU_ACP_WINDOWS_OPENCLAW_INPUTS` 指向包含该架构 npm 归档的绝对目录。探针核对归档大小和 SHA-256。当前门禁符合预期时，深度探针的首个失败为 `openclaw_reviewed_windows_runtime_unavailable`。

```powershell
py -3 scripts/verify_acp_windows.py --agent openclaw --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_openclaw_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_openclaw_
```

本轮执行了静态归档与源码核对。Cargo、单元测试、打包及实机探针均未运行。x64 和 ARM64 的原生有效用例、模型回环、真实模型用例均为 0。当前 Windows 的会话终态、权限和服务鉴权结果、取消及清理退出码均待补录。
