# Goose 1.57.0 Windows 回执

| 架构 | 安装合约 | 网关模型来源 | Windows 运行回执 |
| --- | --- | --- | --- |
| x64 | 固定官方 ZIP、PE 摘要和 `goose acp` 参数 | `cli_local` 和 `session_model` 均关闭 | 未运行 |
| ARM64 | 双架构源码配方已写齐，待原生构建 | `cli_local` 和 `session_model` 均关闭 | 未运行 |

## 制品静态核对

- 官方 v1.57.0 对应提交 `30bba95105e59bc3e7df624cf6b4d433690cfe12`，许可为 Apache-2.0。核对完整发行资产列表及构建工作流，Windows CLI 和独立 ACP 发行仅有 x64。源码归档 SHA-256 为 `36fcab524e25ca563830757bf2da8a68716ea2a5d7ca2f055dec4647b78548d9`。[发行清单](https://github.com/aaif-goose/goose/releases/expanded_assets/v1.57.0) · [Windows CLI 构建](https://github.com/aaif-goose/goose/blob/v1.57.0/.github/workflows/bundle-windows.yml) · [许可](https://github.com/aaif-goose/goose/blob/v1.57.0/LICENSE)
- 标准 x64 ZIP SHA-256 为 `1ab2117ceec37f95be4d3ad0cdb921d3e97fd8b0fa244046631ecf4b7619d502`，与发布页一致。包内唯一文件 `goose-package/goose.exe` 是 x64 PE32+，SHA-256 为 `ee39aee30805fda80ed996a4e2e9940d04ec855436315b8deb96950231145242`。PE 证书目录为空，以固定 ZIP 和文件摘要验证完整性。PE 导入 `MSVCP140.dll`、`VCRUNTIME140.dll`、`VCRUNTIME140_1.dll` 及 UCRT。冷装需核对网关 PATH 上的 Python 与系统 VC++ 运行库。[官方 CLI ZIP](https://github.com/aaif-goose/goose/releases/download/v1.57.0/goose-x86_64-pc-windows-msvc.zip)
- 独立 x64 `goose-acp.exe` 属于另一入口。其 ZIP 和 PE 摘要分别为 `d5d338d3a51f916a7df5f139957b16cd791e131b2101b9a18eb5548714f9b8a1` 和 `7f2ab697f2c2d12becb68b93b91ee456275647699a0b946856770889921ddadf`。本合约沿用正式 CLI 的 `acp` 子命令。[独立 ACP ZIP](https://github.com/aaif-goose/goose/releases/download/v1.57.0/goose-acp-x86_64-pc-windows-msvc.zip) · [CLI 分派](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose-cli/src/cli.rs)

## 首个能力断点

- 原版 ACP 的 `approve` 模式仍接受供应商保存的 `AlwaysAllow`。原版会话加载只在收到非空 MCP 列表时增加或替换扩展，空列表会保留旧选集。它还能恢复挂起的确认流程。主机 `goose_access.rs` 的模式同步无法撤回供应商已保存的许可或扩展。固定 x64 安装入口因此只交付制品和发现，两个模型来源都保留明确拒绝。[审批实现](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/permission/permission_inspector.rs) · [扩展恢复](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/acp/server.rs) · [会话加载](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/acp/server/load_session.rs)
- 原版 `goose acp` 缺少 `--shiju-model-source`。Darwin 共存补丁的持久历史目录依赖 Unix UID/模式校验，在非 Unix 路径明确失败。Linux 会话补丁的审批和恢复门禁只在 Linux 受管模式启用。本轮新增独立 Windows 源码补丁，已移植受管锁、历史目录校验、选集替换与旧审批拒绝；原生构建及其运行证据尚未执行。源码配方不等于已发布 Windows 制品。[Darwin 共存补丁](../../../shiju/acp-model-source/evidence/goose/v1.57.0-model-lock-skill-coexistence.patch) · [Linux 会话补丁](../../../../patches/acp-model-source/goose/linux-session.patch)

## 任务 53 共享接线

1. `model_source::verify_session_model_config` 在配置驱动前核对合约中的基础 `["acp"]`。Goose 驱动随后追加 `--shiju-model-source`。Windows 的 `acp-client/client/process.rs::spawn_child_with_stderr` 再拿最终参数调用同一个精确匹配，`managed_runtime/windows.rs::verify_identity` 会拒绝。补独立的受审最终参数检查，分别固定基础配置和受管最终参数，保留路径、摘要、模式与启动引用检查。复验基础入口、合法后缀、丢失/重复/多余参数及伪造路径。
2. `llm-runtime/acp/skill_mounts/mod.rs::validate` 对所有 Windows 已选技能提前拒绝。Goose 专属扫描钩子已接入 Windows 构建回执的源/补丁/锁文件摘要和原生架构校验，并要求已发布模型来源能力；旧 Darwin 回执不能代替。待 Windows 扫描器有受审制品后，共享入口只对有对应合约的 Goose 放行。历史目录由网关按现有私有目录 DACL 和租户/项目/会话启动引用隔离，供应商拒绝重解析路径。复验项目与全局同名优先级、撤除、其他供应商能力和不同账户/租户间的拒绝。
3. `llm-runtime/acp/request.rs::validate_linux_session_mcp` 只处理 Linux。当前 Goose 的模型来源门禁会先阻断请求。任务 53 在开启来源前应接入 Goose 的受审 Windows MCP 合约，入口只传批准选集。用真实只读 tree 与 MCP 同轮验证调用 ID 和返回，并在空选集恢复、显式拒绝和中断审批恢复后核对零次未授权执行。

复查共享工作区时，网关安装接口已带 `unavailable_reason`，桌面诊断已能调用网关的 `/desktop/acp-diagnostic/{id}`。Goose 探针使用已校验的原版 PE 和私有配置执行 `initialize` 对照。诊断只记录固定状态，`connected` 或 `authentication_required` 仍只证明握手。共享启动参数、Windows 技能门禁和 MCP 入口的上述断点仍在。本轮已补齐 Windows 源码与制备路径，尚未生成或验收 Windows 安全补丁 PE/ZIP 产物。

## Windows 源码实施

本轮在固定源码上实际应用既有 Darwin 模型/技能补丁和 Linux 会话安全补丁，再独立生成 [windows-host.patch](../../../../patches/acp-model-source/goose/windows-host.patch)。它直接修改供应商生产调用链，不依赖运行时打补丁。源码、许可、原始/修改后 Cargo.lock、21 个修改文件和补丁摘要固定于 [windows-source.json](../../../../patches/acp-model-source/goose/windows-source.json)。新增依赖仅为上游锁文件已有的 `windows-sys 0.61.2` 直接依赖边，未解析或升级其它依赖。

- `goose acp --shiju-model-source` 同时启用受管策略和模型锁；`goose acp --shiju-managed` 启用同一审批、恢复与选集策略并保留本地 Provider/模型。普通 `acp` 清除继承的受管标记和模型锁。受管启动拒绝调度器，并要求有效的主机启动引用；本地来源的引用注入仍需任务 53 接线。
- 旧 `AlwaysAllow` 重新交给主机审批，原生 `NeverAllow` 继续拒绝；仅公布一次允许/拒绝，取消后与过期审批不执行工具。恢复前拒绝未完成审批，拒绝更改原工作目录与恢复 recipe 扩展；在互斥区重建会话并完整替换 MCP 选集，空列表能撤除旧 MCP，重名 MCP 无法覆盖官方工具。
- 持久历史按既有 `vw-session-model:<64 位小写摘要>` 分区。移植 ShiJu 已有 Windows 原语，以当前进程 SID 创建受保护、可继承、仅当前用户完全访问的 DACL；逐级持有本地卷和目录句柄，经 `NtCreateFile` 相对父句柄打开并拒绝重解析点，拒绝设备名、ADS、UNC 和重定向卷。根、会话、data 与 state 句柄持有到进程退出，既有不安全目录明确拒绝且不修复权限。移植代码保留 MIT 许可，输出同时包含上游 Apache-2.0 与 ShiJu MIT 许可。
- 模型锁仍在最终 OpenAI 载荷边界覆盖恢复或配置残留的模型，包括看似推理后缀的字面模型名；原生模型模式不注入锁。

补丁内新增 14 项独立原生单元测试，覆盖持久历史重开/隔离、DACL、目录替换和 junction 拒绝、旧许可、MCP 撤除/重名、恢复中断审批和最终模型锁。Goose 专属技能挂载钩子新增 3 项 Windows 回执单元测试；另新增 12 项 Python 制备测试，覆盖安全解包、摘要、架构、槽位/Job 顺序、清理失败保留源码与候选门禁。测试均未运行。

## 双架构制备入口

[build_windows.py](../../../../patches/acp-model-source/goose/build_windows.py) 在 x64 和 ARM64 Windows 标准用户、对应原生 MSVC 开发环境分别运行同一命令。需预装源码指定的 Rust 1.99.0、Windows SDK、MSVC、Git，以及依赖构建所需的 CMake/Protobuf 等工具。构建前核对 Rust host、MSVC 目标、SDK/编译器版本，记录发现的工具摘要；可传固定源码归档以离线制备。

```powershell
# 从仓库根运行；当前进程必须处于对应原生架构的 MSVC 开发环境。
$Parent = (Resolve-Path $env:TEMP).Path
py -3 patches/acp-model-source/goose/build_windows.py $Parent --source-archive C:\private\goose-v1.57.0.tar.gz
# 或只制备供原生单元回归使用的已打补丁源码，不运行 Cargo：
$Source = py -3 patches/acp-model-source/goose/build_windows.py $Parent --prepare-only --source-archive C:\private\goose-v1.57.0.tar.gz
```

入口先校验源码摘要，拒绝 Windows 别名/ADS/目录逃逸与重复成员，仅跳过上游 bin/Hermit 开发软链接。Git 应用补丁隔离父仓库与继承配置，应用后和构建后核对修改文件及锁文件摘要。构建使用现有 `cargo_slot.slot(ROOT)`、同一对缓存目录和 Job Object，以 `--locked -j 1` 串行构建 `goose-cli` 的正式 `goose.exe`；关闭默认重型功能，启用 rustls 与 bundled-mcp，保留上游 Windows 链接参数并使用静态 CRT。Job 收尾后、槽位释放前复制制品；回收失败时保留源目录并让槽位入口保留锁。

实际运行后输出私有 `candidate/`：对应原生 PE、固定 ZIP 容器元数据、构建回执和 `contract-target.json`。片段保持 `status: pending`、两个模型来源为 false；包含现有 standalone 合约需要的入口、参数、文件摘要和归档摘要，尚无发布 URL。完成原生与共享接线回归后才可补受审 URL、转 reviewed 并启用已证明的能力；不把 Rust 源码补丁写入供运行时安装器使用的 `windows/goose.patch`。已附制备入口到 ARM64 的 pending 候选元数据，官方 x64 安装合约继续交付原版。

输入与配方可复核；二进制逐字节复现还需匹配回执中的原生编译器/SDK及工具。当前未生成 ZIP/PE 摘要或构建回执，没有原生通过结论，也不发布或签名。

## 回归

从仓库根分别在 x64 和 ARM64 Windows 标准用户环境运行。

```powershell
py -3 scripts/verify_acp_windows.py --agent goose --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_goose_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_goose windows_goose_
```

当前探针的 x64 预期先核对冷装、发现、幂等、篡改后的发现和重装拒绝、两个模型来源拒绝、原版 CLI 参数、实际进程架构与网关握手，再以 `goose_stock_launch_lacks_safe_approval_restore` 结束。ARM64 核对安装说明原因、安装请求拒绝、发现为空及两个模型来源拒绝，以 `goose_native_arm64_release_unavailable` 结束。正式通过仍需当前双架构网关、受审 Goose、运行期进程身份、登录与模型回读、恢复、审批、MCP/技能共存、取消和清理的原生回执。已编写 10 个 Python 单元测试和 1 个 Rust 集成测试。Cargo、单元测试、网关探针、打包、原生运行及真实模型均未运行。有效原生用例数为 0，退出码和进程回收待采集。

制备相关补验命令（仅统一回归时执行；`$Source` 为上方 prepare-only 返回路径）：

```powershell
py -3 -m unittest discover -s scripts/tests -p test_goose_windows_candidate.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_goose_skill_receipt_
$Target = if ($env:VSCMD_ARG_TGT_ARCH -eq 'arm64') { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
py -3 scripts/cargo_slot.py cargo +1.99.0 test -j 1 --locked --manifest-path "$Source/Cargo.toml" --config "$Source/.cargo/config.toml" --target $Target -p goose --lib windows_goose_
py -3 scripts/cargo_slot.py cargo +1.99.0 test -j 1 --locked --manifest-path "$Source/Cargo.toml" --config "$Source/.cargo/config.toml" --target $Target -p goose-providers --lib windows_goose_
```

预期过滤命中供应商 goose 库 12 项、goose-providers 库 2 项；实际有效数以之后的原生运行输出为准。当前只做 Python/Rust 语法解析、固定源码补丁适配与摘要核对、差异空白检查。Cargo、单元测试、打包和 Windows 实机均未执行。本卡自身源码实施完成，保留为 `待回归` 跟踪双架构制备及任务 53 的最终参数、技能与 MCP 入口共享接线。
