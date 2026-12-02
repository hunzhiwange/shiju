# Amp ACP Windows 回执

截至 2026-12-02，已静态核对固定 npm 双包，编写 Windows Worker argv 补丁和网关拒绝探针。x64 与 ARM64 均保留 `pending`。生产链的首个断点在受管安装入口，当前 Windows 合约支持含原生 PE 入口的固定 ZIP 或单文件 PE。两个固定 npm 归档均为 tgz，入口为 JavaScript。还缺受审的双架构 Node 制品和 Windows 私有状态接线。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/amp-acp.json)

## 固定输入

| 用途 | 固定包 | 原版入口 | 归档 SHA-256 | 入口 SHA-256 |
| --- | --- | --- | --- | --- |
| ACP 适配器 | `amp-acp@0.12.0` | `dist/index.js` | `c2427c138f61f31032aa9c2dc72e9720bd4f3ffee77a1b3ece28da1f48fb9eaf` | `fc5aca9122c1c78ebe1a55ec3e0c7e4ebed97fc056f8e01e1fedd9a1d6256737` |
| ThreadWorker | `@sourcegraph/amp@0.0.1778732631-gc5875c` | `dist/main.js` | `c64e86edecde79e659914df30dad4060c8d7dd2d91a884e2b94b4262d0f8c911` | `458435712c9c4e222822847fc9e70080cdf023ffb3c820e959a30425a22a5836` |

