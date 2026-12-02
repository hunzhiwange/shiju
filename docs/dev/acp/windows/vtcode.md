# VT Code 0.183.0 Windows 回执

| 原生架构 | 安装合约 | ACP 启动 | 本轮运行证据 |
| --- | --- | --- | --- |
| Windows x64 | 接入网关受管安装。单文件 `vtcode.exe`，参数 `acp` | `cli_local`、`session_model` 均关闭 | 0 项执行 |
| Windows ARM64 | 固定版本无官方 MSVC ARM64 发行物 | 两种模型来源均关闭 | 0 项执行 |

## 制品静态核对

- 发行标签 `0.183.0` 对应提交 `4fd8e47a885c1224f122bde8b52f293071240525`。源码声明 `MIT OR Apache-2.0`，Rust 工具链为 `1.100.0`。发行资产清单只有 x64 Windows ZIP 和同一 PE 的兼容附件。 [固定发行](https://github.com/vinhnx/VTCode/releases/tag/0.183.0) · [发行资产清单](https://api.github.com/repos/vinhnx/VTCode/releases/tags/0.183.0) · [源码清单](https://github.com/vinhnx/VTCode/blob/0.183.0/Cargo.toml)
- 下载官方 x64 ZIP 后静态核对。ZIP SHA-256 `148842adb45798b6da097124c884f3f23805a3cb0af46f3293f3e0950df9af64` 与供应商摘要一致。ZIP 唯一条目 `vtcode.exe` 的 SHA-256 为 `ed46491ffe0c9c659e8cb78c4b467a740a3574b48d863984f44f2034ffd448b5`，PE32+ 机器类型 `0x8664`，证书目录为空。网关安装复用 HTTPS 下载、ZIP 和入口摘要、PE 架构与私有 DACL 校验。网关安装器需要 `python.exe` 出现在网关进程 PATH。VC 运行库需求、OS 架构、进程架构及运行时兼容性留待原生回归。 [官方 ZIP](https://github.com/vinhnx/VTCode/releases/download/0.183.0/vtcode-0.183.0-x86_64-pc-windows-msvc.zip) · [供应商摘要](https://github.com/vinhnx/VTCode/releases/download/0.183.0/vtcode-0.183.0-x86_64-pc-windows-msvc.sha256)
- 固定原包的 `session/new` 会忽略 `mcpServers`。历史 Darwin 回执和仓库 Linux 合约固定了同版本源码、锁文件与补丁摘要，可作为 Windows 构建输入。Windows 合约目前仅使用官方原包，补丁和隔离依赖尚未接通。 [固定版处理函数](https://github.com/vinhnx/VTCode/blob/0.183.0/crates/codegen/vtcode-acp/src/zed/agent/session_state/mod.rs#L388-L412) · [历史回执](../mcp-acceptance/vtcode.md) · [固定源码与补丁摘要](../../../../patches/acp-model-source/vtcode/linux.json)
- 复查共享工作区后，Windows 打包入口、VT Code 补丁目录和受管合约仍未提供双架构 Windows 补丁制品。任务 52 的安装诊断接线没有增加 VT Code 进程或模型转发路径。VT Code 驱动现明确拒绝 Windows `session_model`，在读取入口、生成配置或绑定中继凭据之前返回。

## 任务 53 接手项

1. `llm-runtime/src/acp/model_source/profile.rs::new_for_agent` 的 Windows 私有请求目录目前只开放 GLM。`skill_mounts/vtcode.rs` 的选中技能逻辑依赖 `vtcode.sb`，`acp-client/src/client/process.rs` 只有 VT Code 的 Seatbelt 和 Linux 启动接线。任务 9 的 `acp-host-io::isolated_stdio::windows` 是无网络的 LPAC 启动层，仅接收已审查的入口与参数。最小接线是为已审查的 VT Code 启动开放请求私有目录，复用现有 Windows 私有进程和受控 IPC 实现请求绑定的模型及 MCP 桥，再用固定 Windows 补丁制品消费会话级工具目录，按 Windows 文件边界投影只读技能。保持每次审批绑定原参数及调用 ID，验证 DenyAll、拒绝重放、撤权与旧会话历史绑定后，再调整对应架构的模型来源标记。ARM64 先取得同版本原生制品或由固定源码生成可审核 ZIP，记录构建来源、ZIP 摘要和入口摘要。
2. 当前共享实现的 `llm-runtime/src/acp/controls.rs::annotate_model_source` 已在 Windows 清除 `verified_cli_release` 和 `verified_platform`。本 key 探针已增加两字段为空的断言，统一回归仍需通过 `GET /v1/acp-model-source/vtcode` 核对双架构的字段与能力一致；此项不再是待实现阻塞。
3. `managed_runtime/windows.rs::install_native` 在发现已有损坏目录时直接传回校验错误，从而拒绝加载及重复安装。任务 53 如需支持原生安装修复，先用探针复现，再在既有私有根与安装互斥约束下校验新暂存制品后替换损坏目录，保留其他用户文件。需复验篡改、重试、故障恢复与重启发现。

## 统一回归待执行

```sh
python3 -m unittest discover -s scripts/tests -p test_vtcode_windows_probe.py
```

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_vtcode_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_vtcode windows_vtcode_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_acp_contract_rejects_empty_fake_and_wrong_arch_installations
py -3 scripts/verify_acp_windows.py --agent vtcode --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

独占探针检查 x64 冷装、网关入口、PE 与摘要、幂等、摘要篡改拒绝和恢复，同时检查 ARM64 的明确安装拒绝和两个架构的模型来源拒绝。x64 探针会把私有入口的 PE 机器字段改为 ARM64，确认外架构标记的入口因摘要不符被拒绝，然后恢复原文件。PE 架构门禁与摘要校验的独立对照使用上方注册层用例。当前预期深度探针在完成相应对照后以 `vtcode_windows_reviewed_isolated_launch_missing`（x64）或 `vtcode_arm64_native_artifact_missing`（ARM64）失败。历史 macOS 证据仅作对照。Windows 的网关提交与摘要、安装退出码、真实登录、会话恢复和流式终态、官方读、逐次批准、拒绝、挂载与撤除、回收、签名策略和真实模型均待取证。本轮未运行 Cargo、单元测试、打包或原生探针。

## 2026-12-03 快速实施续接

- 修复探针仍比较旧英文拒绝文案的问题，使用当前 `AcpModelSourceRejectionReason::UnsupportedCli` 文案。`session_model` 负例提供完整的合成模型引用，要求网关准确拒绝平台能力，不能把模型缺失或未知供应商作为通过证据。
- 安装下载使用现有 `http_body` 的 320 秒超时，沿用相邻适配器做法；支持私有 `VIBEWINDOW_CONFIG_DIR`，拒绝重解析运行时目录。篡改时同时要求 installed=false 和默认入口为空，并在异常后还原原字节。
- x64 原包恢复后执行 `--version`，检查固定版本、原生进程架构及 Job 回收，再经现有 `/desktop/acp-diagnostic/vtcode-windows` 网关入口核查原生握手。仅允许 `connected` / `authentication_required`；后者只记录鉴权需求，不证明登录或模型可用。脱敏报告新增 `vtcode_install`，只记录版本、摘要、布尔结果、诊断枚举与进程回收统计。即使上述对照全过，仍以隔离启动缺失退出失败。
- 新增独立 `scripts/tests/test_vtcode_windows_probe.py`，覆盖两架构阻塞终态、准确拒绝、历史标签拒绝、下载超时参数、篡改恢复、版本/架构/回收和握手负例。仅编写，未执行。
- **首个实施断点保持不变**：现有固定 x64 原包不能消费会话 MCP，受审 Windows 补丁制品和宿主模型/MCP 桥均未提供，ARM64 合约仍 pending。已评估复用固定源码与现有补丁作为构建输入，但本轮禁止构建、打包和原生验收，不能产生受审 Windows 摘要；Darwin/Unix 沙箱及传输不能替代 Windows 的隔离和 IPC。普通进程直连或仅开放能力标志不满足现行安全门禁，未采用。
- 继续实施所需输入：任务 53 提供请求绑定的 Windows 模型/MCP 桥和技能投影接线，以及固定版 x64、ARM64 原生补丁 ZIP、入口摘要与构建来源。随后在已授权双架构标准用户环境统一回归。两种模型来源继续关闭，编号卡保留 `已阻塞`。
