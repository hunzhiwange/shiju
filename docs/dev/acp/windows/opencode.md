# OpenCode Windows 回执

任务 46 接入 OpenCode 1.19.5 的双架构生产网关安装与发现。两份合约固定原版 `opencode.exe`，通过现有内置 ZIP 安装器核验并发布。已实现 Windows 私有模型 profile，并提供内部 HTTP 服务的固定源码鉴权补丁；补丁尚未构建为受审 PE，受限执行也尚待任务 53 接通。两个模型来源保持关闭。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/opencode.json)

## 制品静态核对

| 原生目标 | 官方 ZIP SHA-256 | `opencode.exe` SHA-256 |
| --- | --- | --- |
| x64 baseline · PE `0x8664` | `e4dac5cd38a182a24e7b3e18853f01d08cdb137e50b3bd1397c1a89e54d28c63` | `6f15c8f241f3df22375f174753193a71c488f6c0a6bbbae3f9fa34d112673b7b` |
| ARM64 · PE `0xaa64` | `5d49139bd917511ff35a3c06065c9f47918346668f05ea020e778286f302fbb7` | `83ced6c9fe84f287768a04bf0abc522489373ebc2f0bfb1de48bb692fb5833ea` |

两份 ZIP 下载后与 GitHub 发行资产摘要一致，均只包含一项 PE32+ 可执行文件。x64 固定官方 baseline 以覆盖缺少 AVX2 的 x64 主机。两份 PE 头均带证书表，Authenticode 签名与信任链留待原生校验。项目及 npm wrapper 使用 MIT 许可。 [固定发行](https://github.com/anomalyco/opencode/releases/tag/v1.19.5) · [资产摘要](https://api.github.com/repos/anomalyco/opencode/releases/tags/v1.19.5) · [上游许可](https://github.com/anomalyco/opencode/blob/v1.19.5/LICENSE)

固定 npm 包 `opencode-ai@1.19.5` 随包的同名 `bin/opencode.exe` SHA-256 为 `21c366f53283d5b5e1cdbbec2aafc98286b4c1075a4c3d5afd5ce1f5c9bf46dd`。其 `postinstall.mjs` 选择并复制或硬链接对应架构的真正二进制。已按 npm 发布的 SHA-512 完整性核对 wrapper 和两个目标 npm 归档，对应架构包内的 PE 与表中 ZIP 入口逐字节同摘要。生产入口通过网关获取固定 ZIP，安装先决条件沿用 Windows 安装器的 `python.exe`，无需 npm 生命周期、Node 或 `npx`。Git、文件搜索等原生工具的实际运行依赖待复验。 [npm wrapper](https://registry.npmjs.org/opencode-ai/1.19.5) · [x64 baseline 包](https://registry.npmjs.org/opencode-windows-x64-baseline/1.19.5) · [ARM64 包](https://registry.npmjs.org/opencode-windows-arm64/1.19.5)

## 2026-12-03 生产鉴权与私有模型实施

本轮接通共享 `AcpLaunchProfile::new_for_agent("opencode", ...)` 的 Windows 私有目录，并在绑定历史状态时持有目录祖先句柄。OpenCode 驱动生成私有 XDG 配置、缓存、数据、状态和扫描 home；请求目录内的 `opencode.json` 只含中继令牌环境引用，内联配置与文件保持一致，所有辅助 agent 使用选中的模型。销毁 profile 时先撤销中继绑定再清理请求文件；历史按租户、项目、会话划分。路径无法准确表示为 Unicode 时拒绝，不使用有损转换。

管理员策略改为按固定源码的 `ProgramData` 路径与空值回退检查，禁止 agent 环境重定向该路径或配置、加载器。已存在的 `opencode.json` / `opencode.jsonc`、名称占位对象、重解析路径或检查错误都明确拒绝；不覆盖、删除或绕过机器策略。生产能力仍经过既有受审制品校验和权限门禁，创建私有 profile 不代表已获得运行授权。 [驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/opencode.rs) · [profile 接线](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [固定管理员路径](https://github.com/anomalyco/opencode/blob/810c0eba1a7348036f8bdf61e6632d0c36c6876c/packages/opencode/src/config/managed.ts)

### 真实源码补丁与制备入口

固定提交 `810c0eba1a7348036f8bdf61e6632d0c36c6876c`，Bun `1.4.4`。补丁让 Windows `acp` 进程在模块初始化时生成 256 位随机密码，通过原有 Effect `ServerAuth.Config` 与 SDK `ServerAuth.headers()` 使用同一凭据。密码不写环境、argv、宿主配置、文件、回执或日志，原生工具及 MCP 子进程无法继承该密码；继承的账号或密码不能覆盖它。非 ACP 命令保持原行为。ACP 监听以 `Effect.acquireUseRelease` 关闭，覆盖 EOF、初始化失败和中断；崩溃与子工具仍由宿主 Job 负责。该接线避免在 handler 内晚改环境后，SDK 已捕获的 Flag 与服务端配置不同步。 [上游认证](https://github.com/anomalyco/opencode/blob/810c0eba1a7348036f8bdf61e6632d0c36c6876c/packages/opencode/src/server/auth.ts) · [Flag 捕获](https://github.com/anomalyco/opencode/blob/810c0eba1a7348036f8bdf61e6632d0c36c6876c/packages/core/src/flag/flag.ts)

已编写实际 TypeScript 差异、固定源码/补丁/测试模板哈希合约、源码导出脚本、原生 Windows 构建入口和供应商单元测试。源码导出不改上游工作区，忽略未提交内容；构建入口固定版本，关闭发布、禁止仿真，检查 PE 架构，产物回执仅标记 `built_not_reviewed`。本轮均未执行制备、依赖安装、构建或测试。 [补丁与完整制备说明](../../../../patches/acp-model-source/opencode/WINDOWS.md) · [源码合约](../../../../patches/acp-model-source/opencode/windows-source.json)

### 与任务 53 的边界及剩余断点

无需争写共享 `process.rs` 或把 OpenCode HTTP 密码交给 LPAC 环境：候选产物在供应商进程内部完成鉴权。已核验的生产 ZIP 仍为原版，不包含本补丁，不能据此打开两个模型来源。下一个制品断点是按固定入口构建并核验 x64 baseline、ARM64 两份候选 PE，再将真实哈希接入现有安装合约；当前实现阶段禁止构建，未伪造二进制摘要或评审状态。

任务 53 仍需提供与内部回环监听、必要原生工具相容的受审 Windows LPAC/IPC 边界。原有全访问授权、工具审批和拒绝门禁保留；Windows 专用技能扫描产物、受限 MCP 桥接、撤权及恢复仍未齐备，当前不发布这些能力。原版探针继续验证安装身份与两个模型来源拒绝，不能用候选源码替代真实启动证据。原生登录、同名技能优先级、挂载/撤除与恢复均留待后续受审产物和运行边界就绪后验证。

## 待统一执行

本轮 Rust 独立测试由 5 项增至 8 项，新增机器策略保留、环境重定向拒绝，以及真正走 `new_for_agent -> bind_state_root -> configure -> drop` 的私有模型文件、同会话历史保留、不同会话隔离、令牌撤销与请求目录清理。新增 Python 源码制备测试 6 项，覆盖固定提交导出、不带入本地修改、摘要篡改拒绝、失败清理和不覆盖原目录；供应商测试 2 项覆盖同进程 SDK/Effect 凭据一致性、错误凭据拒绝、继承值不能覆盖、跨进程随机性和非 ACP 基线。实际执行数均为 0。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_opencode_windows_source.py
py -3 -m unittest discover -s scripts/tests -p test_opencode_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test opencode_resolution windows_opencode_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_opencode_
py -3 scripts/verify_acp_windows.py --agent opencode --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

当前探针仍针对原版 ZIP，预计在安装身份与独立 ACP 协商后以 `opencode_windows_authenticated_launch_unavailable` 报告生产能力关闭。候选产物的原生无认证/错误认证 HTTP 请求、真实 ACP/MCP/工具三轮共存、模型实际路由、会话恢复和 Job 回收都尚未观测。双架构原生回环与真实模型执行数为 0。本轮仅源码实施和静态差异检查，未运行 Cargo、单测、打包或实机验收。编号卡保留 `已阻塞`，不升级支持矩阵。
