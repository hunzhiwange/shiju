# Hermes 0.19.0 Windows 回执

任务 35 已阻塞。两架构的首个生产断点在托管安装。当前合约维持 `pending`，网关继续拒绝内置安装、发现与两种选模来源。ARM64 另缺满足固定版本要求的原生终端依赖。

复核共享接线后，`f1695da496` 已提供 stdio 夹具并清除 Windows 回读中的 Darwin 验证信息，`cdbd137ec0` 已支持固定单文件 PE。当前工作区仍缺可交给安装器的完整 Hermes 运行时 ZIP、逐文件锁和本 key 的私有目录接线。单文件 PE 路径只接收一个可执行文件，无法涵盖 Hermes 的 Python、wheel 和补丁布局。

## 2026-12-03 静态续查

虽然网关能力和私有目录构造均已拒绝 Windows Hermes，`drivers/hermes.rs::configure` 本身仍沿用 Unix 配置路径，直接调用可写入含中继凭据的 `config.yaml` 并追加 `--session-model-binding`。现已为 Windows 分离配置入口，在读取模型元数据、解析端点或写入任何启动配置前明确拒绝，错误为 `Hermes session_model requires a reviewed Windows runtime and private state isolation`。

独立用例 `windows_hermes_rejects_bound_launch_before_publishing_relay_credentials` 使用现有 GLM DACL 分配器隔离检验驱动门禁，覆盖合法回环和非法远端端点、环境与参数不变、无配置文件、无新增目录项及释放后的目录回收；同时保留 Hermes 自身目录构造拒绝断言。该用例尚未执行，不构成原生隔离或回收通过证据。

本轮未取得新的运行时或终端制品。当前 PATH Python、在线无锁解析、单文件解释器 PE 或 x64 仿真均不能替代两架构受审独立 ZIP；现有固定输入只覆盖部分直接依赖。仍需完整传递依赖与逐文件摘要锁、ARM64 原生终端 wheel 及其固定构建来源，再接入和验证 Windows 历史 DACL、HOME/缓存与进程隔离。两架构合约继续为 `pending`。

## 固定输入

