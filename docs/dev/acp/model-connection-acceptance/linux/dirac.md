# Dirac Linux 模型连接静态记录

2026-12-02 静态核对。两个架构的红灯、绿灯、单元测试与实机验收均未执行，实际运行测试数为 0。原生 Rust host、Node 与 Dirac 版本、制品实测摘要、退出码、请求协议及脱敏认证布尔值待采集。获授权账户单独验收。

| 原生 Rust host | 固定运行时与架构制品 | 原生回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `dirac-cli@0.5.24`、MCP SDK `1.32.2`、Linux v3、x86_64 `shiju-rg` | 待统一回归 |
| `aarch64-unknown-linux-gnu` | `dirac-cli@0.5.24`、MCP SDK `1.32.2`、Linux v3、aarch64 `shiju-rg` | 待统一回归 |

固定命令为 `config/acp-runtime/dirac-0.5.24-model-source-v3/node_modules/dirac-cli/dist/shiju-dirac.mjs --acp`。两架构入口的清单 SHA-256 为 `27d509dc8f31a80c7f715a523c6b2c6da09292dd2148660c1d07ee0be977b286`。正式安装发现校验入口、相对 npm 链接、会话模块和架构对应的搜索助手。Linux 注册的 `discover_host` 为空，且 Linux 驱动分派无 Dirac 的 `session_model` 项。夹具以 `installed` 核对正式安装发现与入口摘要，能力单元用例覆盖绑定来源门控与独立 `cli_local` 能力。 [Linux 制品清单](../../../../../patches/acp-model-source/dirac/linux-artifacts.json) · [正式安装与发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/dirac.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

旧聊天入口对 ACP 绑定连接统一拒绝。共享修复 `5fe52fb082` 改走正式适配器能力和连接协议准入。当前 Linux 选模先检查平台能力，两个回环场景均预期返回 `UnsupportedCli`，断言上游推理请求为零。 [共享绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [网关选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/dirac.json)

- **Chat API key**。Dirac 的 OpenAI 兼容客户端使用 Chat Completions。绑定驱动使用 `DIRAC_PROVIDER=openai`、`DIRAC_MODEL` 与私有回环 `DIRAC_BASE_URL`，在权限为 0700 的会话目录设置 `DIRAC_DIR`、`DIRAC_DATA_DIR` 和 `--config`。`DIRAC_API_KEY` 接收启动中继令牌，配置释放时撤销该令牌。待 Linux 绑定启动与隔离取得原生证据后，补正式聊天两轮、同一工具 ID 和结果回放、取消及撤权后的零新增请求。 [Dirac 启动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/dirac.rs) · [启动配置生命周期](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)
- **ChatGPT GPT-6.1 Sol**。夹具供应商使用 Responses，Dirac 客户端仍使用 Chat。绑定准入要求原生协议匹配，Linux 当前首先命中平台拒绝。平台门控具备放行条件后，单独验证此组合的协议拒绝与零推理请求。 [绑定连接协议准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)
- **本机模型来源**。前序探针用隔离的 `DIRAC_DIR` 和 `DIRAC_DATA_DIR` 按原生 Chat 路径覆盖多轮、取消及恢复，另有固定制品直连 ACP 的私有模型候选。两架构的实际回环回执待补，真实供应商登录与凭据探测需获授权。 [前序 Linux 验收](../../mcp-acceptance/linux/dirac.md) · [Linux 探针](../../../../../scripts/acp_skill_coexistence/dirac_linux_acceptance.py)

## 统一回归

在两种原生 GNU 主机上分别执行 `rustc -vV`，核对 Node 与 Dirac 实际版本、入口和搜索助手摘要。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向按夹具路径暂存的无凭据安装树，保留 npm 相对链接和执行位。记录实际源码版本、原生 host、命令、退出码、命中数及脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。端到端入口预期各命中 1 项，包含 2 个独立选模场景。零请求分支的实际推理协议与认证布尔值填不适用。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_dirac -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_dirac_
```
