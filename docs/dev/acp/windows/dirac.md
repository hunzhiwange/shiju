# Dirac 0.5.24 Windows 回执

2026-12-02，任务 26 的 Windows 候选合约、适配补丁、状态驱动与门禁探针已编写。x64 和 ARM64 生产合约均为 `pending`。生产安装、启动和选模继续按当前合约拒绝。 [双架构候选合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/dirac.json)

## 制品与固定版差异

- 下载并核对了官方 Dirac CLI 0.5.24 和 MCP SDK 1.32.2 的 npm SHA-512 完整性，记录了两份归档及入口的 SHA-256。Dirac 为 Apache-2.0，SDK 为 MIT。Dirac 发行入口是 `dist/cli.mjs`，要求 Node `>=22.13.0 <25.0.0`，两架构使用同一 JS 归档。Node 原生运行时及完整 Windows 依赖锁待共享安装接线固定。 [Dirac 归档](https://registry.npmjs.org/dirac-cli/-/dirac-cli-0.5.24.tgz) · [SDK 归档](https://registry.npmjs.org/@modelcontextprotocol/sdk/-/sdk-1.32.2.tgz)
- 原版 `newSession` 未消费 `mcpServers`。原版 `unstable_resumeSession` 把 `mcpServers` 传给 `loadSession`，后者未消费该字段。原版搜索入口优先用 Windows `where` 寻找 ripgrep。新增候选补丁绑定相邻的固定 `shiju-rg.exe`。已读回两份官方 rg ZIP、核对归档和入口摘要，PE 机器字段分别为 `0x8664`、`0xaa64`。Windows 运行及签名策略待在相应环境验证。 [官方 rg 发行](https://github.com/microsoft/ripgrep-prebuilt/releases/tag/v13.0.0-10)
- Darwin 的原版负向证据和已安装受管版的 stdio 工具共存回执作为对照。基于固定 npm 归档静态应用补丁并记录输出摘要。Windows 复用逐轮 stdio 工具发现、逐次宿主审批和取消检查，复制服务选集与获准参数，将工具调用 ID 写入 MCP 请求。挂载会话仅保存私有恢复拒绝标记，`load`、`resume` 和 fork 拒绝重放挂载，普通会话仍经过 Dirac 的现有恢复逻辑。技能模块沿用原有平台门禁。 [Darwin MCP 对照](../mcp-acceptance/dirac.md) · [Darwin 技能对照](../skill-coexistence/dirac.md) · [补丁输入](../../../../patches/acp-model-source/dirac/)

## 任务 53 的共享接线与复验

1. **生产制品是首个断点。** `managed_runtime/windows.rs::NativeArtifact::validate` 要求 standalone ZIP 和 `.exe` 入口，当前安装入口不能组合 npm JS、Node 和单独归档的 rg。复用固定制品私有暂存、校验和原子发布，接入受审的原生 Node 或专用启动器，按架构绑定 Node PE、Dirac JS、固定依赖树、Windows 补丁产物和对应 rg PE。禁用 npm 安装脚本，清空影响 Node 解析或加载的用户环境，校验发布前后的完整文件清单。安装完成后查验网关经终端和 MSI 启动两条路径均定位同一受审入口。核对冷装、取消、重试、幂等、重启发现及篡改拒绝。
2. **专用启动与隔离。** `model_source/profile.rs::AcpLaunchProfile::new_for_agent` 的 Windows 私有启动目录门禁当前仅允许 GLM。接入按已审制品身份和来源校验的 Dirac 分支，再由本卡驱动复用私有 DACL 写入 Dirac 独立状态。Windows 的 LPAC stdio 入口是离线 broker 进程启动原语，当前 Dirac stdio SDK 仍用 Node 子进程，模型也走回环 HTTP。启动器需在已核验的隔离边界内绑定进程和会话，模型经宿主代理转送，MCP 按批准目录和命令从宿主经受控 stdio 接入，进程纳入同一回收边界。先验证未经授权的文件、进程与网络操作被阻止，再开放选模、stdio 或技能门禁。DACL 和 Job 需分别取证。
3. **挂载和网关能力。** `acp-client/src/client/protocol.rs::validate_mcp_contract` 已检查绝对 stdio 及空环境，继续要求受审入口和逐次宿主审批。将 `skill_mounts/mod.rs::validate` 的 Dirac Windows 分支和 Dirac 专用技能门禁绑定到已校验入口、私有选集、实际隔离与会话模型。发布能力使用实际运行时身份。当前公共 Windows 共存探针只提供 SSE，需复用其轮次和审计，增加实际受审 stdio 夹具。验证未挂载、挂载、撤除、拒绝、同名工具和撤权；官方只读工具与 MCP 工具各以原调用 ID 把不同结果回传模型。核查取消后没有 MCP 调用与残存子进程。补挂载的 `load`、`resume`、fork 明确拒绝，以及普通会话原 ID 续跑、断线重连和网关重启恢复。按 x64 与 ARM64 分别记录回环和真实授权模型。

## 快速实施与待回归

探针可通过 `SHIJU_ACP_WINDOWS_DIRAC_ARCHIVES` 核对同架构候选归档目录，随后查询生产网关的安装提示和拒绝原因、启动规格、两个模型来源的能力及实际选择拒绝。负向对照满足预期时，深度验收仍应报告 `dirac_reviewed_windows_node_runtime_unavailable`。

已编写三个 Rust 用例和三个 Python 用例。本轮未运行 Cargo、单元测试、打包或实机验收。两架构的原生、回环、真实模型用例数均为 0，原生进程身份、终态与回收未观测。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_dirac_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_dirac_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_dirac windows_dirac_
py -3 scripts/verify_acp_windows.py --agent dirac --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```
