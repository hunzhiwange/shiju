# Amp ACP Linux 模型连接静态记录

| 原生 Rust host | 固定安装制品 | 回环与获授权账户 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `amp-acp@0.12.0` 与 `@sourcegraph/amp@0.0.1778732631-gc5875c`，Linux v6 | 均待原生验证 |
| `aarch64-unknown-linux-gnu` | `amp-acp@0.12.0` 与 `@sourcegraph/amp@0.0.1778732631-gc5875c`，Linux v6 | 均待原生验证 |

两个架构使用同一份固定 JavaScript 入口和 ThreadWorker 包，分别依赖目标机的原生 Node。正式发现入口为 `config/acp-runtime/amp-acp-0.12.0-model-source-linux-v6/node_modules/.bin/amp-acp`，固定参数为空。夹具核对正式发现、固定版发现及入口目标的 SHA-256，预期值为 `d56eae64eb5cf820fd6ea982e8298cedca182a1b52fe104965ee89fa19ed40c9`。前序任务已提供安装和私有状态目录校验，仍缺两个架构的实际安装回读和正式网关至 Worker 的回执。 [Linux 制品契约](../../../../../patches/acp-model-source/amp-acp/linux-runtime.json) · [前序 Linux 验收与探针](../../mcp-acceptance/linux/amp-acp.md)

旧聊天流在发现绑定连接时统一拒绝，共享提交 `5fe52fb082` 改为按受审适配器和连接准入。正式 Linux 分派尚无 Amp 的 `session_model` 驱动。选模先校验平台模型来源，再查所选模型。独立夹具复用已登记的 `acp_bound_linux_amp_acp`，在两个架构分别通过正式网关配置回环连接并提交选模。两个分支均预期返回 `UnsupportedCli` 对应的现有反馈，断言上游推理请求数为零。 [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [网关选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/amp-acp.json)

- **Messages API Key**。ThreadWorker 使用 Messages，协议与绑定供应商匹配。启动配置要求工具能力。Worker 使用会话私有的桥接令牌，受管桥以精确模型和中继令牌请求私有中继的 `/v1/messages`。正式平台准入及隔离具备后，补正式聊天的两轮回复、同一工具调用 ID 与结果回放、取消，以及撤权后零新增推理请求。前序探针从固定制品直接启动候选 ACP，用回环验证 Worker，该分支也待实际运行。 [Amp 启动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/amp_acp.rs) · [ThreadWorker 控制桥](../../../../../patches/acp-model-source/amp-acp/local.mjs)
- **ChatGPT GPT-6.1 Sol**。客户端固定使用 Messages，连接上游为 Responses。当前绑定连接准入要求原生协议路由，未提供 Messages → Responses 转换能力；Linux 夹具预期先命中平台限制。平台准入具备后，另验协议拒绝和零推理请求。 [绑定连接协议准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)
- **`cli_local`**。受管 Amp 未声明本机模型来源。复用前序探针检查网关选模拒绝、ACP 初始化无登录方法及原生模型配置被拒绝。该对照不需要真实账户，两个架构的拒绝回执待补。 [前序探针](../../../../../scripts/acp_skill_coexistence/amp_acp_linux_acceptance.py)

## 统一回归

本轮未运行 Cargo、单元测试、红绿灯或实机验收。两个 GNU 原生主机分别执行 `rustc -vV`，核对原生 Node、安装版本和制品摘要，并将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向按夹具路径摆放的无凭据受管安装树。绑定用例预期每个架构命中一项，包含两条选模拒绝断言。记录源码版本、宿主、实际摘要、命令、退出码、命中数与执行分支。零请求分支的实际请求协议和认证布尔值填不适用；正向分支取得原生证据后再记录实际协议与脱敏认证布尔值。真实账户回执仅在获授权环境单独收集。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_amp_acp -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_amp_acp_
```
