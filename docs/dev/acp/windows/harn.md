# Harn 0.10.201 Windows 回执

任务 18 已阻塞。x64 有官方候选，缺受管启动器及会话隔离。ARM64 同时缺官方原生制品。生产合约两架构均为 `pending`，保留安装、内置启动及模型来源门禁。

## 固定制品

- 官方 x64 ZIP 含 `harn.exe`、MIT 和 Apache-2.0 许可及第三方声明。实读归档为 88,900,726 字节，SHA-256 `65b7023f20d2280e45d34cc0b7fd630fcc2c873e831694753ff000e4d7fa0fff`，与官方 API 和 `SHA256SUMS` 一致。引擎 SHA-256 为 `38e60ca9329962fb491e4ce8229bf62d9913a81ff2120fa0658d09991d3f97a8`，静态读到 PE machine `0x8664`，PE 证书表为空。ZIP 未随附运行库 DLL。目标机依赖解析、启动策略及下载信任仍待原生验证。 [官方发布](https://github.com/burin-labs/harn/releases/tag/v0.10.201) · [上游校验清单](https://github.com/burin-labs/harn/releases/download/v0.10.201/SHA256SUMS)
- 官方发行清单无 `aarch64-pc-windows-msvc` 制品。受审源码候选固定为 `4914194ae9f56b0046210ca90ef6f927988e727e`，归档与技能补丁沿用既有 v5 摘要 `26aca7b48967035e57924268ba86fce9b0adc8b687d006346deb755d662f7d2f` 与 `30752aa0fadd36675e1b088cbca5eb8a20de3e98cc0cc1f5a0c5b7d1e10d420a`。补丁增加 ACP 延迟读取和签名判断，两个 Windows MSVC 目标均须取得应用补丁后重新构建并核验的 PE。 [完整资产列表](https://api.github.com/repos/burin-labs/harn/releases/tags/v0.10.201) · [固定源码](https://github.com/burin-labs/harn/tree/4914194ae9f56b0046210ca90ef6f927988e727e) · [macOS v5 基线](../skill-coexistence/harn.md#受管-v5-源码接入)

## 生产断点和任务 53 接线

1. `managed_runtime/windows.rs` 对 `pending` 拒绝安装，发现结果为空。固定版原生 `serve acp --session-environment isolated` 接收空的 `mcpServers`，拒绝非空列表。v5 的 pipeline、延迟技能补丁及宿主代理提供保留原生审批的移植基线。两架构需要核验独立启动器和补丁引擎，ZIP 合约须覆盖全部文件、PE 身份和 SHA-256。复验冷装、重试、幂等、篡改拒绝及 MSI 网关发现。 [固定版 ACP 协议](https://github.com/burin-labs/harn/blob/v0.10.201/docs/src/harn-serve.md#acp)
2. `model_source/profile.rs::new_for_agent` 的 Windows 私有目录分支目前只给 GLM 分配目录，Harn 的 `drivers/harn.rs` 也在写 provider 和 pipeline 前拒绝 Windows。最小接线是按受审 Harn 身份复用 Windows 私有 DACL 分配及文件验证，为 Harn 状态目录建立同等约束。Harn 专用启动器需替换 Unix 的信号、stdin 和 `dir_fd` 文件快照实现，校验绑定的规范工作区。引擎的模型请求和文件工具沿既有授权，经私有 stdio 转给宿主代理。Windows LPAC 路径默认离线，应保留无网络和子进程约束，验证中继凭据只在本次调用中使用。
3. `skill_mounts/mod.rs::validate` 拒绝 Windows 技能选择，现有 Harn launcher 依赖 Unix 的 `O_NOFOLLOW` 等标志制作原生技能快照，且复用 Cortex `sandbox-exec` 启动 stdio MCP。应将经过重解析点及目录边界检查的只读技能选集交给受审 Harn 加载器，保留原生优先级、禁用语义、签名和正文延迟加载。MCP 由 Windows 隔离宿主独立启动，保留拒绝优先、原调用 ID 和参数匹配、一次性审批和取消清理。公共 `Context.coexistence` 当前固定 SSE 传输，需增加 stdio 夹具，并用实际模型续轮和下游审计核对无挂载、挂载、撤除、拒绝四轮计数 0/1/0/0。取消后核对迟到批准不触发调用，恢复时重新核验挂载选集。
4. `controls.rs::annotate_model_source` 将已记录版本统一标注为 `Darwin arm64`。启用 Windows 功能时应由已核验安装身份提供平台和架构，复验两架构回读，并验证无制品或摘要不匹配时不宣告 Windows 原生能力。

续查共享工作区时，Windows 固定 ZIP 安装器已有其他适配器接入。Harn 的按架构发现仍只返回待定合约。已提供的 `acp-host-io::spawn_isolated_stdio` 接收可执行文件及参数，返回私有 stdio 和 Job 生命周期，尚未提供 Harn 需要的工作目录及会话宿主代理。Windows 私有 launch profile 仍只允许 GLM，公共四轮仍固定 SSE。当前工作区及本地 `target` 未找到双架构受审 Harn Windows 启动器和补丁引擎。续查沿用已记录的固定发行证据。

## 待回归

### 固定源码原生候选入口（本轮新增，未执行）

`patches/acp-model-source/harn/windows-candidate.json` 固定 v5 的源码、技能补丁与 Rust 1.99.1，`build_windows.py` 提供 x64/ARM64 各自在原生 Windows 标准用户环境生成引擎候选的路径。入口先核对 Python 原生进程架构与指定 Rust host，再验证源码和补丁摘要；归档拒绝路径穿越、ADS、保留设备名、大小写重复和硬链接，跳过上游开发符号链接。构建使用 `cargo_slot` 的共享槽位与 Windows Job，双缓存路径沿用同一槽位；取消无法确认收尾时保留锁及源码目录。生成后核对 PE 架构，保存引擎摘要、固定输入、两份上游许可，并明确 `candidate_only=true`、`managed_launch=false`、两种模型来源均为 false。

此入口落实了“官方 ARM64 资产缺失时从固定源码构建”的替代路径，但本轮按快速执行要求未下载、编译或执行候选。它不生成启动器，不接通中继、不改变安装合约或能力门禁；两架构首个生产断点仍为受审 Windows 启动器与隔离接线，ARM64 仍无已生成并核验的原生引擎。已编写 `scripts/tests/test_harn_windows_candidate.py` 的 5 个测试方法，覆盖归档边界、跳过链接、Rust host、PE 身份及篡改补丁拒绝；均未运行。

统一回归阶段先执行下列准备和定向用例，再继续任务 53 的宿主接线及既有验收轴。`C:\private-build-parent` 需为已存在的规范父目录；实际构建结果保存在新建的所有者私有目录中，不能直接装入生产。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_harn_windows_candidate.py
py -3 patches/acp-model-source/harn/build_windows.py C:\private-build-parent
```

| 验收轴 | x64 | ARM64 |
| --- | --- | --- |
| 生产安装、发现及能力回读 | 候选归档静态核验，生产拒绝探针待跑 | 缺原生制品，生产拒绝探针待跑 |
| 初始化、工作目录、原会话加载与恢复 | 待受审启动器及原生验证 | 待受审启动器及原生验证 |
| 中继选模、真实服务、读写审批和技能延迟加载 | 待私有目录与宿主边界接线 | 待私有目录与宿主边界接线 |
| MCP 续轮与四轮计数、取消和 Job 回收 | 待 Windows stdio 沙箱与夹具 | 待 Windows stdio 沙箱与夹具 |

生产探针检查安装能力、POST 拒绝原因、空的内置启动规格和两种模型来源均标为不支持。预期分别以 `harn_reviewed_windows_launcher_missing` 或 `harn_native_windows_arm64_artifact_missing` 结束，深度验收预期退出 1。x64 可令 `SHIJU_ACP_WINDOWS_HARN_CANDIDATE` 指向本地官方 ZIP 的绝对路径。探针先核验归档大小、摘要及其中唯一的 `harn.exe` 的 PE 架构、摘要，直接读取 ZIP 成员。另已编写 Windows 技能门禁用例，覆盖无选择和显式选择。

```powershell
py -3 scripts/verify_acp_windows.py --agent harn --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_harn_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_harn_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_harn
```

本轮未运行 Cargo、单元测试、打包或实机探针。两架构有效用例、原生通过用例、回环及真实模型轮次均为 0。Windows SSE 终态、取消、进程及目录回收均无实测。
