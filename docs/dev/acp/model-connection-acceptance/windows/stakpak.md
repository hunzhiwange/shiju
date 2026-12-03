# Stakpak Windows 模型连接静态记录

| 原生 Rust host | 受管安装合约 | 生产模型来源 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 官方 Stakpak `0.3.88`，入口 `config/acp-runtime/windows/stakpak-0.3.88-x86_64/stakpak.exe acp`，入口 SHA-256 `84962b28a1959ab1d6529046ab75f07f7553e2f7aa7fe68ef8377d7604dda5de` | `session_model` 和 `cli_local` 均关闭，缺受审隔离启动 |
| `aarch64-pc-windows-msvc` | 合约为 `pending`，缺同版本的受审原生 PE、归档及入口摘要 | 两种来源均关闭，仍需隔离启动 |

x64 制品来自固定源码 `d3eba6f502a79b993b826ef3ab4065eec9e38dfa`，前序任务 15 已记录归档和入口的静态校验。原版 `session/new` 忽略 `mcpServers`。现有 Windows LPAC 提供离线进程与私有 stdio。前序提交 `616be47785` 已提供 Windows 有界管道桥候选、叠加补丁与 7 个单元用例，清单仍为 `not_deployed`；受管 Stakpak 还缺将该桥、宿主侧模型/MCP 转发与技能投影装配为受审启动制品。正向路径需复用现有 DACL、重解析点检查、私有进程和工具审批。 [固定合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/stakpak.json) · [前序安装与隔离记录](../../windows/stakpak.md)

## 连接对照

共享提交 `5fe52fb082` 把已绑定 ACP 连接在聊天入口的统一拒绝改为来源和协议校验。Windows 生产选模先检查来源能力。Stakpak 的启动配置也在 Windows 上先拒绝，阻止写入私有配置与绑定凭据。已受审平台的驱动在私有 `.stakpak/config.toml` 和 `.stakpak/cache/models.json` 写入 `shiju-session` Provider、精确模型别名与会话中继令牌。客户端 wire 为流式 Chat Completions，请求路径为 `/v1/chat/completions`。 [选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Stakpak 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/stakpak.rs)

| 独立分支 | 当前静态预期 |
| --- | --- |
| API key · Chat → Chat | 建立并选择回环连接后，正式会话选模以 `UnsupportedCli` 拒绝，上游推理请求为零。此分支独立于 Windows ChatGPT 授权 |
| ChatGPT GPT-6.1 Sol · Chat → Responses | Windows 正式网关的 `available_locally` 当前仅放行 Unix，建立连接时返回 `unsupported model connection method`，上游推理请求为零。任务 6 的原生授权交付后，先复核同一选模门槛，再独立验收合约允许的流式文本与工具请求 |
| 原生 `cli_local` | Windows 当前关闭该来源。受控启动交付后，用 Stakpak 自有的私有配置另验 |

