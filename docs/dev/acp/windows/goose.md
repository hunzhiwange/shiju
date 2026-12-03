# Goose 1.57.0 Windows 回执

| 架构 | 安装合约 | 网关模型来源 | Windows 运行回执 |
| --- | --- | --- | --- |
| x64 | 固定官方 ZIP、PE 摘要和 `goose acp` 参数 | `cli_local` 和 `session_model` 均关闭 | 未运行 |
| ARM64 | 待受审原生构建，固定 v1.57.0 源码输入 | `cli_local` 和 `session_model` 均关闭 | 未运行 |

## 制品静态核对

- 官方 v1.57.0 对应提交 `30bba95105e59bc3e7df624cf6b4d433690cfe12`，许可为 Apache-2.0。核对完整发行资产列表及构建工作流，Windows CLI 和独立 ACP 发行仅有 x64。源码归档 SHA-256 为 `36fcab524e25ca563830757bf2da8a68716ea2a5d7ca2f055dec4647b78548d9`。[发行清单](https://github.com/aaif-goose/goose/releases/expanded_assets/v1.57.0) · [Windows CLI 构建](https://github.com/aaif-goose/goose/blob/v1.57.0/.github/workflows/bundle-windows.yml) · [许可](https://github.com/aaif-goose/goose/blob/v1.57.0/LICENSE)
- 标准 x64 ZIP SHA-256 为 `1ab2117ceec37f95be4d3ad0cdb921d3e97fd8b0fa244046631ecf4b7619d502`，与发布页一致。包内唯一文件 `goose-package/goose.exe` 是 x64 PE32+，SHA-256 为 `ee39aee30805fda80ed996a4e2e9940d04ec855436315b8deb96950231145242`。PE 证书目录为空，以固定 ZIP 和文件摘要验证完整性。PE 导入 `MSVCP140.dll`、`VCRUNTIME140.dll`、`VCRUNTIME140_1.dll` 及 UCRT。冷装需核对网关 PATH 上的 Python 与系统 VC++ 运行库。[官方 CLI ZIP](https://github.com/aaif-goose/goose/releases/download/v1.57.0/goose-x86_64-pc-windows-msvc.zip)
- 独立 x64 `goose-acp.exe` 属于另一入口。其 ZIP 和 PE 摘要分别为 `d5d338d3a51f916a7df5f139957b16cd791e131b2101b9a18eb5548714f9b8a1` 和 `7f2ab697f2c2d12becb68b93b91ee456275647699a0b946856770889921ddadf`。本合约沿用正式 CLI 的 `acp` 子命令。[独立 ACP ZIP](https://github.com/aaif-goose/goose/releases/download/v1.57.0/goose-acp-x86_64-pc-windows-msvc.zip) · [CLI 分派](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose-cli/src/cli.rs)

## 首个能力断点

- 原版 ACP 的 `approve` 模式仍接受供应商保存的 `AlwaysAllow`。原版会话加载只在收到非空 MCP 列表时增加或替换扩展，空列表会保留旧选集。它还能恢复挂起的确认流程。主机 `goose_access.rs` 的模式同步无法撤回供应商已保存的许可或扩展。固定 x64 安装入口因此只交付制品和发现，两个模型来源都保留明确拒绝。[审批实现](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/permission/permission_inspector.rs) · [扩展恢复](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/acp/server.rs) · [会话加载](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/acp/server/load_session.rs)
- 原版 `goose acp` 缺少 `--shiju-model-source`。Darwin 共存补丁的持久历史目录依赖 Unix UID/模式校验，在非 Unix 路径明确失败。Linux 会话补丁的审批和恢复门禁只在 Linux 受管模式启用。Windows 源码构建需先移植受管锁、历史目录校验、选集替换与旧审批拒绝，再为 x64 和 ARM64 固定产物和构建回执。现有补丁及 Linux 正在进行的改动没有纳入 Windows 合约。[Darwin 共存补丁](../../../shiju/acp-model-source/evidence/goose/v1.57.0-model-lock-skill-coexistence.patch) · [Linux 会话补丁](../../../../patches/acp-model-source/goose/linux-session.patch)

## 任务 53 共享接线

1. `model_source::verify_session_model_config` 在配置驱动前核对合约中的基础 `["acp"]`。Goose 驱动随后追加 `--shiju-model-source`。Windows 的 `acp-client/client/process.rs::spawn_child_with_stderr` 再拿最终参数调用同一个精确匹配，`managed_runtime/windows.rs::verify_identity` 会拒绝。补独立的受审最终参数检查，分别固定基础配置和受管最终参数，保留路径、摘要、模式与启动引用检查。复验基础入口、合法后缀、丢失/重复/多余参数及伪造路径。
2. `llm-runtime/acp/skill_mounts/mod.rs::validate` 对所有 Windows 已选技能提前拒绝。Goose 扫描钩子还要求 Darwin `build-receipt.json` 的固定补丁值。待 Windows 扫描器有受审制品后，只对有对应合约的 Goose 放行并按 Windows 安装身份校验。历史目录由网关按现有私有目录 DACL 和租户/项目/会话启动引用隔离，供应商拒绝重解析路径。复验项目与全局同名优先级、撤除、其他供应商能力和不同账户/租户间的拒绝。
3. `llm-runtime/acp/request.rs::validate_linux_session_mcp` 只处理 Linux。当前 Goose 的模型来源门禁会先阻断请求。任务 53 在开启来源前应接入 Goose 的受审 Windows MCP 合约，入口只传批准选集。用真实只读 tree 与 MCP 同轮验证调用 ID 和返回，并在空选集恢复、显式拒绝和中断审批恢复后核对零次未授权执行。

复查共享工作区时，网关安装接口已带 `unavailable_reason`，桌面诊断已能调用网关的 `/desktop/acp-diagnostic/{id}`。Goose 探针使用已校验的原版 PE 和私有配置执行 `initialize` 对照。诊断只记录固定状态，`connected` 或 `authentication_required` 仍只证明握手。共享启动参数、Windows 技能门禁和 MCP 入口的上述断点仍在。现有 Goose 构建输入、补丁和回执仍只有 Darwin 或 Linux 路径，未见可接入的 Windows 安全补丁产物或 ARM64 原生制品。

## 本轮接续实施

复查任务 33、现有回执及共享工作区后，安全模型来源仍未达到可开启条件。本轮补齐原版 CLI 对照中的运行期身份与回收取证：`--version` 和 `acp --shiju-model-source` 各自在 Job Object 内核对实际进程架构，架构不符即终止该对照；在架构拒绝、超时或 CLI 结果不符时也保存进程退出与回收字段。公开回执只保留已知架构和固定生命周期字段，不包含命令输出或私有目录。新增 4 个 Python 测试覆盖双命令身份、异架构拒绝、CLI/清理失败及超时后的证据保留。

原版 x64 安装仅能作为安装与握手基线；直接套用 Darwin 历史目录校验会在非 Unix 路径失败，直接套用 Linux 会话补丁不会启用 Windows 审批/恢复门禁。这两条替代路径均不足以安全开启模型来源。首个实施断点仍为缺少已移植受管模型锁、Windows 私有历史校验、MCP 选集替换和旧审批拒绝的 v1.57.0 Windows 源码补丁及双架构固定构建产物。恢复需提供对应补丁/构建回执、x64 与 ARM64 原生 PE 摘要，再由任务 53 完成前述共享接线。本轮未构建候选、不将未生成的摘要写入安装合约、不升档能力。

## 回归

从仓库根分别在 x64 和 ARM64 Windows 标准用户环境运行。

```powershell
py -3 scripts/verify_acp_windows.py --agent goose --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_goose_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_goose windows_goose_
```

当前探针的 x64 预期先核对冷装、发现、幂等、篡改后的发现和重装拒绝、两个模型来源拒绝、原版 CLI 参数、实际进程架构与网关握手，再以 `goose_stock_launch_lacks_safe_approval_restore` 结束。ARM64 核对安装说明原因、安装请求拒绝、发现为空及两个模型来源拒绝，以 `goose_native_arm64_release_unavailable` 结束。正式通过仍需当前双架构网关、受审 Goose、运行期进程身份、登录与模型回读、恢复、审批、MCP/技能共存、取消和清理的原生回执。已编写 10 个 Python 单元测试和 1 个 Rust 集成测试。Cargo、单元测试、网关探针、打包、原生运行及真实模型均未运行。有效原生用例数为 0，退出码和进程回收待采集。
