# CodeBuddy macOS 模型连接静态记录

源码基线为 `e444c83ff4`。本轮未执行 Cargo 检查、编译、红灯、绿灯、单测、原生运行或账户验收，实际执行用例数为 0。宿主、进程退出码、请求协议与认证布尔值待统一回归采集。

| 原生目标 | 固定制品与门控 | 夹具预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 使用受管 npm 包 `@tencent-ai/codebuddy-code@2.179.3` 的 v2 补丁安装树，入口为包内 `bin/codebuddy --acp`。历史 Darwin arm64 验收覆盖了该制品与 Chat。 | 原生 Chat API key 绑定经正式入口完成两轮、工具 ID 回放、取消和撤权。ChatGPT 的 GPT-6.1 Sol 绑定在选模阶段拒绝，推理请求为零。 |
| `x86_64-apple-darwin` | 夹具引用同一 npm 包入口及摘要，需单独准备 Intel 原生 Node 和对应安装树。当前生产门控只公布 `cli_local`。 | Chat API key 和 ChatGPT 都在选模阶段按平台门控拒绝，推理请求为零。Intel 的启动和本地来源隔离待原生对照。 |

夹具入口 SHA-256 `c8f736a33584a55d9d4c4cf5ac9785f582c5025e384034c73fb4a840901f2907` 来自仓库合约。本地 v2 制品缓存的入口、包元数据和三个 JavaScript 文件的 SHA-256 与合约一致。历史 arm64 记录覆盖 `session_model`、`cli_local` 和受管 v2 探针。当前绑定回环及 Intel 结果仍待采集。 [运行时合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [原生模型来源历史回执](../../../../shiju/acp-model-source/evidence/codebuddy.md) · [v2 制品历史回执](../../skill-coexistence/codebuddy.md)

共享提交 `5fe52fb082` 移除了旧聊天路径对绑定连接的统一拒绝。当前共享准入按驱动的原生协议及连接合同判定。CodeBuddy 的客户端协议固定为 Chat，合法的 `/v1/chat/completions` 绑定进入会话中继。当前绑定准入要求同协议，ChatGPT 的 Responses 端点预期被拒绝。静态核对未发现需要修改 CodeBuddy 生产驱动的缺陷，本轮沿用既有协议和平台门控。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议与平台门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

正向夹具用合成 API key 和显式声明工具、温度及输出上限的模型，将远端替换为回环。预期四个已认证的 Chat 推理请求，包括读取合成 `models.json`、回送相同工具调用 ID 和结果、同一会话续轮及挂起后取消。撤权后的请求预期在网关拒绝，上游请求总数应保持为四。启动仍通过私有配置目录、短期中继令牌和 `--setting-sources none` 隔离配置。主模型、快速、推理和子代理的覆盖变量及输出上限沿用现有驱动用例。辅助模型分支的实际请求和模型选项待原生核对。 [绑定连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/codebuddy.json) · [CodeBuddy 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy.rs) · [既有驱动用例](../../../../../crates/libs/llm-runtime/src/host_migration_21_tests/codebuddy.rs)

## 统一回归

在两种原生主机分别用 `rustc -vV` 核对宿主。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无账号资料的专用安装树。把受管 v2 安装放在其 `config/acp-runtime/codebuddy-2.179.3-model-source-v2` 下，原生 Node 放在 `bin/node`。按合约核对发布包与补丁后的摘要，记录 Node 架构和版本、入口的 `--version` 及退出码。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_codebuddy_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_model_source_codebuddy_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_codebuddy -- --ignored --exact --nocapture
```

首条命令预计在 Apple 芯片命中 1 项、在 Intel 命中 2 项。绑定回环命令预计各命中 1 项。保留 `acp-bound-runtime`、`acp-bound-result` 及实际退出码和用例数。用隔离的 CodeBuddy 本地配置另跑 `cli_local` 对照。仅在已获授权的私有环境补真实账户回执。