下载两个固定归档，分别核对 npm 记录中的 SHA-512 完整性、包名、版本及入口摘要。归档无 PE 入口。npm 元数据含签名记录，本轮使用摘要核对归档，签名链待复核。适配器归档附 Apache-2.0 许可，依赖声明固定 `@ampcode/sdk@0.1.0-20260918210405-g81edbf0` 和 `@agentclientprotocol/sdk@1.9.0`。Worker 归档附 Amp 商业许可，声明 Node >=20 和 `@napi-rs/keyring@1.1.10`。补丁候选复用 Linux 的私有状态密钥分支，仍需在 Windows 核对所有活跃依赖及两架构 Node 身份。重新发布 Worker 前须核对适用条款。 [适配器固定归档](https://registry.npmjs.org/amp-acp/-/amp-acp-0.12.0.tgz) · [Worker 固定归档](https://registry.npmjs.org/@sourcegraph/amp/-/amp-0.0.1778732631-gc5875c.tgz) · [Amp 条款](https://ampcode.com/terms)

原版适配器的 CLI transport 把 `AMP_CLI_PATH` 当作可执行文件交给 `spawn`，没有 shell 或 Node 脚本前缀。当前受管版使用 `dist/amp-cli` 和 `/bin/sh`。候选 `apply.py --windows` 校验双入口原始摘要，改用绝对 `process.execPath` 加固定 Worker JS 绝对路径，保留原 Worker argv，不生成 shell 启动器。Windows 候选在接触状态前明确拒绝启动，拒绝非空 MCP 选择。合约记录补丁输入的 LF SHA-256，产物摘要待共享安装接线后生成。原版 new/load 静态源码均转换 `params.mcpServers`，具体接受范围和行为需用固定版原生协议对照确认。 [Amp 补丁](../../../../patches/acp-model-source/amp-acp/apply.py) · [Darwin 技能和审批基线](../skill-coexistence/amp-acp.md) · [Linux 固定版回执](../mcp-acceptance/linux/amp-acp.md)

## 最新共享接线复查

`cdbd137ec0` 新增的单文件 PE 路径只接受一个未修改的 EXE，不能携带 Node 和两个 JS 包。GLM 的兼容路径仅为该 key 开放，Node 从网关 PATH 发现并校验 PE 架构。检查了共享工作区的 `target` 制品，没有找到供 Amp 固定的双架构 Node/组合制品。复用前次双归档摘要，本轮未重复查询或下载发行。 `f1695da496` 已停止在 Windows 回读 Darwin 的验收版本和平台，并为原生只读 MCP 提供验收夹具。Amp 的两架构合约仍为 `pending`。

## 任务 53 的共享接线

- **受管安装与发现**。扩展 Windows 固定合约和安装器，使其可接收经复核的双 tgz 与按架构固定的 Node，或接收经授权组装、包含原生入口的固定 ZIP。沿用 Win32 文件名和重解析点检查，延续私有暂存、版本和全文件摘要复核、原子发布。若走现有 ZIP 分支，引擎版本字段和带 `@` 的 npm 路径当前均不满足校验，需支持受控目录布局及分别核验 Node PE 和两个 JS 入口。网关启动绑定空用户 argv 和固定 JS 前缀，拒绝 npm shim、PATH 替换以及 MSI 启动环境中的意外重定向。两架构复验冷装、取消、重试、幂等、重启发现、异架构和篡改。 [Windows 合约分发](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [固定安装器](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)
- **私有状态与持久化**。`AcpLaunchProfile::new_for_agent` 的 Windows DACL 分支当前仅接收 GLM，Amp 驱动的状态配置在 Unix 分支，JS 桥使用 `process.getuid()` 与 POSIX 权限。对 Amp 复用宿主的 Windows 私有目录 API，校验启动与持久目录的所有者、DACL 和重解析点，并以绑定身份隔离持久状态。复核 Node 与适配器读到的 `APPDATA`、`LOCALAPPDATA`、`USERPROFILE` 等路径只指向已核验的私有路径，把 Worker 和子进程纳入 Job 回收，并维持回环地址、精确模型及凭据控制。两个架构分别验空 argv、空间与非 ASCII 路径、混合大小写环境和继承变量污染，以及并发会话、跨绑定拒绝、32 KiB 以上 gzip 历史重开和相同会话 ID 的续轮。 [私有启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [Amp 驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/amp_acp.rs) · [控制桥](../../../../patches/acp-model-source/amp-acp/local.mjs)
- **技能、MCP 与能力回读**。Amp 的适配器级技能门当前限 Darwin arm64，技能扫描用 POSIX 打开标记和文件身份校验。应复用 Windows 受信视图、重解析点与句柄校验，保留项目同名优先、技能附件宿主授权和当次选集。选中 MCP 需接入受审的 Windows 隔离传输，重开会话时先撤销旧授权并替换选集。网关层同轮核对 ACP 文件读与 MCP 的独立结果按原调用 ID 回传模型，覆盖逐次批准、拒绝、取消、撤除后下游零执行，并保留既有临时数据授权范围。取得原生模型请求与架构证据后再回读 Windows 版本和平台。当前探针断言两字段为空。 [技能门](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [Windows 隔离传输](../../../../crates/libs/acp-host-io/src/isolated_stdio/windows.rs) · [能力回读](../../../../crates/libs/llm-runtime/src/acp/controls.rs)

## 统一回归

2026-12-03 按快速执行约定复查当前共享源码：`windows.rs` 仍仅提供固定 ZIP/PE 与 GLM 专用分支，`AcpLaunchProfile::new_for_agent` 的 Windows 私有目录入口仍仅接收 GLM，Amp 驱动仍在发布环境前拒绝。首个实施断点仍为缺少受审 Node、双包依赖闭包与组合安装入口；没有把 npm shim、PATH Node 或 GLM 专用分支作为替代。接通仍需任务 53 的组合制品及 DACL/Worker 隔离实现，随后提供 x64/ARM64 固定 Node 身份和原生运行环境。两架构合约继续 `pending`。

本轮补强生产拒绝探针：每次 `cli_local` / `session_model` 被拒后立即回读会话选项，要求未连接且无残留选择，再尝试下一来源。此前仅在两次拒绝之后回读，可能遗漏被后次请求清除的 `cli_local` 残留。新增残留与意外连接的定向单元测试，保留两架构正基线。本轮仅静态审阅，未运行 Cargo、单元测试、打包或实机验收，有效运行用例仍为 0。

在 Windows 11 x64 和 ARM64 的原生标准用户环境分别执行。可在私有验证目录下载两个固定归档，并分别用 `SHIJU_ACP_WINDOWS_AMP_ADAPTER_ARCHIVE`、`SHIJU_ACP_WINDOWS_AMP_WORKER_ARCHIVE` 设置绝对路径。探针读取并核对原版双包和补丁输入，检查正式网关的安装指引及拒绝原因、发现状态、模型源拒绝、拒绝后未持久化所选模型，以及未公布未经核验的平台和版本。若前置检查全部满足，深度探针仍以 `amp_windows_managed_npm_install_unavailable` 结束。

```powershell
py -3 scripts/verify_acp_windows.py --agent amp-acp --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_amp_acp_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_amp_acp_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_amp_acp
```

共享链路接通后还需使用真实 ACP 对照原版与补丁版，记录握手、登录或明确拒绝、回环与真实服务、会话恢复、挂载轮工具结果及撤权、SSE 终态与清理。静态核对归档数为 2。本轮未运行 Cargo、单元测试、打包或原生验收，Windows 有效运行用例数为 0，未采集终态、退出码或回收观测。
