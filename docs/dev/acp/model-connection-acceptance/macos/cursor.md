# Cursor macOS 绑定模型连接静态记录

2026-12-02。本轮编写回归夹具和门控单测。Cargo 检查、编译、单测、红绿灯和原生验收均待统一回归，实际测试数为 0。实际 OS、Rust host、运行时版本与摘要、退出码、推理计数和认证布尔值待采集。

| 原生目标 | 制品与准入 | 待验场景 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 Cursor `2026.11.11-b912975`，入口为 `cursor-2026.11.11-b912975-model-source-v6/dist-package/cursor-agent`，参数为 `acp`。合同归档 SHA-256 为 `2c60b58fb7d9a54c7cb9460f0cbb10d451d4af025d4451f252e5f1d956f8c66f`，入口 SHA-256 为 `2ccc9a8e167797641448b5e5c936f006ba137a2555f117f38c5eb76a5238a233`。 | 已选 API key 连接完成两轮 Chat，检查同 ID 的原生读取结果、取消和撤权。ChatGPT 登录通过网关将 Chat 转为 Responses，预期完成两轮、取消与撤权。 |
| `x86_64-apple-darwin` | 受管合同只列 Darwin arm64 制品。现有平台门控允许 `cli_local`，拒绝 `session_model`。 | 无受审制品的隔离环境验证 API key 和 ChatGPT 均在选模时按平台拒绝，夹具要求零推理请求。独立 `cli_local` 对照待原生客户端制品与获授权账户。 |

[受管制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [历史 ARM64 v6 回执](../../skill-coexistence/cursor.md) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/cursor.json)

旧流入口曾统一拒绝已绑定供应商连接。共享提交 `5fe52fb082` 按已审平台与所选连接协议检查准入，要求认证、流式文本和工具能力。Cursor 的客户端协议为 Chat。选定的 OpenAI 连接只提供 Responses 时，网关校验端点和鉴权后转换流式文本和工具请求。驱动要求受审入口、固定启动参数和回环地址，并将短期中继令牌写入私有模型配置。Cursor 只向回环 `/v1/chat/completions` 请求选定模型。会话历史保存在独立的会话目录，工具 ID 与结果由补丁写入原生历史。当前静态检查沿用既有生产门控。

[绑定选模](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台与协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [私有启动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/cursor.rs) · [原生历史与 Chat 请求](../../../../../patches/acp-model-source/cursor/session-model.cjs)

回环场景走正式网关、模型目录与中继，替换授权和推理远端。测试只准备合成的项目技能和附件。首轮断言工具目录公布原生 `read`，随后在工具后的同轮请求和同会话第二轮分别核对调用 ID 和附件标记。取消轮观察网关确认及推理断流，删除连接后再次请求，断言推理次数保持不变。历史共存记录包含原生读取与 MCP 的工具续接，当前绑定连接的两轮及撤权仍待验证。两种架构的 `cli_local` 需使用各自独立的原生配置和获授权账户。真实 API key 推理另行取回执。

## 统一回归

分别运行 `rustc -vV` 记录原生 host。Apple 芯片将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的暂存树，按夹具路径提供完整的受审 v6 文件。Intel 运行选模拒绝对照，无需启动适配器。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_cursor -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib cursor_macos_
```

绑定入口每个原生架构预期精确命中 1 项，包含两个隔离场景。驱动过滤在 Apple 芯片预期命中 1 项，Intel 预期命中 2 项。保留实际源码版本、退出码和命中数，以及脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。原生账户、绑定回环及合同拒绝分别收集回执。

Apple 芯片另验证夹具路径编码，预期命中 1 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support cursor_bound_skill_arguments_resolve_inside_isolated_workspace
```
