# Factory Droid · Windows 模型连接静态记录

2026-12-03 静态复核基线为 `d688d548df` 及共享工作区当前实现。制品信息取自前序任务 40 的 Windows 安装合同。本轮实际运行 0 项。Cargo 检查、编译、单元测试、红绿灯、原生回环和真实账户验收均待安排。两种架构都没有本轮采集的宿主、退出码、推理协议或认证回执。

| 原生 Rust host | 固定入口 | 原版 PE SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `config/acp-runtime/windows/droid-1.9.0-x86_64/droid.exe`，AVX2 版本 | `f29e590a0c69bd0bbf332d3824b84701dd8f63ee99311db73fe3c147974a3ee3` |
| `aarch64-pc-windows-msvc` | `config/acp-runtime/windows/droid-1.9.0-aarch64/droid.exe` | `9114dc6fe390b91830dc50875a681326d23e2f11d9c3ac32edbb693462b02011` |

两种原版制品的 ACP 参数均为 `exec --output-format acp`。Windows 发现校验运行时根目录的私有 DACL、安装树的重解析点、文件摘要及 PE 架构。两种模型来源在安装合同中均为关闭。 [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/droid.json) · [前序任务 40](../../windows/droid.md)

共享提交 `5fe52fb082` 将旧聊天入口的绑定连接统一拒绝替换为按受审驱动和原生协议准入。Droid 驱动选择 `generic-chat-completion-api`，使用原生流式 `POST /v1/chat/completions`。现有会话配置将主模型和规划模型都指向私有 `settings.json` 中的回环中继，并启用 Factory Home 隔离、Airgap、禁用系统钥匙串和动态配置。会话文件保存中继令牌，供应商凭据由网关持有。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Droid 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/droid.rs)

| 场景 | 两架构静态预期 | 回环推理请求预期 |
| --- | --- | --- |
| API key，Chat → Chat | 建立并选中供应商连接后，`session_model` 在选模阶段按 Windows 合同返回 `UnsupportedCli`。原生 Chat 协议匹配，正向链路待上述运行边界接通。 | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 生产入口在建立连接时返回 `unsupported model connection method`。任务 6 本机登录获验后，还需复验当前绑定合同对不同协议的选模拒绝。 | 0 |
| 独立 `cli_local` | 当前 Windows 合同在启动前拒绝。获得受审的原生配置与进程隔离后，使用独立 Factory 配置补验。 | 不适用 |

任务 6 的登录证据仅影响 ChatGPT 分支。原生 Chat 的剩余依赖包括复用 Windows 私有配置目录的 DACL 和清理、二次校验驱动生成的 `--settings` 及固定模型参数、确认原版对 Airgap/BYOK 的行为，以及补足与现有 `ApproveReads` 对等的文件、子进程和网络隔离。现有受限 Droid 分支仍限定 Darwin arm64。Job Object 主要用于进程管理与回收，文件与出站访问需要独立核验。 [私有配置目录](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [Windows 命令校验](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [现有审批分支](../../../../../crates/libs/llm-runtime/src/acp/request.rs)

## 当前实施边界

- 原生 Chat 分支不依赖任务 6，可独立推进。现有原版双架构制品身份已固定，当前缺口是受审 Windows 启动与隔离接线，并非缺固定下载地址。`AcpLaunchProfile::new_for_agent` 的 Windows 私有目录仍仅允许 `glm-acp-agent`；`verify_windows_acp_launch` 对 Droid 先检查关闭的来源合同，再要求完整 argv 等于固定入口，尚无宿主生成 `--settings`、`--model`、`--spec-model` 的精确复核路径。
- 现有 `DroidSandbox::command` 与 `request.rs` 的受限 Droid 选择仍限定 Darwin arm64，使用 `/usr/bin/sandbox-exec`；Windows Job Object 不能替代文件、子进程和出站隔离。前序 Windows 任务 40/53 与共享任务 136 需交付等效受审边界、私有配置生命周期，以及原版 Windows Airgap/BYOK 行为证据。若确需修改 PE 的 v2 制品，还需先取得修改分发授权和逐架构摘要/签名；不得把 Darwin/Linux 补丁视为 Windows 授权或替代制品。
- `cli_local` 可独立核验原生 Factory 配置和账户隔离，不依赖 ChatGPT 登录；其受审 Windows 原生配置及进程边界尚未交付，合同继续关闭。ChatGPT 分支另需任务 6 的双架构本机授权回执；该任务已写实现和单测、状态待回归，生产门槛仍关闭。
- `1b20de4839` 已接入两项 `windows_droid_` 单测及双架构双拒绝夹具，覆盖当前协议与来源门槛，现有正式入口仍与其一致。本卡不重复编写同义测试，也不修改其他所有者的共有驱动。当前拒绝分支待回归；正向会话仍缺实施所需受审边界，整体保留已阻塞。

## 统一回归

预登记的 `acp_bound_windows_droid` 读取此卡独立夹具。共享提交 `20f8c0ed88` 已使 `copy_runtime` 在构建 `config/acp-runtime/windows` 时调用 `windows_private_dir::create_or_verify`，并在跨后端回归中用 `DirectoryGuard::open_private` 检查私有 DACL。旧暂存阻塞已消除，原生执行结果仍待统一回归；不能再将其列为未实施依赖。 [绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/droid.json) · [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有暂存器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

在两种原生宿主分别运行以下命令。单测命令预期命中 2 项。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向仅含对应受审制品的暂存源目录。端到端命令预期精确命中 1 项，其中有两个独立场景。先回读实际 `droid --version`、PE SHA-256 和 Authenticode 信任链。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_droid_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_droid -- --ignored --exact --nocapture
```

具备受审启动后，从正式聊天入口先补验原生 Chat 的两轮回复、工具调用 ID 与结果的对应关系、取消后关闭上游流，以及错误来源和撤权后零新增请求。记录实际 OS、Rust host、源码版本、制品版本与摘要、退出码、有效测试数、请求协议与脱敏认证布尔值。零推理请求时协议及认证标为不适用。回环和获授权真实账户分别留存，Windows 原生能力以对应架构的实际回执为准。
