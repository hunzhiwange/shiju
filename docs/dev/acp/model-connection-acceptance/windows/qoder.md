# Qoder CLI · Windows 模型连接静态记录

2026-12-02 静态记录。Cargo 检查、编译、单元测试、红绿灯、Windows 回环及真实账户验收均未执行，实际执行用例数为 0。

| 原生 Rust host | 合约中的制品 | `qodercli.exe` SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | Qoder CLI 1.1.88 官方 x64 ZIP | `088973cb9f16eb880a5a20a33f42c5a773f9bc49f2ade2732d64055b70b361f0` |
| `aarch64-pc-windows-msvc` | Qoder CLI 1.1.88 官方 ARM64 ZIP | `52eeacf55fc61c8153eb1c0dc22722afeb5aac7ea9788049ea600220e7468e42` |

前序任务 49 静态核对了两份 ZIP 和 PE 架构，受管入口为绝对路径的 `qodercli.exe --acp`。Qoder 的 ACP 文档仍声明 Windows ARM64 暂不支持，固定版 ARM64 制品的启动与登录需原生回执确认。两架构均仅开放受管安装，`session_model` 与 `cli_local` 都关闭。生产注册表先核验受管运行目录的私有 DACL，再核对安装文件和 PE。 [任务 49 记录](../../windows/qoder.md) · [Windows 合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/qoder.json) · [Qoder ACP](https://docs.qoder.com/cli/acp)

Qoder 驱动固定使用 Chat 作为客户端协议。当前 Windows ZIP 内的原版 Bun EXE 缺少受管模型桥，现有桥仅接受 Darwin arm64。当前共享工作区的 Windows 私有启动目录已为 GLM 和 Kimi 接线，仍未包含 Qoder。启用 Qoder 绑定选模前需固定带受审模型桥的 Windows 制品与启动参数，接通私有配置目录的 DACL 和重解析点校验，并核对 Qoder 会话及子进程的 Job 隔离。旧聊天入口统一拒绝绑定连接，现行网关在选模入口报告具体平台门槛。专属探针匹配现行 `UnsupportedCli`，并在每次拒绝后通过会话选项确认连接仍断开且没有保存模型选择。 [平台与协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Qoder 模型桥](../../../../../patches/acp-model-source/qoder/session-model.mjs) · [私有启动目录](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [专属探针](../../../../../scripts/acp_windows/qoder.py)

| 分支 | 双架构静态预期 | 推理请求 |
| --- | --- | --- |
| 合成 API key，Chat → Chat | 创建并选择独立供应商连接后，在 ACP 选模阶段返回 `UnsupportedCli`。两轮正向闭环、工具结果回放、取消和撤权待受管启动就绪。 | 预期为 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 共享验收入口的 Windows 分支目前预期创建连接时返回 `unsupported model connection method`。本机授权夹具接好后先核对现行平台拒绝。平台准入后按当前共享路由合同补验 Chat → Responses 的文本、工具和流式分支，不能沿用旧的直接协议拒绝结论。 | 预期为 0 |
| 独立 `cli_local` | 当前选模预期返回 `UnsupportedCli`。供应商账户在隔离的 Qoder 配置目录独立验收。 | 待取证 |

Qoder ACP 沿用 CLI 的 Qoder 登录。官方 CLI BYOK 面向具备权益的个人账号，由 `/model` 的 Custom 向导按账户目录提供供应商、模型和凭据字段。手写 `settings.json` 的 BYOK 合同不适用。隔离对照使用独立 `QODER_CONFIG_DIR` 及获授权的 Qoder 账户。Qoder 账户及 API key 场景各自独立于 ChatGPT 登录。 [CLI BYOK 合同](https://docs.qoder.com/cli/custom-models) · [CLI 登录与配置目录](https://docs.qoder.com/cli/authentication) · [双架构绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/qoder.json)

## 2026-12-03 接续核对

本轮仅静态核对，Cargo、测试和实机验收仍为 0 项。前序安装提交 `804bd398d3`、拒绝测试提交 `2bd5651ae0` 及逐次会话回读提交 `da593da31` 的交付仍在：双架构合约均固定 1.1.88 EXE 与 `--acp`，两种模型来源均为 `false`；现有两项 Rust 测试及 Python 探针测试已覆盖协议、来源门禁、拒绝后的会话状态、错误拒绝匹配和篡改恢复，无需重复编写。

已排除“缺安装器”和“缺共享 Job 启动实现”作为代码阻塞：生产 `spawn_agent_process` 已经通过 `WindowsJob::spawn` 启动 Windows 子进程；Qoder 原生进程树及取消后的 Job 回收仍待两架构实测。共享 `AcpLaunchProfile::new_for_agent` 新增的 Kimi 私有目录分支不覆盖 Qoder，也没有改变本卡的门禁。 [进程启动](../../../../../crates/libs/acp-client/src/client/process.rs) · [现有 Rust 测试](../../../../../crates/libs/llm-runtime/tests/acp_qoder_windows.rs) · [现有探针测试](../../../../../scripts/tests/test_qoder_windows_probe.py)

剩余实施输入是双架构受审的 Windows 模型桥与固定启动合同。前序记录中的 Node bundle 是候选等价路径，但尚缺 Windows 原生 Node、bundle、`rg.exe` 及必要依赖的完整受审身份与参数；原版 Bun EXE 不包含该桥，Darwin 桥又显式拒绝 Windows，不能只打开合约开关或移除平台校验。该共享接线仍归任务 136／Windows 深度接入任务 53。`cli_local` 可独立于模型桥推进，需获授权的隔离 Qoder 账号、双架构原生主机与 ACP、权限及进程回收回执后再开放。现有拒绝分支仅待统一回归，整卡因正向路径仍缺实施输入而保留“已阻塞”。

ChatGPT 的本机授权仅阻塞该分支；当前生产 `available_locally` 仍以 Unix 为开放条件，Windows 单元测试夹具特例不能证明生产端到端可用。共享 `relay_conversions` 已包含 Chat → Responses 基本文本／工具／流式能力，因此不能把 Qoder 使用 Chat 本身视为永久协议不适用。 [当前授权门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [当前转换合同](../../../../../crates/libs/model-transport/src/routing_selection.rs)

## 统一回归

在两台原生 Windows 主机分别核对 Rust host、制品版本、PE 架构及 SHA-256。使用任务 49 安装入口准备对应受管制品，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向仅含受审制品的专用暂存树。任务 136 的提交 `20f8c0ed88` 已为验收副本的 `config/acp-runtime/windows` 建立受保护 DACL，并继续走生产发现。任务 8 已登记 `acp_bound_windows_qoder`，双架构拒绝分支可在取得原生主机和对应受管安装后回归。 [共享验收入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 运行时发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p test_qoder_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --test acp_qoder_windows
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qoder -- --ignored --exact --nocapture
py -3 scripts/verify_acp_windows.py --agent qoder --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

每个原生架构预期命中两项 Rust 协议和门控测试、一项端到端测试。深度探针完成安装及两种选模拒绝的会话回读后，预期报告 `qoder_windows_reviewed_acp_launch_unavailable`。待生产启动接线后，从正式聊天入口用 Chat 回环复核两轮回复、同一工具调用 ID 及结果回放、取消关闭上游流、错误来源和撤权后的请求计数。分别记录回环与获授权的真实账户结果，保存实际 OS、Rust host、CLI 版本与制品摘要、源码版本、退出码、有效用例数及脱敏 `acp-bound-runtime`、`acp-bound-result`。请求协议与认证布尔值仅在实际发生推理时记录。
