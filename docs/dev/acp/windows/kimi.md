# Kimi Code CLI 2.5.0 Windows 回执

已接入 Kimi 2.5.0 的 Windows x64 和 ARM64 固定安装及发现。共享单文件 PE 安装器按架构固定原版 EXE，安装后公开绝对路径和 `acp` 参数。任务 44 的内置模型启动仍受阻，`cli_local` 和 `session_model` 均关闭。 [Kimi Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/kimi.json)

| 原生架构 | 下载名 | EXE 字节数 | Zstandard 字节数 | PE 机器类型 |
| --- | --- | ---: | ---: | --- |
| x64 | `kimi-code-win32-x64.exe` | 154056480 | 36597785 | `0x8664` |
| ARM64 | `kimi-code-win32-arm64.exe` | 142626080 | 33944264 | `0xaa64` |

Zstandard 对照摘要为 x64 `f4bb3d749fd7f1efbdeaf53972322ddd69c1ff1f3afb6a335469e600c2a266b7`、ARM64 `f58532144093a313abd6bbd311b81a069db4c010add87394bd26c999e5085219`。生产合约使用直发 EXE。

- 从 Moonshot 的 2.5.0 清单下载两种架构的 EXE 和 Zstandard 归档。四项 SHA-256 均与官方清单一致，解压后的 PE 和直发 EXE 摘要一致。两个 PE 均含证书表，签署人、时间戳和 Authenticode 信任链待在 Windows 核验。源码以 MIT 许可发布，参考提交 `41c341434ae24e45bfe0f2232ec11b80531ac717`。供应商代码无本卡补丁。 [发行清单](https://code.kimi.com/kimi-code/binaries/2.5.0/manifest.json) · [固定源码与许可](https://github.com/MoonshotAI/kimi-code/tree/41c341434ae24e45bfe0f2232ec11b80531ac717)
- Darwin ARM64 原生参考 SHA-256 为 `d4dd02d40f18f3a784699fc37ae0c55d676a4704c37a3b91ab96541b0db673a1`。同版的历史 stdio MCP 验收记录了会话模型因整数限额被写成 TOML 子表而鉴权失败的对照。当前驱动以 `u64` 写两个限额，固定 `default_model = "session-selected"`，凭据字段只持久化环境变量名。 [历史验收](../mcp-acceptance/kimi.md) · [模型驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kimi.rs)
- 固定源码的 ACP 入口声明终端设备码登录 `acp --login`，登录子进程通过 `KIMI_CODE_HOME` 对齐状态目录。供应商文档还要求 Windows 工具链使用 Git Bash。Linux 回执中的宿主订阅设备码流程已撤回。Windows 原版登录、退出/重登、失效与订阅选择均待实测。 [固定 ACP 入口](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/apps/kimi-code/src/cli/sub/acp.ts) · [官方安装说明](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/README.md) · [Linux 回执](../mcp-acceptance/linux/kimi.md)

## 任务 53 共享接线

1. **安装已接线，原版模型启动待接线。** 共享 `cdbd137ec0` 支持 `archive_format: pe`。Kimi 合约固定 EXE URL、长度和摘要，复用私有暂存、PE 架构、完整目录和原子发布校验。最终入口是安装目录中的 `kimi.exe acp`。完整目录校验拒绝供应商的 `.staging` 更新目录。网关内置子进程仍由 `AcpClient::spawn_child_at` 根据所选模型来源进行验证。开放原版 `cli_local` 前，需在受审启动和 `acp --login` 子进程入口绑定同一绝对 EXE，固定 `KIMI_CODE_NO_AUTO_UPDATE`，确认非交互网关下 Git Bash 的路径、架构和现行权限策略。取消/重试、重启发现及 MSI 派生网关仍需回归。 [Windows 路由](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [启动校验](../../../../crates/libs/acp-client/src/client/process.rs) · [更新开关](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/apps/kimi-code/src/cli/update/preflight.ts)
2. **受管配置、挂载与子进程隔离。** `AcpLaunchProfile::new_for_agent` 的 Windows DACL 分支只接入 GLM，技能入口只认 Darwin ARM64 摘要，共享技能校验也在 Windows 提前拒绝。Kimi 私有目录及 TOML 读写已补 Windows DACL 路径（见下文），尚未获原生验证。保留整数、模型选定和权限同步约束，隔离绑定和会话的历史目录。技能根仅在已核验的 Windows 入口和会话私有配置上生效。Linux 候选补丁显式限定 Linux，其子进程环境剥离与终端前移不能作为 Windows 证据。Windows 在打开受管模型前需证明 relay token 和启动引用不会进入 MCP、终端或本地降级子进程，缺宿主能力时明确拒绝。 [启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [技能门禁](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [Kimi 技能入口](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/kimi.rs) · [Linux 补丁](../../../../patches/acp-model-source/kimi/linux-managed-process.patch)
3. **协议与权限复验。** 当前 `kimi_access.rs` 按供应商公告的模式处理授权，并在模式切换改变模型或思考配置时拒绝提示。使用两种原生标准用户环境验证 `initialize`、新建、流式提示、取消/恢复、原会话 ID、网关重启和 Job 清理。回环模型检查私有 TOML 读回、整数及实际请求模型 ID，分别检查认证失败与无静默回退。补齐官方只读工具和 stdio MCP 的同调用 ID 续轮、撤除和拒绝后零执行，按协商验证 HTTP/SSE 和技能优先级，另以获授权账号验证真实模型。 [权限同步](../../../../crates/libs/acp-client/src/client/kimi_access.rs) · [固定版协议文档](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/docs/en/reference/kimi-acp.md)

## 快速模式交付

生产探针检查冷装、发现、幂等、篡改拒绝和恢复，然后核对两个模型来源及已验证平台元数据门禁。独立原版诊断在私有 `KIMI_CODE_HOME` 中确认 `--version`、原生进程架构和 ACP 握手，关闭自更新及遥测。网关诊断的 `authentication_required` 表示握手声明了鉴权方式，实际登录与模型鉴权仍需分开验证。通过这些断言后，深度验收仍以 `kimi_windows_model_launch_unavailable` 结束。可选的 `SHIJU_ACP_WINDOWS_KIMI_EXE` 接收当前架构的本地原版 EXE 绝对路径，附加大小、摘要和 PE 身份对照。 [探针](../../../../scripts/acp_windows/kimi.py) · [单元测试](../../../../scripts/tests/test_kimi_windows_probe.py)

递交共享接线后的安装合约、探针及单元测试。两个架构的原生回环和真实服务用例均执行 0 项。正式网关终态、服务鉴权、会话、工具与回收证据待补。Cargo、单元测试、打包和实机验收均未运行。

```powershell
py -3 scripts/verify_acp_windows.py --agent kimi --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_kimi_windows_probe.py
```

## 2026-12-03 接续实施：私有状态与配置

Kimi 驱动的 `private_directory` 在 Windows 复用 `create_or_verify`，不修复或放宽已有目录权限。TOML 读取和原子替换期间持有 `DirectoryGuard`，固定目录及祖先；现有配置用 `open_credential_file` 校验当前用户 DACL、普通文件、重解析点和单链接条件。临时配置在写入前、发布后均校验文件权限。技能目录追加沿用同一读写边界，不改变固定模型、整数限额和凭据环境变量名。

新增 [独立 Windows 测试](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kimi_windows_tests.rs) 共 7 项，覆盖中文目录及历史复用、继承目录拒绝、私有配置替换与技能冲突、硬链接拒绝、目录冒充配置、模型来源持续关闭、junction 拒绝及目标不变。测试只直接调用私有状态和配置边界，不绕过产品启动门禁。

实施仍阻塞：生产启动先被 Windows 合约的两个来源关闭拦截，继续受 `new_for_agent` 的 GLM 白名单约束。已尝试可行替代是先复用共享 DACL 边界补本 key 的独占代码；原版 PE 安装与诊断继续保留，Linux 补丁不移植为 Windows 支持声明。任务 53 仍需提供绑定固定 EXE 的启动/登录入口、受管启动白名单接线及不泄漏 relay token/启动引用的 Windows 子进程隔离，随后才能审查技能入口和开放能力。当前没有这条隔离实现及双架构 Windows 原生回执，不能以配置读写补齐代替完整接入。

本轮依快速执行要求未运行 Cargo、单元测试、打包或实机验收；以上 7 项仅已编写，实际执行 0 项。统一回归需在两个 Windows 原生架构运行：

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_kimi_
```
