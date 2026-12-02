# Junie Linux 模型连接静态记录

| 原生 Rust host | Junie 26.11.2（4100.5）归档 | 清单中的入口 SHA-256 | 原生回执 |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `junie-release-4100.5-linux-amd64.zip` | `66d310525485f7f662532b9f9ed16203559d01ee6b0aecfac6dc69025667eecd` | 选模拒绝、原生回环和真实账户待验 |
| `aarch64-unknown-linux-gnu` | `junie-release-4100.5-linux-aarch64.zip` | `1b224ff2980c7b0ac994950d26af15496cc5f7d9ccde90468b19a010793de0dd` | 选模拒绝、原生回环和真实账户待验 |

正式安装入口为 `config/acp-runtime/junie-4100.5-linux-native-v1/junie-app/bin/junie`，参数为 `--acp=true`。注册表核对入口、应用和随包 JVM 的整树摘要与权限。前序任务 28 的隔离探针为 `cli_local` 写入私有 HOME 配置，选择 `custom:fixture`，设置 `brave: false`，禁用自动更新和默认 MCP 位置。该原生配置使用 `OpenAICompletion`，完整端点为 `/v1/chat/completions`。JetBrains 文档同时列出 `OpenAIResponses`、`Google` 和 `Anthropic` 自定义配置，并说明 `--acp` 启动 ACP 模式。当前 ShiJu Junie 驱动声明 Chat，模型的 Responses 元数据不改变客户端协议。 [固定制品清单](../../../../../patches/acp-model-source/junie/linux-artifacts.json) · [前序 Linux 记录](../../mcp-acceptance/linux/junie.md) · [官方自定义模型](https://junie.jetbrains.com/docs/custom-llm-models.html) · [官方 ACP 参数](https://junie.jetbrains.com/docs/parameters.html)

共享修复 `5fe52fb082` 用平台能力与连接协议检查替换了旧聊天入口的统一拦截。Linux Junie 尚无正式 `session_model` 驱动。受管启动依赖私有配置、固定模型回读、模型回环出站隔离以及同端口 MCP 的进程隔离。现有受管启动器依赖 Darwin 签名和 Seatbelt，Linux 双架构缺对应实现与原生回执。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Junie 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/junie.rs)

- API key 的 Chat → Chat 协议匹配。双架构夹具预期在正式网关选模阶段以 `UnsupportedCli` 拒绝，回环上游收到零推理请求。受管隔离补齐后再验两轮回复、同一工具调用 ID 与结果回放、取消及连接撤权后的零新增请求。
- ChatGPT GPT-6.1 Sol 的目标协议为 Responses。双架构当前预期先触发同一平台门控，回环上游收到零推理请求。平台准入后应复验协议门控，当前绑定选模仅接受原生协议匹配。
- `cli_local` 对照使用前序 Linux 探针，覆盖未获全访问时拒绝、两轮 Chat 请求、取消后继续和网关重启后恢复。原生模型配置、Safe 模式状态、Chat 请求与脱敏鉴权结果均待双架构回环确认。真实账户另以获授权环境取证。 [绑定连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/junie.json) · [原生隔离探针](../../../../../scripts/acp_skill_coexistence/junie_linux_acceptance.py)

本轮未运行 Cargo、单元测试或实机验收，实际 OS、Rust host、制品版本和摘要、退出码、有效断言数、请求协议及认证布尔值均待取证。统一回归时每种架构先运行 `rustc -vV`，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的对应正式安装目录树。绑定夹具应在 `umask 077` 下运行，因为公共入口重新创建目录，Junie 整树校验要求目录权限为 `0700`。集成过滤每架构预期命中一项，并检查两个选模拒绝场景。归档源码提交、实际退出码、命中数和脱敏回执。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_junie_
(
  umask 077
  python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_junie -- --ignored --exact --nocapture
)
```
