# Kimi Code CLI · Windows 模型连接静态记录

任务 44 的生产合同支持两种架构的固定安装与发现，入口为 `kimi.exe acp`。安装树复用私有 DACL、重解析点检查、PE 架构和文件摘要校验。两种架构的 `session_model` 与 `cli_local` 启动资格均为关闭。以下版本与摘要来自固定合同，待原生主机回读。 [前序任务 44](../../windows/kimi.md) · [Windows 制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/kimi.json)

| 原生 Rust host | 2.5.0 固定入口 | 原版 EXE SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `config/acp-runtime/windows/kimi-2.5.0-x86_64/kimi.exe` | `64e671880ab416e952523da4cf008572597c3f471ca927d0d1d4c0ba4b989268` |
| `aarch64-pc-windows-msvc` | `config/acp-runtime/windows/kimi-2.5.0-aarch64/kimi.exe` | `78a74c05bf11f62e9f87b3fabed8e03dfe3eeeabc27151d856d81159ea188c05` |

共享提交 `5fe52fb082` 将旧 `stream_inner` 对绑定连接的统一拒绝改为按平台资格与实际协议准入。Kimi 正式分派按模型配置选择客户端协议。Messages、Chat 和 Responses 分别写入 `anthropic`、`openai` 和 `openai_responses`。会话配置将模型固定到私有中继，TOML 仅保存中继令牌的环境变量名。当前 Kimi 私有历史目录校验只支持 Unix，Windows 启动 profile 的私有目录分支只接入 GLM。受管启动待接入现有 Windows 私有目录、文件与进程隔离，并证明中继令牌无法传给 MCP、终端和其他子进程。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Kimi 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kimi.rs) · [启动 profile](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

| 场景 | 两架构的静态预期 | 回环推理请求预期 |
| --- | --- | --- |
| 合成 API key，Messages → Messages | 成功建立并选中连接，随后在 `session_model` 选模阶段以 `UnsupportedCli` 拒绝。 | 0 |
| 合成 API key，Chat → Chat | 同样在选模阶段拒绝。两项原生供应商对照均独立于 ChatGPT 登录。 | 0 |
| ChatGPT GPT-6.1 Sol，Responses → Responses | 当前本机授权入口在连接阶段返回 `unsupported model connection method`。Windows 原生登录和受管启动就绪后，再按 Responses 路由与账户合同补验。 | 0 |
| 独立 `cli_local` | 安装合同在启动前拒绝。接通后以私有 `KIMI_CODE_HOME` 和获授权本机配置复验原生客户端。 | 待验 |

Kimi Code 独立供应商方法为 `kimi-code-key`。国内部署固定到 `https://api.kimi.com/coding/v1`，国际部署固定到 `https://api.kimi.ai/coding/v1`。模型、限制和协议取自对应账号目录。已有独立网关用例检查国内 Messages、国际 Chat、所选区域认证和错误部署拒绝，国内 Messages 上游在该用例中模拟拒绝，国际 Chat 模拟回复。此卡的通用 API key 夹具检查 ACP 选模门槛。区域真实账户和受管推理需另取回执。 [区域合同](../../../../../crates/vw-agent/src/provider/connections/kimi_code.rs) · [区域网关用例](../../../../../crates/vw-agent/src/provider/connections/kimi_code_tests.rs) · [ChatGPT 本机门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

## 统一回归

预登记的 `acp_bound_windows_kimi` 读取独立双架构夹具。共享运行器目前通过普通目录复制安装树，任务 136 需在复制前用现有私有目录入口创建 `config/acp-runtime/windows`，使暂存制品通过生产发现。以实际原生版本和摘要回读为准，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向保留表中相对路径的无凭证安装树。独立 Rust 测试每架构预期 2 项，端到端过滤每架构预期精确命中 1 项，包含表中的三个绑定场景。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/kimi.json) · [预登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共享运行器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 协议与门槛测试](../../../../../crates/libs/llm-runtime/tests/acp_kimi_windows.rs)

前序深度探针已同步当前选模拒绝文案。安装、原版握手和模型来源门槛得到预期结果后，深度探针仍报告 `kimi_windows_model_launch_unavailable`。 [探针](../../../../../scripts/acp_windows/kimi.py) · [探针回归用例](../../../../../scripts/tests/test_kimi_windows_probe.py)

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p test_kimi_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent kimi --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --test acp_kimi_windows
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_kimi -- --ignored --exact --nocapture
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support model_connection_kimi_code_gateway_routes_selected_account -- --exact
```

受审启动接通后，从正式聊天入口补验 Messages 两轮实际回复、工具调用与结果的同一 ID、取消结束上游流，以及错误来源或撤权后零新增推理请求。独立 `cli_local` 按任务 44 复验私有配置、原版进程和重启恢复。每个架构分别留存实际 OS、Rust host、源码版本、制品版本与摘要、命令退出码、命中数、实际分支、请求协议及脱敏认证布尔值。实测推理零请求时将协议与认证记为不适用。回环与获授权真实账户分别留存。

本轮 Cargo 检查、编译、测试、红绿灯、Windows 原生回环与真实账户均未执行，实际用例数为 0，运行回执待验。
