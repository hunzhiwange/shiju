# Cursor Linux 模型连接静态记录

本轮实际运行 0 项。Cargo 检查、编译、单元测试、红绿灯、回环及两种 GNU 原生主机和获授权账户验收均待回归。版本、路径和摘要来自前序任务 16 的固定制品合同。 [Linux 制品清单](../../../../../patches/acp-model-source/cursor/linux-artifacts.json) · [前序 Linux 验收](../../mcp-acceptance/linux/cursor.md)

| 原生 Rust host | `config/acp-runtime` 下的原版安装目录 | 官方归档 SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `cursor-2026.11.11-b912975-linux-x86_64-native` | `be01f42ad334f81d05a9992fcf060a52cc746f52cc451e849eb652146a6e3c91` |
| `aarch64-unknown-linux-gnu` | `cursor-2026.11.11-b912975-linux-aarch64-native` | `f068af64ed91b5304605976586f690579679f740a41f388091a6b3a2e776987c` |

两种架构的正式命令均为 `dist-package/cursor-agent acp`。启动脚本的合同 SHA-256 为 `2ccc9a8e167797641448b5e5c936f006ba137a2555f117f38c5eb76a5238a233`。正式发现校验私有安装目录和全部原版运行文件，要求模型桥文件缺席。候选补丁使用单独的安装树。 [正式安装与发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/cursor.rs)

共享提交 `5fe52fb082` 将旧聊天入口的统一拦截改为按绑定连接和驱动能力校验。当前 Linux 驱动表没有 Cursor 受管入口，`session_model` 在解析绑定模型和发放中继之前以 `UnsupportedCli` 拒绝。受管候选的协议为 Chat Completions，加工后的运行时通过私有 `model.json` 读取回环中继端点和会话令牌，并用会话独占目录保存历史。正式准入还缺两种原生架构的受审受管入口和网关隔离回执。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [私有配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/cursor.rs) · [候选模型桥](../../../../../patches/acp-model-source/cursor/session-model.cjs)

- **合成 API key，Chat → Chat**。当前预期在选模阶段以 `UnsupportedCli` 拒绝，回环推理请求数为零。受管入口具备原生回执后，补验两次回复、工具调用 ID 与结果在同轮和续轮的回放、取消，以及撤权后零新增请求。
- **合成 ChatGPT，Chat → Responses**。当前预期先命中同一平台门控，回环推理请求数为零。后续如开放受管入口，现有绑定连接合同仍要求原生协议，此组合预期在协议准入拒绝，需单独取证。 [绑定协议准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/cursor.json)
- **`cli_local` 与真实账户**。前序探针覆盖原版发现、握手、正式网关选模、本地全访问授权边界和会话 MCP 门控。后续在独立配置和数据目录中使用获授权的 Cursor 原生账号与自有模型，记录真实请求、续轮和取消。候选回环和真实账号分别取证。 [前序探针](../../../../../scripts/acp_skill_coexistence/cursor_linux_acceptance.py)

## 统一回归

分别在两种 GNU 原生主机运行 `rustc -vV`，并用正式目录中的 `cursor-agent --version` 与 `sha256sum` 核对版本和摘要。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据安装树，按夹具保留完整原版运行时。共享夹具按进程 umask 创建暂存目录，执行端到端命令时使用 `umask 077`，满足正式发现要求的 `0700` 私有目录模式。单元测试每架构预计命中 2 项，端到端入口预计命中 1 项并执行 2 个独立选模拒绝场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_cursor_
(umask 077 && python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_cursor -- --ignored --exact --nocapture)
```

记录实际 OS、Rust host、源码版本、运行时版本和摘要、命令退出码、有效测试数及已执行分支。两个拒绝场景分别预期输出 `phase=selection rejected=true inference_requests=0`，请求协议和认证布尔值填不适用。正向回环及真实账户仅记录实际协议和脱敏认证布尔值。
