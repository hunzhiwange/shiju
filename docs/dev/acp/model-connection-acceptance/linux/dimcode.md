# DimCode Linux 模型连接静态记录

源码基线为 `1613fd28b3`。前序安装合同固定 DimCode 0.5.28 的两个 GNU 制品。正式安装先核验 npm 归档和补丁输入，随后校验补丁产物并原子发布。托管发现与启动使用当前架构的普通可执行文件、摘要和固定参数 `acp`。两种架构的入口均为 `config/acp-runtime/dimcode-0.5.28-model-source-v3/dim`。下表为固定清单的预期值。 [固定制品清单](../../../../../patches/acp-model-source/dimcode/linux-artifacts.json) · [Linux 注册表](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/dimcode.rs) · [前序 Linux 验收记录](../../mcp-acceptance/linux/dimcode.md)

| 原生 Rust host | npm 平台包 | 补丁后入口 SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `dimcode-linux-x64@0.5.28` | `7ea644d2cf48676875c57410be0febd00d6032a88d9b3b9cef4160a17afeb17b` |
| `aarch64-unknown-linux-gnu` | `dimcode-linux-arm64@0.5.28` | `00cf1e75208939bee617753398f550ea4ff39c3cb569b1dce081f0bd3629ee25` |

共享提交 `5fe52fb082` 将旧 `stream_inner` 对绑定连接的统一拦截改为按平台能力与协议检查。DimCode 的 Linux 注册类别仍为 `ReviewedLocal`，正式驱动分派没有 DimCode 的 Linux 受管入口。`cli_local` 使用 DimCode 原生配置，`session_model` 在正式网关选模阶段返回 `UnsupportedCli`，启动核验也会拒绝直接进入的受管请求。夹具用 `installed` 核对当前可发现的原生入口。 [选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [启动核验](../../../../../crates/libs/llm-runtime/src/acp/model_source/mod.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/dimcode.json)

- **原生 API key，Chat → Chat**。合成连接独立覆盖 Linux 选模门控，预期拒绝且回环推理上游零请求。受管正向仍待验证私有会话状态、请求间连接绑定与撤权。
- **ChatGPT，Chat → Responses**。合成 GPT-6.1 Sol 连接同样预期在选模阶段受平台门控拒绝，回环推理上游零请求。DimCode 的客户端协议为 Chat，共享转换表包含 Chat 到 Responses 的路径。当前 Linux 夹具停在平台准入，转换和 ChatGPT 连接的请求合同待受管路径具备原生证据后再验。 [驱动协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [转换规则](../../../../../crates/libs/model-transport/src/routing_selection.rs)
- **运行时重建**。共享驱动将精确原生模型 ID 和会话中继配置写入请求私有 `DIMCODE_HOME`，将工作区 Provider 覆盖与 Linux 项目 MCP 拒绝在启动前。后续若验证受管启用条件，须在同一网关会话跑两轮并复用工具调用 ID，确认结果回放、重建后的连接修订、取消和撤权后的零新增请求。请求私有目录内的 SQLite 会话能否跨重建恢复待原生验证。 [驱动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/dimcode.rs) · [历史恢复线索](../../skill-coexistence/dimcode.md#网关探针)
- **原生配置与真实账户**。沿用前序 `cli_local` 探针，以独立 DimCode 配置测试回环 Chat、会话隔离、取消后续轮及网关重启恢复。实际运行和授权账户回执分别待采集。 [前序探针](../../../../../scripts/acp_skill_coexistence/dimcode_linux_acceptance.py)

## 统一回归

本轮未执行 Cargo、单元测试、红绿灯、回环或真实账户验收。实际执行用例数为 0，进程退出码、请求协议和认证布尔值均待采集。两种 GNU 主机分别用 `rustc -vV` 核对原生宿主，用 `dim --version` 和 `sha256sum` 核对实际制品。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据安装树，每架构预计命中 2 项单元测试和 1 项端到端用例。端到端的两个独立连接场景均预期输出 `phase=selection rejected=true inference_requests=0`。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_dimcode_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_dimcode -- --ignored --exact --nocapture
```

回执记录实际 OS、Rust host、源码版本、制品版本与摘要、退出码、命中数及已执行分支。两项拒绝的预期推理请求数为零，此时请求协议和认证布尔值不适用。后续正向回环与获授权账户的实际请求分别记录协议和脱敏认证布尔值。