- Hermes 0.19.0 的 MIT wheel 实读 SHA-256 为 `bd0bac012aee38a60894781f4597dc29ee7bedb3448540249921f10d3bef327f`，与 Darwin 基线相同。入口为 `hermes_cli.main:main`，参数 `acp`。保留 `[acp,cli,mcp]`，其中 `acp` 固定 SDK 0.9.0，`mcp` 固定 SDK 1.26.0。Windows 标记下，Hermes 本体需要 `pywinpty>=2.0.0,<3`，MCP SDK 需要 `pywin32>=310`。合约记录输入文件名、大小、版本和摘要。 [Hermes wheel](https://pypi.org/project/hermes-agent/0.19.0/) · [ACP SDK](https://pypi.org/project/agent-client-protocol/0.9.0/) · [MCP SDK](https://pypi.org/project/mcp/1.26.0/) · [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/hermes.json)
- Python.org 的 3.12.10 嵌入式包是本轮静态对照。读取两份 ZIP 及其中的 `python.exe`，x64 PE machine 为 `0x8664`，ARM64 为 `0xaa64`。发行页面提供签名和 SBOM，平台信任链及制品再分发审查待做。两架构均有 CPython 3.12 的 pywin32 311 wheel。PyPI 的 pywinpty 2.x 发行文件中只有 x64 覆盖 CPython 3.12，本轮固定 x64 的 2.0.15 为候选，ARM64 需由审核过的固定源码构建原生 wheel 并验证 ConPTY，或另行审查上游兼容变更。其余 Windows 专属依赖及传递依赖仍需完整锁定。 [Python 3.12.10](https://www.python.org/downloads/release/python-31210/) · [pywin32 311](https://pypi.org/project/pywin32/311/) · [pywinpty 2.0.15](https://pypi.org/project/pywinpty/2.0.15/)
- Darwin 历史对照中，原受管入口可握手，缺 MCP extra 时 `_MCP_AVAILABLE` 为假，注册在连接前提前返回。补齐同版 SDK 后在原生 stdio 上完成挂载对照。Windows 应在同版私有环境复现正反两组，记录 SDK 缺失、导入失败和服务注册失败各自的首个错误。现有状态补丁 SHA-256 为 `b1dca66d15c693d9154034e76b6f94b1148e8f7986139688438e34e6a7168ce0`，技能和 MCP 补丁摘要记录在各自合约。 [Darwin MCP 证据](../mcp-acceptance/hermes.md) · [受管补丁](../../../../patches/acp-model-source/hermes/patch.json) · [Linux MCP 覆盖](../../../../patches/acp-model-source/hermes/linux-mcp.json)

## 任务 53 接线

1. `managed_runtime/windows.rs::Target` 和 `install.py::install_windows_native` 的通用路径接受已核验的独立 ZIP，要求用固定路径启动 PE，并校验发布目录中的文件集合及摘要。可直接复用此生产入口接收用各架构锁定的 Python、wheel 和补丁构成的独立 ZIP。使用受核验的隔离解释器及固定启动脚本，避免 PATH、用户 site-packages 和临时联网解析。x64 需要完整包，ARM64 还需要原生终端依赖。以标准用户和 MSI 网关复验冷装、取消、重试、幂等、进程架构、签名与摘要篡改拒绝。
2. `model_source/profile.rs::new_for_agent` 的 Windows 私有目录仅开放给 GLM。Hermes 现有 `--session-model-binding` 在进入会话前要求 POSIX 历史校验，现有补丁依赖 UID 和权限位。为已核验的 Hermes 运行时复用 Windows DACL 分配及文件验证，按网关绑定引用单独保护持久 SQLite 历史和 WAL/SHM。由宿主校验所有者、DACL、重解析点和目录边界，传入仅供本会话使用的绝对历史路径。隔离 `HERMES_HOME`、用户 HOME 变量、缓存和临时目录，保留机器管理配置的优先级。复验非法路径和冲突环境拒绝、重载同一会话及并发恢复，回放时使用当前模型中继而不复用旧传输凭据。驱动会在 `acp` 后追加 `--session-model-binding`，而 `windows.rs::verify_identity` 对两种来源使用同一参数列表。共享启动校验需按来源固定参数，单独拒绝 `cli_local` 携带该标志及 `session_model` 缺少该标志。 [状态补丁](../../../../docs/shiju/acp-model-source/evidence/hermes/hermes-agent-0.19.0-session-state.patch)
3. `request.rs` 的受限 Hermes 启动和 `acp-client/src/client/hermes_sandbox.rs` 的文件、进程及网络约束依赖 Darwin，`skill_mounts/mod.rs::validate` 也拒绝 Windows 技能选集。复用 `acp-host-io/src/isolated_stdio/windows.rs` 的 LPAC 启动边界，核验原生读取、私有技能路径及经宿主批准的 MCP 投影；需要另证实回环传输与 LPAC 约束可同时满足。保留已选技能的优先级、正文延迟加载、审批绑定的原调用 ID 和撤权。现有 Linux MCP 覆盖仅限 Linux，会话或服务作用域变化时要求重启进程。Windows 应先验证同进程同作用域恢复并对变更后的选集复验撤除，沿用作用域失效后拒绝旧调用、必要时更换进程的约束。公共 `Context.coexistence(transport="stdio")` 已可复用，待供 Hermes 原生挂载与撤除对照使用。Hermes 技能配置现在拒绝在 Windows 上用大小写变体覆盖保留的 `SHIJU_HERMES_SKILL_ROOT`，用例检查拒绝后调用方环境不变。 `hermes_access.rs` 当前负责编辑模式同步和活动轮取消，复验它与终端审批及 Job 回收的组合。 [Darwin 技能与权限证据](../skill-coexistence/hermes.md)
4. `controls.rs::annotate_model_source` 已省略 Windows 的历史验证字段。待逐架构记录真实模型请求后，使用已核验运行时的实际版本、平台和架构回读，分别记录 `cli_local`、`session_model` 及对应模型请求。撤除前后按实际恢复的原生会话 ID 核对目录、工具列表、不同工具结果的调用 ID、拒绝或撤权后下游调用数。完成网关重启、SSE 重连、取消、超时、崩溃及回收取证。

## 待统一执行

可选的 `SHIJU_ACP_WINDOWS_HERMES_INPUTS` 指向存放本架构合约输入的绝对目录。探针核对输入摘要与解释器 PE 架构、安装菜单的不可用原因、安装拒绝、启动规格、发现、两种模型来源的拒绝及历史验证字段缺省，最后预期报告 `hermes_reviewed_windows_runtime_unavailable` 并退出 1。缺输入时可省略目录变量，直接核对生产门禁。

```powershell
py -3 scripts/verify_acp_windows.py --agent hermes --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_hermes_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_hermes_
```

本轮未运行 Cargo、单元测试、打包或实机探针。两架构的原生、回环和真实模型有效用例均为 0。待受审运行时和隔离接线后，补齐安装与恢复、MCP 挂载和撤除、终态、实际退出码及进程和私有目录回收的原生记录。
