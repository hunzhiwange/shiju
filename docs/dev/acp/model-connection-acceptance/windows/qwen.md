# Qwen Code Windows 模型连接

任务 134 静态记录，2026-12-02。两种架构的制品仍为 `pending`。前序任务 50 已固定原版候选与补丁输出，生产安装发现还缺少受审 Node 与绝对 JS 入口的绑定。两个模型来源保持关闭。 [任务 50 回执](../../windows/qwen.md) · [Windows 制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.json)

| 原生 Rust host | 候选 0.26.7 与启动方式 | 候选 Node 22.23.4 文件 SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 官方 ZIP 内 `qwen-code/node/node.exe qwen-code/lib/cli-entry.js --acp --experimental-skills` | `dccc52de28d8df2ee22d2062424f8c563070d95d8ad70c54c4bf01d590dec14f` |
| `aarch64-pc-windows-msvc` | 同版本 npm JS 与原生 Node 候选组合，启动参数为 `node.exe cli-entry.js --acp --experimental-skills` | `64d9f6e69b4703870e8cd30a3477127df8b683ea04feb03660e439396549042a` |

原版 `cli-entry.js` 的合同 SHA-256 为 `113efe4104a9fc66f507d34bfd6abbd896ceb77de47f4b468a0825a327fdc6a5`，静态补丁输出为 `89c392458627a27448ffaed32102554f0cb72a70f4ec1e60527fa56068afb387`。上表来自合同，原生架构、版本和摘要仍待回读。

共享提交 `5fe52fb082` 将旧流入口对 ACP 绑定连接的统一拒绝改为按平台、模型和协议准入。Qwen 正式分派的客户端协议固定为 Chat。共享驱动用私有设置固定 OpenAI Provider、会话模型别名和回环 `/v1`。补丁通过 `extra_body.model` 将主请求与辅助内容生成请求绑定到所选模型，并通过环境使用会话私有中继令牌。Windows 的 Node 与 JS 身份校验、私有 `QWEN_HOME` 及历史目录还需接入现有 DACL、重解析点和进程隔离后复验。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Qwen 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs) · [受审补丁](../../../../../patches/acp-model-source/qwen/patch.json)

| 场景 | 两架构的静态预期 | 推理请求预期 |
| --- | --- | --- |
| 合成 API key，`qwen3-coder-plus`，Chat → Chat | 网关创建并选中连接，`session_model` 选模按 `UnsupportedCli` 拒绝。该场景独立于 ChatGPT 登录。 | 0 |
| ChatGPT，`gpt-6.1-sol`，Chat → Responses | 当前 Windows 在连接阶段返回 `unsupported model connection method`。本机登录可用后，独立校验原生 Chat 路由准入，Responses 型绑定当前没有 Qwen 所需的原生 Chat 路由。 | 0 |
| 独立 `cli_local` | 当前生产准入拒绝。受审启动接通后，用私有原版配置复验。可选原版探针只记录版本和 ACP 握手。 | 待验 |

## 统一回归

预登记入口 `acp_bound_windows_qwen` 的双架构夹具使用 `runtime: null` 表示生产受审入口缺失。任务 136 需让共享运行器接纳 Windows 无受审制品的双阶段拒绝用例，限制在连接或选模阶段拒绝。当前解析器会在进入网关前报 `missing reviewed runtime metadata`。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/qwen.json) · [预登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共享运行器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

在两个原生 Windows 架构分别运行。驱动用例每架构预期命中 2 项。共享接线完成后，端到端入口每架构预期精确命中 1 项，包含独立的 API key 选模和 ChatGPT 连接拒绝。深度探针核对两个模型来源的拒绝，并继续报告生产启动断点 `qwen_windows_managed_node_entry_unavailable`。 [驱动用例](../../../../../crates/libs/llm-runtime/tests/acp_qwen_windows.rs) · [深度探针](../../../../../scripts/acp_windows/qwen.py)

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p test_qwen_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent qwen --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --test acp_qwen_windows
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qwen -- --ignored --exact --nocapture
```

原生受管启动接通后，从正式聊天入口复验原生 Chat 正向拨通、两轮回复、工具调用和结果的同一 ID 回放、主辅模型及中继绑定、取消回收，以及错误来源和撤权时的零新增推理请求。分别留存合同拒绝、运行条件缺失、回环成功和获授权账户成功的回执。每种架构记录实际 OS、Rust host、源码与 CLI 版本、制品摘要、命令退出码、命中数、实际分支、请求协议和脱敏认证布尔值。实测零请求时将请求协议与认证记为不适用。

本轮 Cargo 检查、编译、单元测试、红绿灯、原生回环和真实账户验收均未执行，实际命中 0 项。
