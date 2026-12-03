# Qwen Code Windows 模型连接

任务 134 静态复核，2026-12-03。前序提交 `103ce6f7f6` 已接入 x64 原版 0.26.7 的 `reviewed` 固定 ZIP 安装与发现，固定 1,418 个文件并返回受审 Node 与绝对 JS 参数。ARM64 仍为 `pending`，缺包含原生搜索工具及完整实际依赖的受审固定 ZIP。两个模型来源保持关闭，安装与发现不证明可聊天。 [任务 50 回执](../../windows/qwen.md) · [Windows 制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.json)

| 原生 Rust host | 候选 0.26.7 与启动方式 | 候选 Node 22.23.4 文件 SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 官方 ZIP 内 `qwen-code/node/node.exe qwen-code/lib/cli-entry.js --acp --experimental-skills` | `dccc52de28d8df2ee22d2062424f8c563070d95d8ad70c54c4bf01d590dec14f` |
| `aarch64-pc-windows-msvc` | 同版本 npm JS 与原生 Node 候选组合，启动参数为 `node.exe cli-entry.js --acp --experimental-skills` | `64d9f6e69b4703870e8cd30a3477127df8b683ea04feb03660e439396549042a` |

原版 `cli-entry.js` 的合同 SHA-256 为 `113efe4104a9fc66f507d34bfd6abbd896ceb77de47f4b468a0825a327fdc6a5`，静态补丁输出为 `89c392458627a27448ffaed32102554f0cb72a70f4ec1e60527fa56068afb387`。上表来自合同，原生架构、版本和摘要仍待回读。

共享提交 `5fe52fb082` 将旧流入口对 ACP 绑定连接的统一拒绝改为按平台、模型和协议准入。Qwen 正式分派的客户端协议固定为 Chat。共享驱动用私有设置固定 OpenAI Provider、会话模型别名和回环 `/v1`。补丁通过 `extra_body.model` 将主请求与辅助内容生成请求绑定到所选模型，并通过环境使用会话私有中继令牌。Windows 的完整 Node/JS 安装身份已由共享 `16d86e170a` 接通，历史目录 DACL 准备与固定管理员路径也已编写。正式 `session_model` 仍缺共享 Windows 私有启动 profile（当前只允许 GLM/Kimi）、Qwen 驱动对已核验 JS 首参数的支持及受管补丁安装。x64 生产合约交付原版 CLI，不能直接替代受管补丁运行时。`cli_local` 另缺 Node/JS 权限指纹和原版配置、信任/审批/撤权审核。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Qwen 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs) · [受审补丁](../../../../../patches/acp-model-source/qwen/patch.json)

| 场景 | 两架构的静态预期 | 推理请求预期 |
| --- | --- | --- |
| 合成 API key，`qwen3-coder-plus`，Chat → Chat | 网关创建并选中连接，`session_model` 选模按 `UnsupportedCli` 拒绝。该场景独立于 ChatGPT 登录。 | 0 |
| ChatGPT，`gpt-6.1-sol`，Chat → Responses | 当前 Windows 在连接阶段返回 `unsupported model connection method`。本机登录可用后，独立校验原生 Chat 路由准入，Responses 型绑定当前没有 Qwen 所需的原生 Chat 路由。 | 0 |
| 独立 `cli_local` | 当前生产准入拒绝。受审启动接通后，用私有原版配置复验。可选原版探针只记录版本和 ACP 握手。 | 待验 |

## 统一回归

预登记入口 `acp_bound_windows_qwen` 的双架构夹具继续使用 `runtime: null`，表示未提供可用于模型启动的运行时，不代表 x64 缺少安装制品。共享提交 `20f8c0ed88` 已让 `parse_card` 调用 `validate_prelaunch_rejections`，接纳只含连接或选模拒绝的无运行时卡；旧 `missing reviewed runtime metadata` 解析缺口已消除。本卡两种拒绝场景可独立进入正式网关回归，无需等待正向运行时。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/qwen.json) · [预登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共享运行器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

在两个原生 Windows 架构分别运行。驱动用例每架构预期命中 2 项。端到端入口每架构预期精确命中 1 项，包含独立的 API key 选模和 ChatGPT 连接拒绝。深度探针核对两个模型来源的拒绝，并按架构报告断点：x64 为 `qwen_windows_model_launch_unavailable`，ARM64 为 `qwen_windows_managed_node_entry_unavailable`。前序已有四个 `windows_qwen_` 历史目录/管理员路径用例，以及 Python 安装和探针用例，当前无需重复添加。 [驱动用例](../../../../../crates/libs/llm-runtime/tests/acp_qwen_windows.rs) · [深度探针](../../../../../scripts/acp_windows/qwen.py)

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p "test_qwen_windows*.py"
py -3 scripts/verify_acp_windows.py --agent qwen --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --test acp_qwen_windows qwen_windows_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_qwen_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qwen -- --ignored --exact --nocapture
```

拒绝场景、x64 安装/发现和历史目录安全分支实施已齐，待统一回归；正向连接继续受上述共享接线和制品输入阻塞。原生受管启动接通后，从正式聊天入口复验原生 Chat 正向拨通、两轮回复、工具调用和结果的同一 ID 回放、主辅模型及中继绑定、取消回收，以及错误来源和撤权时的零新增推理请求。分别留存合同拒绝、运行条件缺失、回环成功和获授权账户成功的回执。每种架构记录实际 OS、Rust host、源码与 CLI 版本、制品摘要、命令退出码、命中数、实际分支、请求协议和脱敏认证布尔值。实测零请求时将请求协议与认证记为不适用。

本轮 Cargo 检查、编译、单元测试、红绿灯、原生回环和真实账户验收均未执行，实际命中 0 项。
