# Pi Windows 回执

任务 48 已阻塞。已固定 pi-acp 0.0.22、Pi 0.73.1 和 Windows 原生 Node 22.22.3 候选。生产安装、发现和两种模型来源仍关闭。 [双架构候选合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/pi.json)

## 来料与原版对照

| 来料 | 固定入口 | 静态核对 |
| --- | --- | --- |
| pi-acp 0.0.22 | `dist/index.js` | MIT，61,671 字节归档。npm SRI、归档及入口 SHA-256 已核对 |
| Pi 0.73.1 | `dist/cli.js` | MIT，4,563,911 字节归档。npm SRI、归档及入口 SHA-256 已核对 |
| Node 22.22.3 x64 | `win-x64/node.exe` | 86,969,160 字节，官方 SHA-256 一致，PE 机器类型 `0x8664` |
| Node 22.22.3 ARM64 | `win-arm64/node.exe` | 77,090,120 字节，官方 SHA-256 一致，PE 机器类型 `0xaa64` |

Node 核对使用官方分发镜像和发行页摘要，Authenticode 信任链留待原生复验。两个 npm 包是独立 JavaScript 入口。核对过的上游适配器源码锁固定了 Windows 架构的 esbuild 与 Rollup 构建包。Pi 引擎包声明了 Photon 和可选的 Clipboard 依赖。运行时依赖树、原生模块及其架构仍需分别落锁及查验。 [Node 发行和摘要](https://nodejs.org/en/blog/release/v22.22.3) · [适配器原包](https://registry.npmjs.org/pi-acp/-/pi-acp-0.0.22.tgz) · [引擎原包](https://registry.npmjs.org/@mariozechner/pi-coding-agent/-/pi-coding-agent-0.73.1.tgz) · [适配器源码锁](https://github.com/svkozak/pi-acp/blob/8be5f22769f71d759aa48d798416c56e8be101ef/package-lock.json)

固定版适配器将 `PI_ACP_PI_COMMAND` 指定的命令或默认 `pi` 直接传给 Node `spawn`，参数从 `--mode rpc --no-themes` 开始。它在 ACP 会话对象保存 `mcpServers`，原版 RPC 启动没有消费它。原版与受管版均需在 Windows 复验。历史 Darwin 对照验证了同版本的原版缺口，以及补丁在选中技能、原生读取、逐次审批、同 ID 续轮、取消及恢复上的行为。 [固定 RPC 源码](https://github.com/svkozak/pi-acp/blob/8be5f22769f71d759aa48d798416c56e8be101ef/src/pi-rpc/process.ts) · [Darwin MCP 回执](../mcp-acceptance/pi.md) · [Darwin 技能回执](../skill-coexistence/pi.md)

## 任务 53 共享接线

1. **首个断点在受管安装与身份验证。** `NativeArtifact::validate` 要求独立 PE 入口。共享层现已支持固定 ZIP 和单文件 PE，单文件 PE 分支只接收一个 EXE；两种分支的路径检查仍拒绝 npm scope 的 `@`，`verify_native` 返回固定参数，缺少绑定安装根内脚本路径的方式。Pi 需要按架构固定 Node 和完整 npm 依赖树，在网关私有暂存目录成套校验原包、适配器源码锁、构建输出、引擎、MCP 扩展与其宿主助手。可复用固定 ZIP 安装路径，新增仅对受审合约生效的相对脚本字段，在发现时解析为已验证目录内的绝对路径，并把 Node、脚本、安装根及启动参数一并核验。引擎由同一受审 Node 加载已验证的 `dist/cli.js`，ACP 启动、RPC 和登录均需对齐入口与状态。避免 PATH、npm 包装器、命令解释器及未锁依赖参与。先验冷装、取消/重试、幂等、网关重启发现、单文件篡改及架构不符，再打开相应能力。 [合约校验](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [生产安装器](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)
2. **私有路径与身份。** Pi 驱动已用共用 DACL 校验持久会话目录及每次启动的私有配置目录。Windows 发布前持有目录守卫、验证临时文件权限并拒绝替换既有配置。共享 `AcpLaunchProfile::new_for_agent` 的 Windows 构造仅允许 GLM。接入时对已验证的 Pi 入口复用私有启动目录。Pi 驱动的当前制品校验把 `command` 当作适配器脚本且要求空参数，需将 Windows 分支接到同一已验证的 Node 加绝对脚本合约，再从该安装根验证并定位引擎。将受管 Pi 的 `PI_CODING_AGENT_DIR`、`PI_ACP_STATE_DIR`、`HOME` / `USERPROFILE` 以及使用到的 XDG 目录绑定到私有路径。禁止启动时回退到系统或供应商用户配置。核对同会话历史、租户隔离和进程退出后的清理。 [Pi 选模驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/pi.rs) · [共享启动配置](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)
3. **受限工具与 MCP。** 共享技能入口在 Windows 提前拒绝。Pi 技能接线也检查 Windows 环境变量的大小写别名，避免与宿主的技能根发生覆盖。Pi 读取审批入口和补丁的 MCP 注册门禁只覆盖 Darwin，Seatbelt 和当前 stdio 助手都依赖 macOS。复用宿主的离线 `spawn_isolated_stdio` 与 Job 生命周期运行经允许的 MCP，在 ACP 逐次批准后才执行原始调用。离线入口不提供 RPC 引擎所需的模型网络或文件权限。RPC 需单独取得受审的项目与技能只读、私有状态可写及仅模型通路，由宿主控制访问。将 relay 凭据限制在所需进程，MCP、扩展的外部子进程和终端使用显式无凭据环境。必须实际验证越界路径及 junction、越权子进程、秘密泄漏和取消后回收，再将受限 Pi 入口接到共享 ACL、启动权限与技能门禁。 [Windows 隔离入口](../../../../crates/libs/acp-host-io/src/isolated_stdio/windows.rs) · [Pi 补丁](../../../../patches/acp-model-source/pi/pi-acp-0.0.22-state-dir.patch) · [共享技能门禁](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [Pi 技能入口](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/pi.rs)

## 统一回归

### 2026-12-03 接续实施

重新检查当前共享实现后，首个实施断点仍在 `windows.rs` 的 `NativeArtifact`：固定参数不能绑定安装根内的脚本，`engine` 仍要求 PE，路径仍拒绝 npm scope 的 `@`。已评估现有单文件 PE 与 standalone ZIP 两条路径；前者不能承载依赖树，后者缺少 Node 加受审脚本及脚本引擎的绑定。没有可替代的受审 Pi Windows 成套制品，因此继续保留双架构 `pending` 和生产拒绝。

本次在 Pi 独占驱动中补齐 Windows 的 11 个供应商目录变量：APPDATA、LOCALAPPDATA、XDG 配置/数据/状态/缓存/运行目录及搜索目录、TEMP/TMP。目录在每次启动的 `native` 下创建，持有父目录守卫并逐一执行私有 DACL 校验；拒绝已有不安全目录，复用合法目录时保留内容。配置中的这些路径（含大小写别名和 XDG 前缀）在创建状态、写入凭据前拒绝。非 Windows 行为保持原样。

新增 4 个独立 `windows_pi_` 用例，覆盖变量别名、Unicode 私有目录与重复使用、继承权限目录及相对路径拒绝、模型来源继续关闭。只完成修改文件格式化及差异检查，未运行 Cargo、单元测试、打包或实机验收。

共享 `AcpLaunchProfile::overlay_environment` 明确禁止 HOME/USERPROFILE 覆盖，`new_for_agent` 仍只允许 GLM。因此本次没有绕开共享安全边界；HOME/USERPROFILE 私有绑定、Node/脚本/引擎合约和受限工具隔离仍为任务 53 的实施依赖，不能将本卡改为待回归或删除。恢复实施需共享层提供以上受审入口与权限接口；原生回归还需两个架构的授权 Windows 主机和相应成套制品。扩展外部子进程无凭据环境尚未实现，不能将新增目录用例视为秘密隔离验收。

两种 Windows 11 原生标准用户环境分别运行。可选环境变量 `SHIJU_ACP_WINDOWS_PI_INPUTS` 可指向含 `node.exe` 和两个原版 npm 归档的绝对目录。探针校验原包元数据和脚本摘要，记录 Node 摘要和架构，并验证当前网关安装、发现、`cli_local` 与 `session_model` 的明确拒绝以及版本与平台证据字段为空。门禁符合当前预期时，深度验收仍返回 `pi_windows_node_entry_and_engine_not_bound`。 [Windows 探针](../../../../scripts/acp_windows/pi.py) · [探针单测](../../../../scripts/tests/test_pi_windows_probe.py) · [DACL 单测](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/pi_windows_tests.rs)

```powershell
py -3 scripts/verify_acp_windows.py --agent pi --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_pi_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_pi_
```

共享接线后用同版本原版和受管版做正反对照。记录实际安装入口、两个进程架构、`initialize` 协商、模型源、首个模型响应、流终态、超时及崩溃。单次挂载回合同时证明活动原生读取和 MCP 结果各自以原调用 ID 进入模型续轮。拒绝、等待审批时取消、未授权发现及撤除均检查下游零执行，另检查未授权扩展未加载、同名技能优先级、旧会话加载时换选集及 XDG/HOME 私有化。根据真实协商验证 `load` / `resume`、同 ID 恢复、网关重启和 SSE 重连。用具备授权的供应商账号补登录/退出/失效/重登，并分别记录回环与真实服务用例数。归档脱敏关联 ID、终态、退出码、Job 中残留进程数及私有文件清理。

本轮只做静态制品核对、Pi 驱动修改和测试编写。Cargo、单元测试、打包和实机验收均未运行。x64 与 ARM64 的原生有效用例数均为 0，原生鉴权、会话终态、MCP 同 ID 续轮、取消、签名信任链及回收证据待统一验证。
