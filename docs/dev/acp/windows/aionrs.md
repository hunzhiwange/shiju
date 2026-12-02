# AionRS Windows 回执

任务 11 已阻塞。Windows x64 和 ARM64 的内置合约均保留 `pending`。固定版本 0.2.11 的发行 API 返回空二进制制品列表，发行页的两个下载项均为源码。固定源码采用 Apache-2.0，提交为 `8e61a90329fa9f67c4fdf7e97fe02c24dba33f75`。首次实施时已下载该提交的 tar.gz 并核对 SHA-256 为 `102f0682858a4f02b505b0413578a0de508a1837cd7b93e5626643d63dd06688`。两种 Windows 架构均缺可审计的桥接及引擎 PE 制品、摘要、签名或等效完整性证据。 [官方发行](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.11) · [发行 API](https://api.github.com/repos/iOfficeAI/aionrs/releases/tags/v0.2.11) · [固定源码清单](https://github.com/iOfficeAI/aionrs/blob/8e61a90329fa9f67c4fdf7e97fe02c24dba33f75/Cargo.toml)

| 验收轴 | x64 | ARM64 |
| --- | --- | --- |
| 生产安装、发现、架构、版本与摘要 | 合约待制品，拒绝断言待跑 | 合约待制品，拒绝断言待跑 |
| `cli_local`、`session_model`、选模、供应商登录 | 网关门控待验，缺受审入口 | 网关门控待验，缺受审入口 |
| 原生 Read、技能、MCP、审批及原调用 ID 续轮 | 缺等效隔离与通信，待验 | 缺等效隔离与通信，待验 |
| 原会话恢复、网关回放、取消、崩溃、重连与回收 | 待验 | 待验 |

原版 CLI 提供 JSON Stream。ShiJu 的 `aionrs-acp` 负责 ACP，`--version` 报告 ShiJu 包版本。真实引擎版本需通过 `ready.version` 核对。桥声明 `session/load` 不可用，网关回放与活动连接复用需各自取证。macOS 使用 `read-only-skills.patch`，SHA-256 为 `4c56c494fdddbb82eebe47481c79048b5abafa7135db388532bd117af150a0f1`。Linux 的 `linux-mcp-call-id.patch` 提供原调用 ID 绑定的移植依据，SHA-256 为 `d4a571d9455ec21c61bf35359d5ab56aa43740ad78ae1a2295c7309aab22f6a1`。这两个摘要对应补丁源码。 [macOS 基线](../mcp-acceptance/aionrs.md) · [Linux 依据](../mcp-acceptance/linux/aionrs.md)

## 任务 53 共享接线与验证缺口

- 首个生产断点位于 `managed_runtime/windows/aionrs.json` 的双架构待定合约。生产安装需要按架构固定的 HTTPS ZIP 和文件摘要。构建并审计配套的 `aionrs-acp.exe` 与 `aionrs.exe`，将两者固定在同一个运行目录中。Windows 受管桥需从自身受审路径选择带 `.exe` 的引擎并核对 JSON Stream 握手，生产入口需覆盖冷装、已装、错架构、缺文件和篡改。工作流已有 Darwin ARM64 桥打包与 Linux 包入口，仍缺 Windows 配套桥和引擎的安装与发放位置。
- 当前下一个断点位于 `acp-server/src/aionrs/process.rs` 和 `mcp.rs`。受管进程调用 `sandbox-exec`，需要直接读取工作区与技能、写私有状态以及连接回环模型端口。第 9 卡的 AppContainer 入口限制这些访问，并提供私有 stdio。最小兼容方向是让受审引擎经该通道请求宿主执行模型转发和已审批的文件操作，宿主保留工作区和私有状态的授权边界。MCP 服务也需有单独的受控启动和访问边界。需证实未授权路径、进程创建和网络均被拒绝，取消及异常退出后 Job 成员回收。
- `model-relay-http/src/aionrs_mcp.rs` 的非 Unix `exchange` 返回 404，Windows 运行时也在 `skill_mounts/mod.rs` 拒绝适配器挂载。要启用 Windows 受管模型和挂载，应在共享中继和桥两端接同一受控 IPC，保留消息长度、超时、挂载索引及会话绑定，按会话凭据、工具、参数和原调用 ID 消费一次性批准。技能从网关的已验证选集提供给只读扫描器，恢复时重新验证当前选集。双架构分别补 Read 和 MCP 的原 ID 续轮、跨会话拒绝、重连、撤除、拒绝零调用、真实服务及回收观测。证据齐全后再更新合约能力。
- 公共验证器从 CLI 启动时在 `__main__` 定义 `Failure`。探针若重新导入 `verify_acp_windows`，异常类型不同，`record_failure` 会丢失具体类别。当前探针从创建 `Context` 的模块取 `check`。共享入口可由 `Context` 暴露同一个失败辅助方法，并补 CLI 子进程调用的回归用例。

## 快速实施与待回归

复查到共享提交 `9dc492249c` 为安装查询新增了 `unavailable_reason`。受管合约、私有 IPC、技能挂载和桥的打包入口仍存在上述断点，跟踪文件及本地构建输出也未发现可用的双架构制品入口。复查沿用首次取得的固定发行与源码证据。

网关探针通过生产路由检查安装查询的不可用原因是否与 HTTP 400 一致，并核对默认命令为空、安装发现为否及两个模型来源的拒绝状态。符合预期的负向基线以 `aionrs_reviewed_windows_artifacts_missing` 结束，深度验收退出码预期为 1。受管驱动在生成私有配置之前拒绝 Windows，桥在收到 Darwin 沙箱变量时在启动 ACP 之前返回错误。

已编写两个 Windows Rust 用例和七个 Python 用例，Windows 默认规格断言已按待定合约修正。本轮未运行 Cargo、单元测试、打包或实机验收。两种架构已执行的用例、原生通过用例、回环与真实模型轮次均为 0，清理未观测。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_aionrs_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_aionrs windows_aionrs_
py -3 scripts/verify_acp_windows.py --agent aionrs --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

## 2026-12-03 接续实施

已复查当前共享工作区及隔离入口。Windows `spawn_isolated_stdio` 已提供 LPAC、私有标准句柄和 Job 生命周期，但 AionRS 的 `Process` 仍使用普通子进程、Darwin 沙箱策略与 Unix MCP broker；模型中继的非 Unix `exchange` 仍返回 404。共享宿主入口可用不等于引擎已实现宿主模型与文件请求协议。双架构制品合约继续保持 `pending`，本轮未重新查询上游发行，也未构建制品。

本 key 可独立修复的断点是桥只以 `SHIJU_AIONRS_SANDBOX` 判定 Windows 受管请求。若只带 MCP、状态、技能或工作区等部分绑定，原入口会进入非受管 ACP 服务。现在八个 AionRS 专用受管变量任一存在（包括空值）均在服务启动之前明确拒绝；通用模型供应商变量仍沿用原有本地模式。`--version` 继续可用于诊断。

独占 `onboarding_aionrs` 已编写部分绑定的逐变量拒绝用例（八个变量、空值与非空值共十六种输入）和受管环境下的版本诊断正例；加上原有安装门禁，共三个 `windows_aionrs_` 测试函数待统一回归。本轮未运行 Cargo、单元测试、打包或实机验收，没有新增运行通过证据。

仍为实施阻塞。已评估复用现有隔离入口、直接移植 Darwin 配置和仅增加 `.exe` 引擎后缀：现有引擎依赖工作区读取、私有状态写入和回环网络，直接替换启动器或后缀无法在 LPAC 边界内维持这些能力；不采用非隔离回退。按公共文件归属，任务 53 需补共享 `acp-server` 引擎启动与宿主模型/文件/MCP 通道及明确的协议契约；本卡再据此实现固定源码的 Windows 引擎协议补丁。解除阻塞还需两种架构的受审桥与引擎 ZIP、摘要及原生验证环境；本轮不具备打包和实机验收授权。收到可用协议与制品后，再接通本 key 驱动、技能投影和双架构合约，执行上列定向命令。
