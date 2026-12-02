# Hermes Agent Windows 模型连接静态记录

| 计划验证的 Rust host | Hermes 0.19.0 制品合同 | 正向启动前置 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `pending` | 缺受审运行时 ZIP、逐文件锁和私有启动接线 |
| `aarch64-pc-windows-msvc` | `pending` | 同样缺受审运行时和接线，另缺兼容的原生 `pywinpty` 2.x wheel |

合约中的 Hermes 0.19.0 wheel 为候选输入，SHA-256 为 `bd0bac012aee38a60894781f4597dc29ee7bedb3448540249921f10d3bef327f`，入口为 `hermes_cli.main:main`，参数为 `acp`。两架构的夹具均省略运行时元数据，等待可核验的 Windows 托管入口及其摘要。任务 35 的回执还记录了现有 POSIX 历史补丁、私有配置和受限启动缺口。生产启动目前在检查安装合同阶段拒绝，Windows 模型私有目录当前只开放给 GLM，Hermes 的技能挂载及文件、进程、网络和审批约束仍须走 Windows 原生隔离验证。 [任务 35 制品与隔离记录](../../windows/hermes.md) · [双架构制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/hermes.json) · [模型私有目录](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

提交 `5fe52fb082` 将旧 `stream_inner` 的绑定连接统一拒绝改为按适配器能力和绑定协议判定。Hermes 驱动配置 `chat_completions`，选模端据此使用 Chat。受审平台能力先于协议检查。当前绑定连接合同要求原生协议匹配，因此合成 API key 的 Chat → Chat 可进入正向协议验证的范围，ChatGPT 的 Chat → Responses 在该合同下缺少原生匹配。 [Hermes 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/hermes.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [绑定选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)

| 独立场景 | 双架构静态预期 | 上游推理请求预期 |
| --- | --- | --- |
| 合成 API key，Chat → Chat | 网关建立并选中回环连接后，`session_model` 在选模阶段按 `UnsupportedCli` 拒绝。此分支独立于 ChatGPT 登录。 | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前网关夹具预期在建立连接阶段收到 `unsupported model connection method`。任务 6 的本机登录另行取证。平台门槛和原生协议合同的后续拒绝须在具备相应运行条件时分别验证。 | 0 |
| 独立 `cli_local` | 生产发现与启动受 `pending` 合同拦截。取得受审制品和隔离后，使用独立原生配置验证本地模型。 | 待验 |

## 统一回归

双架构夹具复用预登记的 `acp_bound_windows_hermes`。当前公用解析器会在进入网关前返回 `missing reviewed runtime metadata`。任务 8 或 136 需接入无制品的连接和选模拒绝场景，并继续要求能启动适配器的场景提供受审制品。独立 Windows 单测覆盖 Chat 协议分派、两种模型来源的受审启动门槛及未受审技能挂载拒绝。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/hermes.json) · [公用解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [预登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_hermes_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_hermes -- --ignored --exact --nocapture
```

每架构预计命中三项驱动单测和一项端到端用例，端到端用例含两个独立拒绝分支。待制品和隔离就绪，先从正式聊天入口验证已授权的 Chat 连接，再覆盖两轮、原生工具调用 ID 及结果回放、审批、取消和撤权。错误来源或撤权后检查零新增推理请求，并复核私有 Home、历史和进程回收。ChatGPT 回执单独记录。每架构分别记录实际 OS、Rust host、源码版本、运行时版本和摘要、命令、退出码、有效用例数、请求协议、脱敏认证布尔值及已执行分支。实际推理请求为零时，协议和认证记为不适用。

本轮未执行 Cargo、编译、单测、红绿灯、原生回环或真实账户验收。每个架构的实际用例数为 0，退出码、请求协议和认证均待取证。