共享中继合同要求 ChatGPT 目的端为流式 Responses，跨协议仅允许文本、工具和流式能力。GPT-6.1 Sol 在 Stakpak 上的实际可用组合待验证。 [ChatGPT 门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [传输合同](../../../../../crates/libs/model-transport/src/routing_selection.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/stakpak.json)

## 统一回归

已登记的 `acp_bound_windows_stakpak` 使用本卡夹具。2026-12-03 静态复核：共有 `parse_card` 已对缺制品的 bound 场景调用 `validate_prelaunch_rejections`，允许只包含连接或选模拒绝的 ARM64 条目；`copy_runtime` 已用 `windows_private_dir::create_or_verify` 创建暂存树的 `config/acp-runtime/windows`。这两项旧实施缺口已消除，实际 Windows DACL 和拒绝行为仍待回归。 [入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共同夹具](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [私有目录](../../../../../crates/libs/config-runtime-paths/src/windows_private_dir.rs)

当前拒绝分支的夹具、正式入口和三个 `windows_stakpak_` 驱动单元用例已写齐，可独立安排统一回归，不依赖正向受控制品或 ChatGPT 真实登录。在两种原生 Windows 主机执行以下命令。x64 将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据制品目录，按夹具相对路径放入原版 EXE，并记录实际版本与摘要。ARM64 的拒绝场景无需制品。每架构的定向集成入口预期命中一项，包含两个独立拒绝分支。保留实际 host、源码版本、退出码、有效测试数、执行阶段及脱敏 `acp-bound-result`。零请求时协议和上游认证记为不适用。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_stakpak_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_stakpak -- --ignored --exact --nocapture
```

受审启动交付后，经正式聊天入口先验 API key 的 Chat 正向连接。记录两轮回复、工具审批、同一工具 ID 和结果回放、取消及撤权后的零新增请求。随后验收独立授权的 ChatGPT 分支，将回环与获授权账户分别留证。

## 剩余实施输入与独立分支

- API key 的 Chat 正向连接：依赖前序任务 15 / 任务 53 交付包含 Windows 管道桥、受控模型/MCP 转发、技能投影和隔离身份的受审启动入口及固定制品；x64 官方原包只证明安装身份，不能兑现该连接。ARM64 还需固定原生 PE/ZIP、版本与摘要。
- ChatGPT：任务 6 的 Windows 私有存储与本机授权测试已实施、状态为待回归；生产 `available_locally` 仍只允许 Unix。此分支先独立回归当前连接拒绝，再等待双架构原生授权回执与正式入口开放；即使授权入口开放，Stakpak 选模仍需上述受审启动制品。
- `cli_local`：正式 Windows 合约仍关闭，待前序受控启动交付后，以私有原生配置独立验收。不能用原包直接启动、放开 LPAC 网络或单独运行管道辅助模块替代受审入口。

任务 99 总体保留已阻塞：正向路径仍缺实施所需的受审制品。当前拒绝对照为待回归，无需重复修改共有解析器、DACL 或已有驱动测试；本卡不修改任务 15 / 53 / 136 的所有者文件。

本轮仅核对源码、合约、前序交付和文档差异，未执行 Cargo、单元测试、红灯、绿灯或实机验收，实际测试数为 0。两架构的运行版本与摘要、退出码、推理协议、认证布尔值、回环和账户回执均待采集。

## 前置解阻实施增量

已实现现有 LPAC 上的 Stakpak 私有 stdio 模型扩展、复用正式中继 handler 的宿主绑定模型流，以及固定许可源码/补丁/无 Cargo 制备入口；已产出候选源码，新增 12 个测试均未执行。详见 [通路说明与组合入口](../../../../../patches/acp-model-source/stakpak/WINDOWS.md)。模型通路与此前 Python 适配器桥职责不同，不再要求重新实现 Windows 隔离或模型授权。

剩余实施为 LPAC 安全初始化、宿主选模目录及工具/MCP/技能投影，再交付双架构构建身份和正式安装/启动绑定；原生初始化仍创建本地 HTTP listener，不能在无网络 LPAC 下直接运行。现有生产拒绝仍适用，正向路径仍已阻塞，传输切片可独立统一回归。未放开生产能力、未构建、未运行测试或实机验收。

## 纯聊天候选的制备与安装字段收口

共享初始化补丁已接通现有 `selection` 与私有 LPAC 管道，直接进入无配置/无 MCP listener 的单轮文本 ACP。已复用该唯一入口，不另建启动器。源码制备回执包含固定初始化身份；新增 `package_windows_chat.py` 校验当前源码覆盖链和原生 PE 架构，导出确定 ZIP、许可证、摘要和 pending standalone 安装字段。正式 profile 固定绑定模型 ID，防止旧会话选模偏离当前宿主身份。

候选源码已制备到 `/tmp/shiju-stakpak-windows-source/initialized-current`，没有编译或执行原生程序。生产安装与支持均未开启；双架构 PE/ZIP、构建来源及原生回执待统一回归。这条单轮纯聊天切片不提供跨租约历史、MCP、技能、写回或工具执行。新增 4 个契约/打包测试均未运行，实际测试数 0。命令与字段见 `patches/acp-model-source/stakpak/WINDOWS.md` 的私有初始化与离线包契约接续章节。
