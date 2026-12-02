# Corust Agent 0.6.0 Windows 回执

| 架构 | 网关受管安装 | 启动与模型来源 | 本轮原生执行 |
| --- | --- | --- | --- |
| x64 | 固定 ZIP，入口 `corust-agent-acp.exe`，无参数 | `cli_local` 和 `session_model` 均关闭，待接通受审启动 | 0 项 |
| ARM64 | 固定发行缺少原生制品，合约保留 `pending` | 两种来源均关闭 | 0 项 |

## 固定制品

- v0.6.0 标签解析到 `6222c2a600964cd32a530498ed79f5e851291451`。发行仓库声明 GPL-3.0-or-later。标签树含发布工作流、许可证、扩展清单和图标，未找到构建 Corust 原生程序所需的源码。固定发行仅提供 Windows x64、Linux x64 与 Darwin 双架构资产。 [发行资产](https://github.com/rustingai/corust-agent-release/releases/expanded_assets/v0.6.0) · [固定标签树](https://github.com/rustingai/corust-agent-release/tree/v0.6.0) · [许可证](https://github.com/rustingai/corust-agent-release/blob/v0.6.0/LICENSE)
- 下载官方 Windows 资产 `419147801` 并静态检查。ZIP SHA-256 为 `79d28ce683cb5c7d436a1c9abb759425314a57ec6aa4d02b5fcfb0c84ca124a2`，与发行摘要一致。ZIP 只含一个 PE32+ 控制台程序，机器类型为 `0x8664`。入口 SHA-256 为 `64888116d03e68a695726cff675facf47e26f9f4c6b94de7e3ef71f6a8524681`。PE 证书目录为空，导入表包含 `VCRUNTIME140.dll` 与 UCRT。运行库可用性和企业签名策略待原生验证。现有网关安装器需要 PATH 上的 `python.exe`，验证 HTTPS、归档及入口摘要和 PE 架构，无补丁应用。 [官方 ZIP](https://github.com/rustingai/corust-agent-release/releases/download/v0.6.0/agent-windows-x64.zip) · [内置合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/corust-agent.json)
- Darwin arm64 参考资产 `419147804` 的官方归档摘要为 `6a74d46f645774f0a7e2a95371bad39d63927e231a34d52d2800c79f508f025f`。仓库 v4 受管合约的原生入口摘要为 `a2a644a851ee03c583ed9f113cc3acbf54d99ff9f8aaaa782535dbd576d97a2e`。受审启动器经 Seatbelt 启动原生程序，私有配置绑定 `workspace_models` 和 OneRouter 回环，桥只代理受审的三个图谱工具。现有 Darwin 原版诊断中 `loadSession=false`，会话 MCP 没有出现在模型工具目录。Windows 原版协议行为待复验。 [Darwin 原版及受管诊断](../mcp-acceptance/corust-agent.md) · [共存回执](../skill-coexistence/corust-agent.md)

## 任务 53 接手的共享断点

1. 安装接线和模型来源门禁目前都由 per-key Windows 合约驱动。x64 首个生产启动断点是注册层拒绝两种来源。若只开启合约能力，`model_source/profile.rs::new_for_agent` 仍只为 GLM 创建 Windows 私有 DACL 配置目录，而 `acp-client/src/client/process.rs` 的已核验 Windows 入口仍走通用 Job 启动。Corust 的 `launcher.py` 依赖 `sandbox-exec`、Unix UID 和权限位。本轮在 Corust 驱动写私有配置前明确拒绝 Windows。最小后续接线是让具备受审启动契约的 Corust 使用现有 DACL 分配器及 Windows 受控进程和私有 IPC，把模型和 MCP 转发留在宿主，按实际能力核对工作区、出站、子进程和清理。先通过原版私有回环核对 `CORUST_HOME`、`workspace_models` 的 Windows 路径和布置、确切模型 ID 与同会话续轮，再核对各模式的启动身份。
2. `skill_mounts/mod.rs` 和 Corust 的技能发布代码仍拒绝 Windows 扫描器注入。现有桥的只读图谱快照依赖 symlink，不能把 Darwin 快照和沙箱当作 Windows 安全边界。最小改法是给 Corust 接入宿主授权的只读技能视图与图谱快照，并使用现有审批策略和受控 IPC。测试用 MCP 夹具提供与原生工具相同的尾名，确认冲突项不能覆盖原生 `read_file`，在允许的图谱调用与原生读交错时，两个执行方的独立标记和原模型调用 ID 均进入续轮。撤除、拒绝、取消和失效选集应无下游执行。检查源码前后摘要与回收，复验挂载后的受管会话和原版对照。
3. `controls.rs::annotate_model_source` 目前从历史 release 填充 `verified_cli_release` 与 `Darwin arm64`。共享修复应在 Windows 仅按实际已核验入口与启用的来源生成这些字段，缺少依据时省略。分别用两个架构的网关回读确认。ARM64 需要先取得固定版本的原生 PE ZIP 与归档、入口摘要。
4. Corust 探针的安装 POST 复用共享回环 HTTP 调用并设 310 秒超时。其他请求继续使用现有默认超时。若实际冷装仍超时，复用安装 ID 轮询观测、取消和重试，保留具体失败及回收证据。原生回归另查重启发现、MSI 网关 PATH 与终端 PATH 的差异。

## 后续静态复核

- 任务 9 已提供 `acp_host_io::isolated_stdio::spawn_isolated_stdio`。Windows 后端创建无网络能力的 LPAC，限制子进程，仅通过私有标准流与宿主交互。原版 x64 安装件可用该入口单独诊断 `initialize`。已编写显式启用的原生用例，先校验受管安装身份，等待有界 ACP 响应并回收 Job 和容器。用例没有运行，PE 加载和握手结果待回归。
- 当前 LPAC 用系统目录作为进程 cwd，提供固定环境和私有标准流，未提供供 Corust OneRouter 使用的 HTTP 中继或工作区、配置投影。生产 ACP 客户端仍走通用 Job，私有配置分配器仍只允许 GLM。待任务 53 接入经授权的工作区和配置视图，并为固定 Corust 二进制提供受审的模型转发能力及隔离测试。缺少输入时，继续只发布 x64 安装能力。ARM64 延用上面的固定发行证据。
- 安装探针在文件篡改时同时验证安装状态和默认 ACP 命令消失。恢复原摘要及两个发现结果后才记录脱敏安装身份。安装回执与原生进程握手分开记录。测试覆盖发现接口错误暴露入口及正常恢复两个对照。

## 待统一回归

### 2026-12-03 续做：原版握手诊断

- 静态复查当前共享实现：`process-sandbox/src/windows.rs::spawn` 仍固定系统 cwd 和系统环境；`isolated_stdio/windows.rs::spawn_isolated_stdio` 只接受入口与参数，没有工作区、私有配置或模型转发参数；`model_source/profile.rs::new_for_agent` 的 Windows 私有目录仍只允许 GLM。上述生产接线属于任务 53，不能仅通过本 key 的合约或驱动放开能力。
- 修复原版 LPAC 诊断把首行当作初始化响应的问题：允许响应前的合法通知，整个握手限 64 KiB 和 64 帧，保留 15 秒期限。错误 ID、错误协议、服务端错误、初始化前回调、畸形/截断帧都明确失败。原生 stderr 持续排空到丢弃流，不保存敏感内容，避免管道背压造成伪超时；成功或失败都先回收 LPAC，再报告握手结果。
- 新增独立协议读取辅助文件和 4 个定向单元测试，覆盖通知先行、响应匹配与拒绝、EOF/截断、累计字节及通知数边界。仅编写并静态审阅，实际运行数为 0；原版握手仍不构成模型、工具或技能通过。
- 已尝试的替代路径：直接采用现有 LPAC 只能推进离线握手；直接运行 Darwin 启动器依赖 Seatbelt、Unix 所有权及符号链接；仅启用来源会先遇到私有目录拒绝，即使绕过该拒绝也没有配置及 OneRouter 通道。因此继续关闭两种来源，不改生产安全门禁。
- 所需后续输入：任务 53 的受审 Windows 工作区/配置投影及 OneRouter 转发契约；ARM64 的固定原生 PE 制品及摘要。原生验证另需获授权的 x64/ARM64 标准用户环境与对应网关产物。任务 19 保持 `已阻塞`。

已编写 Python 探针和单元测试，以及 Rust 安装门禁和私有配置拒绝用例。探针在 x64 检查冷装、入口架构/摘要、发现、重复安装、篡改拒绝及恢复后重新发现。在 ARM64 检查明确的安装拒绝。两架构检查能力广告与来源选择的明确拒绝。预期门禁成立时，深度探针仍退出 1，分别报告 `corust_reviewed_windows_launch_missing` 和 `corust_arm64_native_artifact_missing`。

本轮未运行 Cargo、单元测试、打包或 Windows 实机验收。原生通过数、回环轮次、真实模型轮次均为 0。网关制品身份、实际安装、登录、协议终态、恢复、同名及交错工具、技能挂载和进程回收均待验证。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_corust_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_corust_agent_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_corust_agent windows_corust_agent_
py -3 scripts/verify_acp_windows.py --agent corust-agent --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

在私有 x64 网关工作目录安装固定制品后，用相同的运行目录环境执行独立的离线握手用例。该用例只验证 ACP `initialize` 和清理。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_corust_agent windows_corust_agent_stock_lpac_initialize -- --ignored
```
