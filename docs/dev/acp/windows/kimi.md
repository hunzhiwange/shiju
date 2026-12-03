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

1. **安装与用户发起的固定登录入口已接线，原版模型启动待接线。** 共享 `cdbd137ec0` 支持 `archive_format: pe`。Kimi 合约固定 EXE URL、长度和摘要，复用私有暂存、PE 架构、完整目录和原子发布校验。最终入口是安装目录中的 `kimi.exe acp`。完整目录校验拒绝供应商的 `.staging` 更新目录。网关内置子进程仍由 `AcpClient::spawn_child_at` 根据所选模型来源进行验证。下文新增的专属认证路由已绑定固定 EXE、精确登录参数、禁用更新环境和 Bash 摘要；登录结果尚未经过原生回归，模型启动和工具权限仍需补齐。取消/重试、重启发现及 MSI 派生网关仍需回归。 [Windows 路由](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [启动校验](../../../../crates/libs/acp-client/src/client/process.rs) · [更新开关](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/apps/kimi-code/src/cli/update/preflight.ts)
2. **受管配置、挂载与子进程隔离。** 任务 53 的 `9b8214f5a` 已让 `AcpLaunchProfile::new_for_agent` 的 Windows DACL 分支接入 Kimi，并持有状态根句柄、拒绝外部环境覆写；技能入口仍只认 Darwin ARM64 摘要，共享技能校验也在 Windows 提前拒绝。Kimi 私有目录及 TOML 读写已补 Windows DACL 路径（见下文），尚未获原生验证。保留整数、模型选定和权限同步约束，隔离绑定和会话的历史目录。技能根仅在已核验的 Windows 入口和会话私有配置上生效。Linux 候选补丁显式限定 Linux，其子进程环境剥离与终端前移不能作为 Windows 证据。Windows 在打开受管模型前需证明 relay token 和启动引用不会进入 MCP、终端或本地降级子进程，缺宿主能力时明确拒绝。 [启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [技能门禁](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [Kimi 技能入口](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/kimi.rs) · [Linux 补丁](../../../../patches/acp-model-source/kimi/linux-managed-process.patch)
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

当时的实施断点包括 `new_for_agent` 的 GLM 白名单；任务 53 的 `9b8214f5a` 已解除该白名单限制。生产启动仍先被 Windows 合约的两个来源关闭拦截。原版 PE 安装与诊断继续保留，Linux 补丁不移植为 Windows 支持声明。任务 53 仍需提供固定 EXE 的登录执行入口及不泄漏 relay token/启动引用的 Windows 子进程隔离，随后才能审查技能入口和开放能力。当前没有这条隔离实现及双架构 Windows 原生回执，不能以配置读写补齐代替完整接入。

本轮依快速执行要求未运行 Cargo、单元测试、打包或实机验收；以上 7 项仅已编写，实际执行 0 项。统一回归需在两个 Windows 原生架构运行：

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_kimi_
```

## 任务 53 后复核：固定入口、登录与 Git Bash

实际受管调用链为 `prepare_profile` → Windows 制品/来源检查 → `new_for_agent("kimi")` → `bind_state_root` → `kimi::configure`，进程启动另经 `spawn_child_at` 的来源校验并使用返回的绝对 EXE。本次在 Kimi 驱动写状态前补 `verify_windows_acp_installation`：即使直接调用驱动，也必须使用已安装、摘要/PE/架构/参数均符合合约的固定入口。安装身份校验不开放任何来源。新增 3 项 Rust 用例覆盖 PATH 名称/外部 EXE 拒绝、登录/更新参数不能进入受管配置、任务 53 的 Shell/更新/环境覆写门禁。

固定源码中，首类终端认证在现有 `<EXE> acp` 参数后追加 `--login`；旧 `_meta.terminal-auth` 则使用供应商提供的 `command` 和 `['login']`。前者的环境只由 ACP CLI 转发 `KIMI_CODE_HOME`，后者命令来自 `process.argv[1]`，不能据此认定独立 Bun PE 下仍为已核验 EXE。宿主当前 `auth.rs` 只选择凭据并发送 `authenticate`，没有终端认证执行路径，因此不能声称原生登录身份已接通。后续共享执行器必须忽略远端任意 command、复用固定 EXE、核对登录参数、状态目录及禁用更新环境，并仅在用户明确触发登录时运行。 [固定 ACP 入口](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/apps/kimi-code/src/cli/sub/acp.ts) · [终端认证声明](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/packages/acp-server/src/auth-methods.ts) · [当前宿主认证](../../../../crates/libs/acp-client/src/client/auth.rs)

供应商通过 `KIMI_SHELL_PATH` 优先选择 Bash，否则会扫描 PATH 上的 `git.exe`，甚至运行 `git --exec-path`。原版探针现要求操作者预先把官方 Git Bash 的绝对路径放在这个既有变量中；它在启动前拒绝路径重定向、非 `bash.exe` 或异构 PE，记录所选映像摘要，再把同一路径、自有 Home、`KIMI_CODE_NO_AUTO_UPDATE=1` 和禁用遥测同时用于版本进程与 ACP 诊断。新增 3 项 Python 用例覆盖相对/异构路径、祖先重定向、缺失时禁止 PATH 回退，并扩展既有正例核对继承的更新/Home 值被覆盖。这只是诊断映像身份边界，未核验 Git 发行签名、Bash 实际子进程架构或生产工具权限，也未代用户登录。 [供应商 Shell 选择](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/packages/agent-core-v2/src/_base/execEnv/environmentProbe.ts)

更新后的探针在缺少显式 Bash 时以 `kimi_git_bash_identity_unavailable` 结束；补齐后仍保留 `kimi_windows_model_launch_unavailable` 深度验收终态。首个产品断点仍为来源关闭，首个待实现宿主能力为固定终端登录执行及原生子进程令牌隔离；不再以 GLM 白名单为阻塞理由。新增用例均未执行，Cargo、测试、打包及实机验收继续留待统一回归。

## 用户发起的 Windows 原生登录：生产路由与客户端

本轮已实现固定终端登录执行，不再把该实现缺口交给任务 53。Windows 网关现在挂载以下管理认证路由，且通过 `provider_user` 将请求用户与网关凭据绑定后进入 Kimi 专属处理器：

| 用户操作 | 路由（均带 `host_id=<实际本机 ID>`） | 请求 / 结果 |
| --- | --- | --- |
| 明确发起登录 | `POST /v1/agent-apps/auth/kimi/windows-terminal` | 仅 `{ "region": "global" }` 或 `mainland-cn`；返回 201 和短期终端 ID |
| 显示设备码/链接 | `GET /v1/agent-apps/auth/kimi/windows-terminal/{id}` | 发起用户、租户、主机必须全部匹配；返回有界终端输出及进程状态 |
| 取消 | `DELETE /v1/agent-apps/auth/kimi/windows-terminal/{id}` | 202 表示已请求回收；继续查询至终态 |

`GatewayAppAuthClient` 提供 `kimi_windows_login_start/read/cancel`，使用既有网关凭据、租户和用户上下文；请求路径校验与错误处理不记录设备码或输出。共享 DTO 的 Debug 也不显示终端 ID/内容。这里单独保留已认证用户上下文，避免旧应用账号路由的公司级 tenant middleware 重置用户 ID。未更改既有账号登录方式或两种 ACP 模型来源广告。

网关操作者需预先安装合约中的 Kimi 2.5.0，独立核验当前架构官方 Git for Windows 的 `bash.exe`，并在**启动网关的宿主环境**中设置 `KIMI_SHELL_PATH` 为其绝对路径、`SHIJU_KIMI_GIT_BASH_SHA256` 为核验的 SHA-256。这两项不从 HTTP 请求、供应商 terminal-auth 公告或模型配置接收。缺少/不匹配时拒绝启动；这里只固定 Bash 映像及 PE 架构，不宣称完整 Git DLL 依赖或工具权限已通过原生验收。

生产执行器在持有目录与 EXE 只读共享句柄时回查安装合约，拒绝重解析点和更换中的映像。仅生成 `固定 kimi.exe acp --login --region <枚举值>`，不执行公告里的任意 command。子进程先 `env_clear`，仅加入系统运行路径、私有用户目录、固定 Bash 和禁用自更新/遥测环境；不加入 relay token、启动引用、代理、BASH_ENV 或 Node 注入项，也不接收或代填用户认证输入。供应商 CLI 自行展示设备码并等待用户浏览器授权。 [固定登录流程源码](https://github.com/MoonshotAI/kimi-code/blob/41c341434ae24e45bfe0f2232ec11b80531ac717/apps/kimi-code/src/cli/sub/login-flow.ts)

状态位于授权宿主的 credential root 下 `kimi-acp-login/<租户+用户+主机+区域摘要>/kimi`，全部目录使用当前用户私有 DACL；独占锁阻止跨网关并发写同一登录状态。认证凭据由原生 CLI 保存在该私有状态中，不写默认用户的原生配置或自动发布账号目录。该路径供后续受审原版会话接线使用；当前来源仍关闭。

执行复用现有 `WindowsJob` 的挂起创建、入 Job、恢复和有界进程树回收，不修改任务 53 的隔离文件。设备码、链接和输出只存在所属登录会话的内存，最大 16 KiB，最多运行十分钟；取消立即屏蔽并清空输出，退出/失败/超时在回收前清空，后到输出不能重新写回。回收完成才公布终态；清理失败单独标记 `cleanup_failed`。仅无挑战内容的终态元数据可保留一分钟。响应沿用 `no-store`，不向日志、遥测、SSE 历史或磁盘终端记录发布输出。

新增 17 项独立测试（网关状态/输入 6、命令/映像/输出/真实 Job 生命周期 8、客户端线协议 2、宿主用户认证接线 1），均仅编写、执行 0 项。原生成功登录、账号复用、完整 Git 依赖身份及任务 53 的模型子进程令牌隔离仍无回执；卡保持已阻塞，技能和两种模型来源继续关闭。本轮只格式化新增文件，未运行 Cargo、单元测试、打包或实机。Cargo.lock 仅追加已存在工作区包的两条依赖边，不解析新包版本。

统一回归的定向命令（Windows 原生，先按槽位规范串行执行）：

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p gateway-agent-apps --lib windows_kimi_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p gateway-app-auth --lib kimi_windows_login_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-agent --lib windows_kimi_login_route_
```
