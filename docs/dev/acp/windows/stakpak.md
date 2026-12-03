# Stakpak 0.3.88 Windows 回执

| 原生架构 | 受管安装 | 网关启动与模型来源 | 本轮执行 |
| --- | --- | --- | --- |
| x64 | 接入官方 ZIP，入口 `stakpak.exe acp` | `cli_local`、`session_model` 均关闭，待接通受控启动 | 0 项 |
| ARM64 | 固定发行缺原生 Windows ARM64 制品，合约为 `pending` | 两种模型来源均关闭 | 0 项 |

## 固定制品与源码

- `v0.3.88` 解析到 `d3eba6f502a79b993b826ef3ab4065eec9e38dfa`，固定源码为 Apache-2.0。发行列表只有 Windows x64 ZIP，另有 Darwin 和 Linux 各自的双架构归档。Darwin arm64 归档摘要为 `9c18808f7a3352a5ca2cbb9f123f2b2fafda03a5abef446c20065bb6ec629d1f`，历史受管 v4 据固定源码和补丁构建。 [固定发行](https://github.com/stakpak/agent/releases/tag/v0.3.88) · [发行资产](https://api.github.com/repos/stakpak/agent/releases/tags/v0.3.88) · [许可](https://github.com/stakpak/agent/blob/v0.3.88/LICENSE) · [Darwin 对照](../skill-coexistence/stakpak.md)
- 下载 x64 ZIP，实读 SHA-256 `67e610b0c8539982fe5dbd8d795abaf6cfc1b70f7b560880f0eddabe41d0490a`，与发行 API 摘要一致。ZIP 仅含 `stakpak.exe`，SHA-256 为 `84962b28a1959ab1d6529046ab75f07f7553e2f7aa7fe68ef8377d7604dda5de`。PE32+ 机器类型为 `0x8664`，证书目录为空，导入表包含 `VCRUNTIME140.dll` 和 UCRT。共享 Windows 安装器验证 HTTPS、归档、文件摘要和 PE 架构，网关 PATH 需能解析 `python.exe`。运行库与企业签名策略待原生回归。 [官方 ZIP](https://github.com/stakpak/agent/releases/download/v0.3.88/stakpak-windows-x86_64.zip) · [内置合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/stakpak.json)
- 固定源码的 `initialize` 声明 HTTP、SSE 和 `load_session`。`new_session` 使用传入 cwd 创建带标题的会话，未消费 `mcp_servers`。`load_session` 解析并设置 UUID 后返回模型状态，未恢复消息或更新 MCP 选集。原版登录、配置定位和原会话恢复仍需原生正反对照。 [上游 ACP 处理函数](https://github.com/stakpak/agent/blob/v0.3.88/cli/src/commands/acp/server.rs)
- Darwin v4 技能补丁 SHA-256 为 `4873acd8bbdbcb0224db458256821e2cde986cee2298b7bc7433ec5bb616d7c4`。受审 Python 桥 `mcp.py` 的 SHA-256 为 `d3650efa659045dffbc1b3b59cfd5dee60bd3ea6aa13eecdf3acbf4a34084d2b`。桥用私有 TOML 保留 `view`、`create`、`str_replace` 和 `load_skill`，首次挂载时重启并重放握手。上述摘要对应补丁及桥源码。 [受审补丁与桥](../../../../patches/acp-model-source/stakpak/) · [MCP 历史回执](../mcp-acceptance/stakpak.md)

## 任务 53 接手的共享断点

1. `acp-client/src/client/process.rs` 的 Windows 已核验入口仍走通用 Job 启动。第 9 卡的 `acp-host-io::isolated_stdio::windows` 提供无网络 LPAC 和私有管道。Stakpak 的 Darwin 启动器调用 Seatbelt，基线桥把匿名 stdout 管道交给 `selectors.DefaultSelector`，在 Windows 上不能按该方式等待。本轮已提供独立 Windows 管道补丁，尚未装配到生产制品。最小改法是经现有受控启动和私有 IPC 接入 Windows 桥，使用有界管道读取和 Job 收尾。宿主负责模型和 MCP HTTP 转发，保持工作区与私有运行目录的授权边界，禁止将 LPAC 放开到任意回环或外部地址。分别核对首次挂载重启、旧进程退出、握手身份、cwd、TOML 及缓存位置，拒绝借用用户的同名配置。
2. `llm-runtime/src/acp/skill_mounts/mod.rs` 在 Windows 拒绝技能目录挂载，当前 Stakpak 驱动也在生成私有配置前拒绝 Windows。待固定补丁制品具备受控启动后，沿用当前租户选集创建只读技能视图，确保项目同名项优先、快照不可写、撤除后旧 URI 不可用。桥对已批准的调用按会话、参数和原 ID 消费一次，工具标题碰撞必须拒绝，保留官方工具。批准轮对私有临时文件验证创建和替换后的哈希，拒绝轮核对原哈希和下游零调用。重启、撤权、跨会话旧 ID 和取消均需重新取证。
3. 本轮复核 `llm-runtime/src/acp/controls.rs::annotate_model_source`，共享实现已在 Windows 清空 `verified_cli_release` 和 `verified_platform`，不再投射历史 `Darwin arm64` 身份；本卡无需重复修改。仍需按架构核对网关回读后再启用能力。ARM64 需先提供固定源码构建的原生 PE ZIP、归档及入口摘要，再进入共享安装器。
4. 探针复用共享 HTTP 助手，为安装请求单独设置 320 秒上限，其余网关请求沿用默认超时。安装取消、重试、重启发现及 MSI 启动 PATH 差异仍待取证。

## 本轮接入的原版对照

复核当前共享工作区后，Windows LPAC 仍只提供离线进程和私有 stdio。Stakpak 还缺模型和 MCP 请求转发、私有配置及选中技能投影；本地未发现可供内置合约消费的 Windows ARM64 ZIP 或 PE。此前固定发行的资产证据继续沿用。

x64 探针在冷装、摘要校验和篡改恢复后，使用私有 Job 验证原版 `--version`、子进程架构、退出码及回收，再用网关已有的草稿诊断路径对同一受审 PE 执行 ACP 初始化，回执只保存诊断状态。该对照允许 `connected` 或 `authentication_required`，只证明原版初始化，不计入 Stakpak 内置键的受控启动和深度验收。ARM64 同时核对安装广告、实际安装拒绝和两种模型来源拒绝。

## 待统一回归

已写两个 Windows Rust 用例和三个 Python 用例。原版对照及门禁符合预期时，深度探针仍预期退出 1，x64 原因为 `stakpak_reviewed_isolated_launch_missing`，ARM64 原因为 `stakpak_arm64_native_artifact_missing`。

未运行 Cargo、单元测试、打包或实机验收。两架构的原生通过数、回环轮次和真实模型轮次均为 0。网关二进制身份、供应商登录、恢复、流式终态、官方文件操作、逐次审批、撤除、拒绝与进程回收均待验证。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_stakpak_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_stakpak_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_stakpak windows_stakpak_
py -3 scripts/verify_acp_windows.py --agent stakpak --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

## 本轮补齐 Windows 管道实现（未部署）

新增 `patches/acp-model-source/stakpak/windows_stdio.py` 和 `windows-bridge.patch`，以 `PeekNamedPipe` 查询可读字节再有界读取，不再对 Windows 匿名管道注册 selector。不创建读取线程、不复制句柄，由原进程宿主继续负责 Job 和句柄回收。握手期限覆盖完整 JSON 行，避免收到首字节后永久阻塞；单帧上限 4 MiB，拒绝截断、非对象和超限帧。握手后同批读取的帧保留给中继，重启时换新 reader，防止旧进程帧进入新会话。中继轮流读取两个来源。

此补丁消费 `linux-managed-overlay.json` 中的桥接输出，以复用按会话/调用 ID/精确参数消费一次的审批修复。先按该清单应用 `linux-bridge.patch`，再按 `windows-bridge.json` 的输入摘要应用 `windows-bridge.patch`；同目录放入清单固定的 `windows_stdio.py`，核对输出和文件摘要。上游 Rust 审批补丁同样属于必要输入。`linux-managed-overlay.json` 这里只作为固定补丁依赖，不代表 Windows 获得 Linux 沙箱能力。原始 Darwin 桥和既有 Linux 清单均保持原身份。

新增 `mcp_windows_test.py` 中 7 个用例：分片/合并帧、整帧握手超时、EOF/截断、帧限制、双向中继、重启隔离，以及真实 Windows 匿名管道握手后余帧。最后一项仅在 Windows 执行。本轮仅通过源码 AST 语法、两层补丁应用和固定摘要核对；未运行这些用例、Cargo、打包或实机验收。

首个生产断点仍是受审 Windows 入口未装配隔离启动、受控模型/MCP 转发和技能投影；该管道补丁仅是此启动链的必要组成部分，`status: not_deployed`，不得据此开启模型或技能能力。Windows x64 合约仍是官方原包，ARM64 仍无当前可消费的固定原生制品。需要任务 53 接入完整受控启动链和按摘要装配的制品，随后统一回归；不能直接把本辅助模块作为不受隔离的启动入口。

追加回归命令（从仓库根运行）：

```powershell
py -3 -m unittest discover -s patches/acp-model-source/stakpak -p mcp_windows_test.py
```

## 2026-12-03 扩到前置计划的模型通路切片

已实现可独立组合的宿主入口 `acp_host_io::stakpak_windows::run/dispatch` 与 `model_relay_http::StakpakStdioRelay`：复用现有 LPAC scratch、私有 stdio、Job、失败回收；在私有 ACP 扩展上传送流式 Chat。宿主直接复用正式中继 handler 的绑定模型、授权、期限、用量与撤权，不给 LPAC 外网权限，不下发供应商凭据或会话中继令牌。

新增固定上游 Apache-2.0 源码清单、Windows 原生模型扩展补丁和离线制备入口 `patches/acp-model-source/stakpak/prepare_windows.py`。已从固定 revision 的归档制备候选，核对归档、许可证、Cargo.lock、Rust 1.94.1 工具链、补丁和输出摘要；候选位于 `/tmp/shiju-stakpak-windows-source/delivery-candidate`，未构建、未安装。可复现命令和组合代码见 [Windows 通路说明](../../patches/acp-model-source/stakpak/WINDOWS.md)。此前 Python 管道桥继续保留，未修改其固定身份。

新增 12 个测试：宿主 stdio 3 项、中继 4 项、候选原生流 1 项、源码制备 4 项；均未运行。已做 Rust/Python 语法、补丁应用和文本差异检查，未运行 Cargo、测试或实机验收。

仍需实施的是 LPAC 安全的原生初始化、宿主所选模型目录，以及工具/MCP/技能投影。原版在 ACP 初始化时创建本地 HTTP MCP/代理 listener，不能在现有无网络 LPAC 下兑现；不得据此开放网络或恢复供应商配置。随后再构建双架构 PE/ZIP、核对身份并接入正式安装与启动绑定。当前生产合约与能力均保持关闭，完整正向路径仍为已阻塞；本次传输切片及已有拒绝对照各自待统一回归。


## 普通 ACP 调度接线（本轮，运行验证未执行）

普通请求现在将请求 profile 中的 `StakpakWindowsSession` 绑定到缓存客户端；ACP actor 使用该传输的有界 duplex 执行既有 `initialize`、会话请求和 prompt，消息 tap、事件客户端、取消与关闭仍在原调度链。actor 持有独立 LPAC 传输租约，宿主启动后回报真实 PID；关闭和初始化失败均先发出撤权，再等待模型/管道与 Job 回收任务完成，不能把取消信号视为退出码。带受管 reference 但未绑定传输的 Windows Stakpak 请求明确拒绝，不回退普通 Job。

应用层沿用正式 `RelayContext`、连接后端与用量宿主，直接构造 `StakpakStdioRelay`，该分支不创建 HTTP listener，不把凭据、URL 或调用者环境交给子进程。profile、客户端绑定及进入 LPAC 前分别检查模型来源制品合约、参数和请求 reference；生产 x64 原包的 `session_model: false`、ARM64 pending 仍使这些入口拒绝。MCP、技能和 full access 在最小传输路径均拒绝。新增启动 PID 回调仅用于持有实际子进程身份，保留原 `run_stakpak_session` API。

新增 7 个 actor/租约用例（其中 2 个仅 Windows）和 3 个 Windows profile 绑定用例；已有 3 处 runtime fixture 适配显式进程/隔离租约枚举。本轮只做 Rust 源码语法与文本差异核对，未运行 Cargo、单元测试、打包或实机验收，有效运行用例数 0。

首个未完成实施仍为固定候选的 LPAC 安全初始化、宿主模型目录及工具/MCP/技能投影；已有 `prepare_windows.py` 的固定源码、两架构 MSVC 目标和两层补丁输入/输出校验继续复用，不重复制备入口。尚无构建出的两架构 PE/ZIP 摘要和正式安装绑定，不能开放合约。普通调度接线已落地，整体卡继续保留 `已阻塞`；下一步先补候选原生初始化与选模，再构建、登记固定制品并统一回归。

追加回归命令（未执行）：

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-client --lib windows_stakpak_actor_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_stakpak_binding_
```

## 纯聊天候选的制备与安装字段收口

共享初始化补丁已接通现有 `selection` 与私有 LPAC 管道，直接进入无配置/无 MCP listener 的单轮文本 ACP。已复用该唯一入口，不另建启动器。源码制备回执包含固定初始化身份；新增 `package_windows_chat.py` 校验当前源码覆盖链和原生 PE 架构，导出确定 ZIP、许可证、摘要和 pending standalone 安装字段。正式 profile 固定绑定模型 ID，防止旧会话选模偏离当前宿主身份。

候选源码已制备到 `/tmp/shiju-stakpak-windows-source/initialized-current`，没有编译或执行原生程序。生产安装与支持均未开启；双架构 PE/ZIP、构建来源及原生回执待统一回归。这条单轮纯聊天切片不提供跨租约历史、MCP、技能、写回或工具执行。新增 4 个契约/打包测试均未运行，实际测试数 0。命令与字段见 `patches/acp-model-source/stakpak/WINDOWS.md` 的私有初始化与离线包契约接续章节。


## LPAC 最小真实模型会话候选（未构建）

本轮新增固定原生初始化补丁和完整制备接线；`stakpak-windows-chat` 与受管 Windows 主入口复用同一私有 ACP 实现，早于配置、凭据及自动服务读取/启动。继承管道新增无参数 `describe`，宿主只返回当前已绑定模型和明确关闭的工具/MCP/技能标志，并检查撤权；模型只能幂等确认，不能由客户端改选。cwd 限 scratch，新会话单轮文本流沿用实际 ACP 通知、终态和取消；工具调用、MCP、技能、恢复均明确拒绝。普通入口无受管标记时及其他平台流程保持原样。

已从固定许可源码实际执行制备，逐层验证源码、许可证、锁、工具链、补丁输入/输出及最终 8 文件摘要；这不是编译或运行验收。新增 11 个未运行用例（原生 6、宿主/绑定 2、Python 制备 3），另增强原有 API 流用例的模型描述基线。未运行 Cargo、单元测试、打包或实机，有效运行用例数 0。

最小模型会话的源码实施已齐，剩余交付门槛是两架构原生构建、PE/ZIP 身份登记及实测；正式 x64/ARM64 能力均继续关闭。完整工具/MCP/技能接入仍待后续独立实施。制备、入口、补丁身份和回归命令见 [Windows 通路说明](../../../../patches/acp-model-source/stakpak/WINDOWS.md)。
