# Factory Droid 1.9.0 Windows 回执

任务 40 已接入 x64 和 ARM64 原版托管安装及发现。两种模型来源 `cli_local`、`session_model` 暂不开放。Windows 回归待做。

## 固定制品

Factory 的两个原版 ZIP 均只含普通文件 `droid.exe`。本轮读取了完整 ZIP、包内 PE 和厂商直接分发的 PE，独立计算 ZIP 与 PE 的 SHA-256。两份包内 PE 分别与厂商发布的 Windows `x64`、`arm64` 独立可执行文件及其官方 `.sha256` 一致。两份 PE 均带证书表，Windows Authenticode 信任链待在实机核验。安装从 Factory 下载原版文件，使用与其他固定版 ACP 相同的网关私有目录和架构校验。 [Factory CLI 固定版说明](https://docs.factory.com/droid-cli/cli-reference#direct-binary-download) · [Windows 安装入口](https://app.factory.ai/cli/windows) · [ShiJu Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/droid.json)

| 原生架构 | ZIP 字节数与 SHA-256 | PE machine 与 SHA-256 |
| --- | --- | --- |
| x64 | 345862024 · `0170db4d5b0fd5737611935c128fae37de81e235dad0570e5974ba0650e746f0` | `0x8664` · `f29e590a0c69bd0bbf332d3824b84701dd8f63ee99311db73fe3c147974a3ee3` |
| ARM64 | 251554184 · `4cd7dba0bc23ac08a6ba1e2992e5a2e3e5bd3cbf8547dd0f7fc3b02153d14439` | `0xaa64` · `9114dc6fe390b91830dc50875a681326d23e2f11d9c3ac32edbb693462b02011` |

受管发现返回绝对路径及固定参数 `exec --output-format acp`。Windows 合约使用未修改的原版。x64 ZIP 对应厂商 AVX2 路径，厂商另有 x64-baseline 裸 PE，SHA-256 为 `df20e2e02e9fb616dc346dd1fefed0fc2a9fafb78c18b6aace8c7a8bf5d16659`。现有 ZIP 安装入口只固定前者。以非 AVX2 x64 支持为目标时，应补 CPU 识别与固定裸 PE 安装能力，或由 Factory 提供独立固定 ZIP。通用安装器还需要网关 PATH 上的 `python.exe`，MSI 环境需单独检查。

## 任务 53 接线与复验

1. `managed_runtime/windows.rs` 的 `Target::Reviewed` 在每架构仅选择一个目录，`install.py::install_windows_native` 的受审补丁输入是文本 unified diff。Droid 的 Darwin v2 由 `patches/acp-model-source/droid/apply.py` 校验 Bun 模块位置和原版摘要、重写模块并在 Darwin 签名，已有 Linux 布局与 Windows PE 独立。Darwin 原版摘要为 `b62ce8de0ed7ffaada1abb2a017fe182021003694e85fe7f3b1136ad43628a5d`，v2 为 `0858a4f7411b0159780246598fc6170a17d695556e4da66ab939bff82b58050b`，补丁脚本为 `d497cfb32cb63da74085535efa3ceb8c506fb795da6279d1d952e18403dc8d58`。如果同版 Windows 原版仍需 v2，先确认 Factory 修改和分发授权，再逐架构审查 PE 布局、固定实际发布摘要与 Windows 签名。共享发现应先检查独立 v2，再在 v2 路径确实缺失时选用完整性已验证的原版。v2 路径存在但缺文件、重定向或摘要污染时必须拒绝，保留原版目录以便诊断。原版回退的能力须按原版证据单独判定。当前探针只覆盖 Windows 原版安装缺失、完整和污染。 [Darwin 受管安装和原版对照](../mcp-acceptance/droid.md#受管安装接入)
2. `model_source/profile.rs::new_for_agent` 的 Windows 私有目录门禁仅允许 GLM。首次可复验的网关断点是两种来源的选择拒绝。在开放 `session_model` 前，将经核验的 Droid 启动接入同一私有 DACL 分配、文件校验与清理，并验证共享 Windows 校验允许预检的固定 argv，再仅接受 Droid 驱动生成的私有设置路径和固定模型标识。复用现有 Droid 的 Airgap/BYOK 回环和账户隔离，分别复验未登录、失效、重登及授权真实服务；按实际安装入口回读能力、进程架构、模型和恢复后的会话 ID。
3. `request.rs` 的受限 Droid 分支、`skill_mounts/mod.rs::validate`、`skill_mounts/droid.rs` 和 `acp-client/src/client/droid_sandbox.rs` 仍走 Darwin 路径。Windows 需在现有 Job Object 与私有目录基础上接入等效文件、子进程和网络边界，明确核实允许同一已审 Droid 自身派生、只读工作区及已选技能和受控回环。Job 回收本身不能证明权限隔离。用同版原版先观测 `ToolSearch` 延迟发现，再与受审 v2 首轮直出对照。共享探针需支持原生 stdio 的可控输入及 MCP 夹具。沿用 Droid 历史探针的工具关联方式，在同轮验证官方 `Read` 和 MCP 的不同输出按各自调用 ID 进模型续轮，每次批准产生一次真实调用，拒绝、撤除和旧会话撤权时下游零执行。继续覆盖原生 `initialize`、恢复、网关重启、SSE 重连、终态和 Job 回收。 [Droid 共存基线](../skill-coexistence/droid.md)

## 待运行

在两种架构的标准用户 PowerShell 分别运行。当前探针检查冷装、固定入口、幂等、原版污染拒绝及恢复、两种模型来源的准确拒绝和原版版本回读。上述断言均成立时，深度检查预期在 `droid_windows_reviewed_acp_launch_unavailable` 退出 1。统一回归另覆盖取消后重试、重启发现、原生安装包 PATH、Authenticode 和任务 53 的接线场景。

```powershell
py -3 scripts/verify_acp_windows.py --agent droid --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_droid_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_droid windows_droid_
```

本轮未运行 Cargo、单元测试、打包或 Windows 实机探针。两架构的原生、回环及真实模型有效用例均为 0，无运行退出码、会话终态或回收记录。
