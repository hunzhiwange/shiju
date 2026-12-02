# Nova 1.1.65 Windows 回执

任务 23 已阻塞。Windows x64 与 ARM64 的生产安装合约均为 `pending`。固定版通用 npm 包包含 Node.js 包装器和 JS bundle，声明 Node.js `>=22.13.0`。双架构共用这份候选来源，仍需分别核验原生 `node.exe`、依赖树与实际 ACP 入口。 [供应商 npm 元数据](https://registry.npmjs.org/@compass-ai%2fnova/1.1.65) · [候选合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/nova.json)

| 文件 | 大小（字节） | SHA-256 |
| --- | ---: | --- |
| `nova-1.1.65.tgz` | 22067443 | `c6ee0d8206e169a2fc563c6a50a2e1a01f1604e02015b1d671722a41909930b4` |
| `scripts/bin-wrapper.mjs` | 5412 | `82f4ea07714bc0227d9c7206420acc1fdb41cd2f4a2886d1146db47af456119b` |
| `dist/cli.js` | 23911725 | `ee9d26976cda1beda9b86a0f05aea0e04a77665ae89d8cfbe5395a11ca6e9935` |

下载包的 SHA-512 与 npm `dist.integrity` 一致。发布元数据列有签名，签名信任链未验证。包装器为 Windows x64 映射 `@compass-ai/nova-win32-x64`，ARM64 走 JS fallback 查找路径。两个架构的专用包在查询固定版本时均返回 HTTP 404。通用归档未发现 `.exe`、`.dll` 或 `.node` 文件，清单包含 `@napi-rs/canvas` 和 `@napi-rs/keyring` 等依赖，需分别锁定版本、平台产物和摘要。 [固定版归档](https://registry.npmjs.org/@compass-ai/nova/-/nova-1.1.65.tgz) · [x64 查询](https://registry.npmjs.org/@compass-ai%2fnova-win32-x64/1.1.65) · [ARM64 查询](https://registry.npmjs.org/@compass-ai%2fnova-win32-arm64/1.1.65)

包内 `LICENSE` 允许安装和使用官方发行版，修改、衍生和再分发受限。要迁移现有受管补丁，需先确认授权覆盖 Windows 路径，或拿到供应商提供的 Windows 制品和受支持的会话扩展。原版同一 bundle 的 Darwin 对照在 owner approval 下以 `-32602` 拒绝 stdio、HTTP、SSE 三种 `session/new` 挂载，空服务列表可建会话，编辑拒绝后夹具未被修改。该对照的 bundle 摘要与本次核对一致。 [原版 MCP 对照](../mcp-acceptance/nova.md) · [受管技能对照](../skill-coexistence/nova.md)

## 任务 53 共享接线与验证缺口

1. **安装与身份。** 首个生产断点位于 `managed_runtime/windows.rs::check_install_target`，Nova 的 `Pending` 分支返回无受审制品。当前 `NativeArtifact::validate` 和 `managed_runtime/install.py::install_windows_native` 已支持 ZIP 内 PE 入口或单文件 PE，仍不支持此 npm 归档与固定 Node、依赖的组合安装。若确认可使用原版通用包，最小接线是复用固定平台 Node PE 的受管入口，绑定绝对 Node、包装器和 `acp` 参数，并按架构核对供应商包与全部依赖，禁止搜索 PATH、下载浮动依赖或从包外解析二进制。保持私有暂存、摘要复核及原子发布。x64 与 ARM64 各验证原版 ACP 握手、供应商登录、冷装、取消、重试、重启发现、已装幂等、篡改拒绝与 MSI 启动下的发现。证据齐全后按实际结果发布 `cli_local`。
2. **模型与私有状态。** `model_source/profile.rs::AcpLaunchProfile::new_for_agent` 的 Windows 私有目录门禁目前只允许 GLM。Nova 的 `session-model.mjs` 依赖 Unix 的 `0600`、`0700` 和 `process.getuid()`，`acp/controls.rs` 从版本直接派生 `Darwin arm64`。在获授权的 Windows 入口上复用宿主 DACL 及重解析点校验，绑定同一会话的账户、模型、中继、状态目录和实际制品身份，验证切换、失效、退出、租户隔离和并发会话。由已核实的入口回读真实平台。上述条件成立后再启用本驱动的 Windows 模型配置。
3. **MCP 与技能。** Darwin 的 `session-mcp.mjs` 限定 Darwin arm64 和受审 stdio 助手，Linux 扩展使用 Linux 专属投影；冻结的 `skill_mounts/mod.rs::validate` 和 Nova `supports_session_view_target` 都关闭 Windows 选集。复用宿主隔离和请求级中继审批，将已授权选集绑定到连接、工作区、会话与回合。只发布经实测的传输。公共 `Context.coexistence` 固定 SSE，需按 Windows 制品声明复用或补 stdio/HTTP 夹具。验证原版三传输拒绝与空列表建会话，受管无挂载、挂载、撤除、拒绝和取消；批准前零下游调用，批准后官方只读与 MCP 结果各用原调用 ID 回传，同名服务归属正确，撤除、拒绝与取消后无违规调用。另验证工作区和全局技能优先级、`load`/`resume`、同一会话 ID、重启恢复、SSE 重连，以及超时、崩溃和退出后的 Job 与目录清理。

## 快速实施与待回归

复查共享工作区后，Windows 安装分派仍只有独立 ZIP/PE 和 GLM 专用兼容入口。GLM 的 Node 发现依赖网关 PATH，仅在 `GlmCompat` 分支调用。Nova Linux 投影响应修订 `97c3477094` 仍走 Linux 专用路径。Nova 双架构仍需受审的 Node 与固定依赖、共享安装接线，以及受供应商许可的会话扩展方案。

探针可用 `SHIJU_ACP_WINDOWS_NOVA_ARCHIVE` 指向已有归档的绝对路径。核对长度、归档摘要和两个唯一普通成员的摘要，直接读取归档成员。随后查询网关安装、默认命令、已安装目录和模型来源，并检查安装与两种模型来源选择的拒绝。安装 GET 的 `unavailable_reason` 与 POST 拒绝原因须一致。若门禁符合预期，深度探针仍预期退出 1，分类为 `nova_reviewed_windows_npm_runtime_unavailable`。

已补 Rust 驱动、注册及技能门禁用例和 Python 探针用例。复查沿用此前的固定包证据。Cargo、单元测试、打包及原生探针仍待统一执行。x64 与 ARM64 原生回环及真实模型轮次均为 0，未观测 Windows 启动身份、协商、工具审批、终态或回收。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_nova_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_nova_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_nova nova_
py -3 scripts/verify_acp_windows.py --agent nova --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

## 2026-12-03 接续实施

静态复查独占合约、生产分派、Nova 驱动和两平台补丁后，双架构仍为 `pending`。共享 GLM Node 入口仍限定 GLM，Linux 的请求级 MCP 投影仍限定 Linux；没有可复用到 Nova Windows 的受审组合安装入口或会话扩展授权依据。未重新查询供应商，前述包可用性和许可沿用历史证据。

修复了非忽略协议夹具在 Windows 上硬编码 `python3` 的启动问题，改用公共计划要求的 `py.exe -3 -u`，其他平台继续使用 `python3 -u`。现有生命周期、拒绝审批、缺失 owner approval 和失败终态用例复用该入口。另新增 HTTP、SSE 的未受管 MCP 拒绝用例，与 stdio 对照均断言拒绝后未向 ACP 发出 `session/new` 或 `session/prompt`。这些是宿主协议夹具，不能替代供应商原版或双架构原生回执；忽略的真实供应商夹具仍沿用原有环境要求。

本轮未运行 Cargo、单元测试、打包或实机验收，有效执行数为 0；上方定向命令留待统一回归。任务继续阻塞，需提供双架构固定 Node 与完整依赖清单及摘要、由任务 53 接入组合安装路径，并提供允许 Windows 会话扩展的许可依据或供应商受支持方案后才能启用能力。
