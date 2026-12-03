# Cursor Windows 回执

固定版 `2026.11.11-b912975`。双架构原版来自 Cursor 下载站。ACP 注册表记录的 Windows 入口是 `dist-package/cursor-agent.cmd acp`，归档内的启动脚本最终执行随包 `node.exe`、同目录 `index.js` 和 `acp` 参数。Cursor 在注册表中标为专有软件，制品由网关直接取供应商来源。 [ACP 注册表](https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json) · [Cursor 安装文档](https://prod.cursor.com/docs/cli/installation) · [Cursor 服务条款](https://cursor.com/terms-of-service)

| 架构 | 官方归档字节数 | 官方归档 SHA-256 | 静态 PE Machine |
| --- | ---: | --- | --- |
| [x64](https://downloads.cursor.com/lab/2026.11.11-b912975/windows/x64/agent-cli-package.zip) | 80000441 | `0ea5e57da6af09f4717397c22d1c31c3bc18e40a1453b89f643069b86d28ba59` | `0x8664` |
| [ARM64](https://downloads.cursor.com/lab/2026.11.11-b912975/windows/arm64/agent-cli-package.zip) | 77236274 | `387d718a3a732a89251b2b1e07443e06834499620dd95c7ad0901be74fb8c147` | `0xaa64` |

[独占合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/cursor.json) 记录完整归档和全部文件摘要，x64 共 352 项，ARM64 共 380 项。候选清单单列预期与目标同架构的 Node、原生扩展及辅助程序。两个引擎的 PE 均含证书表，Authenticode 签名链、签名时间和 Windows 信任结果待验证。辅助程序 `crepectl.exe`、`cursorsandbox.exe` 和 `rg.exe` 的 PE 证书表为空。两包内另有非当前架构的 tree-sitter 预构建扩展，实际选中的扩展须在两个原生进程中观察。

## 任务 53 接线

1. **首个实施断点在网关注册层。** `managed_runtime/windows.rs` 中 `NativeArtifact::validate` 只接收 `.exe`，`verify_native` 直接返回固定参数，无法将 `index.js` 绑定到已验证的安装目录。相对脚本参数随 ACP 项目目录解析。供应商 `.cmd` 也会调用 PowerShell 并请求 `ExecutionPolicy Bypass`。最小共享修复是在 Windows 合约增加可选的受审脚本路径。将脚本和同架构 Node 纳入安装树校验，在发现和身份核对阶段生成并比对 [绝对脚本路径, `acp`]，保持项目为子进程工作目录。禁止 Node 注入及用户替换脚本参数，验证路径带空格、非 ASCII 和篡改脚本的情况。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)
2. **原版包清单还有路径缺口。** 两包均含 `dist-package/node_modules/@jsquash/webp`，当前 `relative_file` 拒绝 `@`。若保留原版依赖树，只扩展对合法 npm scope 组件的识别，维持保留设备名、尾随点、大小写别名、路径重定向和普通文件校验。双架构候选清单可供该接线使用。先取证 `cli_local` 启动及登录，按实际能力开放。 [Windows 安装器](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)
3. **受管会话需要单独审计。** Windows 两个 `index.js` 的 SHA-256 各异，现行 `apply.py` 的首个 `AgentClient.run` 替换锚点在两包中均无匹配。需重新定位对应入口与构建产物，固定每个 Windows 目标的原始与产出摘要。Rust Cursor 驱动在非 Unix 拒绝私有历史，现行模型桥使用 Unix mode、UID 和 `process.getuid()` 校验绑定文件。复用受管会话 DACL、所有者及重解析点校验，为配置和持久历史实现 Windows 同等约束。待原生工具审批、取消和历史复验后，再按实测能力调整共享技能门控。 [模型驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/cursor.rs) · [模型桥与补丁](../../../../patches/acp-model-source/cursor/) · [共享技能门控](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs)

复核了共享提交 `f1695da496` 和 `cdbd137ec0`。现有单文件 PE 合约只接受根目录内一个 EXE，Cursor 依赖随包脚本和模块树，生产安装仍待前述脚本绑定与 npm 路径接线。共享技能门控也继续拒绝 Windows 供应商选集。现有桌面命令诊断可带绝对脚本参数完成独立握手对照。 [共享打包回执](packaging.md) · [诊断入口](../../../../crates/libs/gateway-desktop/src/desktop.rs)

## 统一回归

在原生 Windows 11 x64、ARM64 标准用户的私有工作区各跑一次。将 `SHIJU_ACP_WINDOWS_CURSOR_ARCHIVE` 指向对应架构原版 ZIP 的绝对路径可核对完整文件集。再设置 `SHIJU_ACP_WINDOWS_CURSOR_STOCK=1`，探针会在私有目录解包，从独立工作区启动固定 Node 和绝对脚本路径，记录版本进程架构、退出码与回收，再经桌面诊断验证 ACP 握手。两种模式均核对生产安装、发现、身份发布和模型来源拒绝，预期以 `cursor_windows_script_entry_not_bound` 停止。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_cursor_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent cursor --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

原版握手后仍需按协商结果测试供应商登录、会话创建、取消后续轮、恢复及同会话 ID。共享接线完成后比对冷装、重复安装、取消、篡改拒绝和 MSI 启动时的真实路径。受管模式另测项目与全局技能优先级、同名冲突、stdio/HTTP/SSE MCP 与原生工具共存、调用 ID 和结果续传、许可拒绝、撤权、有界续轮以及无管理员权限运行。回环与真实模型各自记录有效用例、终态和子进程回收。

本轮复用原版 ZIP 生成完整摘要，核对了最新共享实现并编写原版对照及单元测试。原生用例执行数为 0，Cargo、单元测试、打包及 Windows 实机验收均未运行。

## 2026-12-03 接续实施

静态复查当前共享工作区：`NativeArtifact` 仍只有固定 `args`，`relative_file` 仍不接受 npm scope 的 `@`。因此首个生产断点仍是 `cursor_windows_script_entry_not_bound`，不能把候选合约改为 reviewed，也不能用绝对路径诊断代替生产发现与身份核对。固定参数放相对 `index.js` 会随项目工作目录解析；供应商 `.cmd` 包含执行策略绕过，单文件 PE 又不包含模块树，这三条替代路径均不能满足现有门禁。需任务 53 按上文提供受审脚本绝对路径绑定和合法 npm scope 路径支持；受管补丁的 Windows 锚点、私有状态与技能门控仍是后续实施项。

本卡独占探针已加固解包：完整路径、成员类型、PE 架构与所有摘要先校验，再向空的绝对目标目录写文件；拒绝非空目标、链接或重解析目标及路径重定向，并复核写入内容摘要。目录条目也执行路径与类型校验，保留正常 `dist-package/` 根目录。新增四个单元测试方法，覆盖后置成员摘要错误时无落盘、正常根目录、非空/相对/重解析目标拒绝，以及恶意目录条目。探针只在已授权的私有根目录下使用，不提供通用并发安全安装器保证。

按快速执行约定，仅编写实现与测试，未运行 Cargo、单元测试、打包或实机验收；新增测试有效执行数为 0。生产脚本入口与受管模式尚未实施齐备，编号卡保留 `已阻塞`，统一回归命令沿用上文。
