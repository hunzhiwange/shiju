# Kimi Code CLI 2.5.0 Windows 回执

任务 44 已阻塞。官方 x64 和 ARM64 单文件 EXE 及 Zstandard 归档已固定。当前共享受管安装器只接受 ZIP。内置安装、发现和两个模型来源仍受门禁控制。 [Kimi Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/kimi.json)

| 原生架构 | 入口 | EXE 字节数 | Zstandard 字节数 | PE 机器类型 |
| --- | --- | ---: | ---: | --- |
| x64 | `kimi-code-win32-x64.exe acp` | 154056480 | 36597785 | `0x8664` |
| ARM64 | `kimi-code-win32-arm64.exe acp` | 142626080 | 33944264 | `0xaa64` |

- 从 Moonshot 的 2.5.0 清单下载两种架构的 EXE 和 Zstandard 归档。四项 SHA-256 均与官方清单一致，解压后的 PE 和直发 EXE 摘要一致。两个 PE 均含证书表，签署人、时间戳和 Authenticode 信任链待在 Windows 核验。源码以 MIT 许可发布，参考提交 `41c341434ae24e45bfe0f2232ec11b80531ac717`。供应商代码无本卡补丁。 [发行清单](https://code.kimi.com/kimi-code/binaries/2.5.0/manifest.json) · [固定源码与许可](https://github.com/MoonshotAI/kimi-code/tree/41c341434ae24e45bfe0f2232ec11b80531ac717)
- Darwin ARM64 原生参考 SHA-256 为 `d4dd02d40f18f3a784699fc37ae0c55d676a4704c37a3b91ab96541b0db673a1`。同版的历史 stdio MCP 验收记录了会话模型因整数限额被写成 TOML 子表而鉴权失败的对照。当前驱动以 `u64` 写两个限额，固定 `default_model = "session-selected"`，凭据字段只持久化环境变量名。 [历史验收](../mcp-acceptance/kimi.md) · [模型驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kimi.rs)
- 固定源码的 ACP 入口声明终端设备码登录 `acp --login`，登录子进程通过 `KIMI_CODE_HOME` 对齐状态目录。供应商文档还要求 Windows 工具链使用 Git Bash。Linux 回执中的宿主订阅设备码流程已撤回。Windows 原版登录、退出/重登、失效与订阅选择均待实测。 [固定 ACP 入口](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/apps/kimi-code/src/cli/sub/acp.ts) · [官方安装说明](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/README.md) · [Linux 回执](../mcp-acceptance/linux/kimi.md)

## 任务 53 共享接线

1. **首个断点是生产安装。** `windows.rs` 的受审分支将内置合约交给 `install.py::install_windows_native`，后者无条件将下载内容交给 `zipfile.ZipFile`。为显式的受审单文件 PE 格式复用 HTTPS 下载安装链，固定原始 EXE URL、大小、摘要及架构。将唯一成员按合约写入私有暂存目录，经已有 Rust 文件树、PE 和绝对路径/参数校验后原子发布。沿用完整目录校验拒绝 `.staging` 和额外成员，启动及登录子进程锁定同一安装身份，在网关启动边界固定禁止供应商自动更新的环境变量。核对默认入口严格为已验 EXE 加 `acp`，检查冷装、取消/重试、重启发现、篡改和错误架构，以及非交互网关下 Git Bash 的绝对路径与架构。原版 `cli_local` 能力由实际授权及运行行为决定。 [Windows 路由](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [安装器](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py) · [更新开关](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/apps/kimi-code/src/cli/update/preflight.ts)
2. **受管配置、挂载与子进程隔离。** `AcpLaunchProfile::new_for_agent` 的 Windows DACL 分支只接入 GLM，Kimi 的 `private_directory` 仅支持 Unix，技能入口只认 Darwin ARM64 摘要，共享技能校验也在 Windows 提前拒绝。由网关复用 Windows 私有目录与凭证文件校验，在验证过的根下创建和复查所有者、DACL、重解析点及配置原子替换。保留整数、模型选定和权限同步约束，隔离绑定和会话的历史目录。技能根仅在已核验的 Windows 入口和会话私有配置上生效。Linux 候选补丁显式限定 Linux，其子进程环境剥离与终端前移不能作为 Windows 证据。Windows 在打开受管模型前需证明 relay token 和启动引用不会进入 MCP、终端或本地降级子进程，缺宿主能力时明确拒绝。 [启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [技能门禁](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [Kimi 技能入口](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/kimi.rs) · [Linux 补丁](../../../../patches/acp-model-source/kimi/linux-managed-process.patch)
3. **协议与权限复验。** 当前 `kimi_access.rs` 按供应商公告的模式处理授权，并在模式切换改变模型或思考配置时拒绝提示。使用两种原生标准用户环境验证 `initialize`、新建、流式提示、取消/恢复、原会话 ID、网关重启和 Job 清理。回环模型检查私有 TOML 读回、整数及实际请求模型 ID，分别检查认证失败与无静默回退。补齐官方只读工具和 stdio MCP 的同调用 ID 续轮、撤除和拒绝后零执行，按协商验证 HTTP/SSE 和技能优先级，另以获授权账号验证真实模型。 [权限同步](../../../../crates/libs/acp-client/src/client/kimi_access.rs) · [固定版协议文档](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/docs/en/reference/kimi-acp.md)

## 快速模式交付

探针检查两种模型源及安装、发现门禁，当前门禁符合预期时仍以 `kimi_windows_raw_exe_installer_unavailable` 结束。可用 `SHIJU_ACP_WINDOWS_KIMI_EXE` 指向当前架构的本地原版 EXE，使探针附带文件大小、摘要和 PE 身份核对。探针不执行该文件。 [探针](../../../../scripts/acp_windows/kimi.py) · [单元测试](../../../../scripts/tests/test_kimi_windows_probe.py)

本轮只做静态制品核对及测试编写。两种架构的原生用例执行数均为 0，正式网关终态、服务鉴权、会话、工具与回收证据待补。Cargo、单元测试、打包和实机验收均未运行。

```powershell
py -3 scripts/verify_acp_windows.py --agent kimi --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_kimi_windows_probe.py
```
