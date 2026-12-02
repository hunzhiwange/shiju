# Claude Code Linux 模型连接静态记录

Linux 深度接入任务 10 的生产注册表从本机发现 `claude-agent-acp`，支持独立配置的 `cli_local`。原生探针固定 ACP 0.26.0、SDK 0.2.96 和内嵌 Claude Code 2.1.96。夹具引用审查时固定的 npm `dist/index.js` 摘要，两种架构共用 JavaScript 入口，各自使用原生 GNU Node。实际宿主、安装版本及摘要均待分别回读。 [前序 Linux 验收](../../mcp-acceptance/linux/claude.md) · [制品校验](../../../../../crates/libs/acp-access-policy/src/access_policy/claude.rs)

| 原生 Rust host | 夹具入口 | 固定入口 SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `bin/claude-agent-acp` | `2859ccaa5ba91ed27b80614eae47399370015acbcbc7d01d1408c71f7964565d` |
| `aarch64-unknown-linux-gnu` | `bin/claude-agent-acp` | `2859ccaa5ba91ed27b80614eae47399370015acbcbc7d01d1408c71f7964565d` |

## 绑定连接

共享提交 `5fe52fb082` 替换了旧 `stream_inner` 对绑定连接的统一拒绝。Claude 客户端使用 Messages。正式选模先核对平台能力，再检查模型、绑定连接及协议。当前 Linux 驱动分派缺少已完成原生隔离验收的 Claude `session_model` 入口，两种架构均返回 `UnsupportedCli`。现有 GNU model-only 候选禁用工具和挂载，完成生产受管验收还需逐架构验证网关授权、工具往返及会话隔离。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [平台与协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [GNU 候选](../../../../../patches/acp-model-source/claude/README.md)

- Messages API key 的客户端与上游协议匹配。夹具预期在选模阶段因平台门控拒绝，回环上游收到零请求。受管链路的两轮回复、同一工具 ID 和结果回放、取消与撤权待 Linux 隔离通过后补验。
- ChatGPT GPT-6.1 Sol 连接的上游为 Responses。夹具预期当前先按平台门控拒绝，回环上游收到零请求。当前绑定授权合同要求驱动协议能直接使用绑定端点，Messages 至 Responses 的转换缺少该路径的合同支持。 [绑定连接准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/claude.json)
- `cli_local` 使用独立原生配置。前序探针提供回环 Messages、原生工具及结果 ID、续轮和取消的正向对照。实际执行分支和独立的获授权账户结果均待采集。现有驱动保留温度和工具要求、thinking 签名、辅助模型别名及企业策略校验。 [原生对照探针](../../../../../scripts/acp_skill_coexistence/claude_linux_acceptance.py) · [Claude 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/claude.rs)

## 统一回归

本轮未执行 Cargo 检查、编译、单元测试、红绿灯、原生回环或真实账户验收，实际执行用例数为 0。两种 GNU 主机分别使用 `rustc -vV` 确认实际宿主。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的暂存树，在 `bin/node_modules` 安装固定 npm 版本，使用 `--ignore-scripts --omit=optional` 保留 0.2.96 内置的 `cli.js` 路径。将原生 Node 放在 `bin/node`，以相对符号链接 `bin/claude-agent-acp` 指向 npm 包的 `dist/index.js`。按前序探针核对适配器、SDK 和引擎身份。每架构预计命中 3 项定向单测和 1 项端到端用例，后者包含两个选模拒绝场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_claude_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_claude -- --ignored --exact --nocapture
```

按前序验收文档另跑 `cli_local` 正向对照。归档实际 OS、Rust host、适配器版本及摘要、源码版本、命令、退出码、有效用例数和脱敏的 `acp-bound-runtime`、`acp-bound-result`。选模拒绝的请求协议和认证布尔值不适用，记录实际推理请求数。回环与真实账号分别记录协议、认证布尔值及执行分支。 [前序复跑入口](../../mcp-acceptance/linux/claude.md)
