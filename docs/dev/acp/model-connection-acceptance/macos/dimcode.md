# DimCode macOS 模型连接静态记录

ARM64 制品记录基于 `d93a7588e6`。Intel 补查基于 `502b2e54c0`，使用任务 136 在 `20f8c0ed88` 引入的无制品拒绝夹具。

| 原生目标 | 当前制品与门控 | 待验分支 |
| --- | --- | --- |
| `aarch64-apple-darwin` | DimCode 0.5.28 的受审 v3 入口为 `config/acp-runtime/dimcode-0.5.28-model-source-v3/dim`，参数为 `acp`。缓存入口识别为 ARM64 Mach-O，SHA-256 `3bdc0e2ab4b04cfe366a0df3b5c997ae594816466d3a556e75176d3d9d14ebec` 与合同一致。 | 原生 Chat 两轮工具请求的字段比对。官方订阅的跨轮会话恢复。 |
| `x86_64-apple-darwin` | 受管安装合同指向 Darwin ARM64。当前门控拒绝 `session_model`，允许 `cli_local`。 | 无制品夹具验证 API key 与回环 ChatGPT 连接均在选模阶段被拒绝，预期各有零推理请求。绑定连接正向验收仍缺 Intel 受审制品与启用依据。 |

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [能力门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [历史制品与协议回执](../../skill-coexistence/dimcode.md)

共享选模按原生协议、文本、流式与工具能力检查路由，macOS 的绑定启动另校验受审可执行入口。DimCode 把请求中继令牌写入私有 `DIMCODE_HOME`，通过 `/v1/chat/completions` 请求选中的模型。macOS ARM 的订阅中继要求已绑定的官方 OpenAI Token Sharing 和流式 Responses，按连接修订隔离并回放工具结果所需的加密推理项。ARM64 回环夹具检查原生 Chat 请求，以及缺少工具调用能力的订阅模型在选模阶段拒绝、推理请求为零。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [启动核验](../../../../../crates/libs/llm-runtime/src/acp/model_source/mod.rs) · [驱动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/dimcode.rs) · [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/dimcode.json)

Intel 夹具先通过真实网关建立并选中供应商连接，再请求 `PUT /session/{id}/acp-model-source`。生产入口在解析模型、检查协议和准备 ACP 启动前调用来源能力校验，两条连接均预期返回 `UnsupportedCli`。共有验收入口断言拒绝状态与错误文本，同时检查回环推理端收到零请求。这两个 Intel 场景不需要 ACP 可执行文件。 [来源校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [真实网关断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

第二轮继续使用同一个网关会话，用首轮 `read` 的调用 ID 和结果检查上下文。受管启动为每次请求分配并回收私有目录，受审制品从 `DIMCODE_HOME/dimcode.sqlite` 加载会话。历史回执也曾出现 `session/resume` 和 `session/load` 找不到会话。统一回归需确认当前首轮成功时第二轮能否加载同一会话。若复现恢复失败，先定位原生会话存储与请求私有 Provider 的分离点，再校验重建后的选中连接和撤权；原生会话历史与中继凭据须分别保管。 [会话请求](../../../../../crates/libs/llm-runtime/src/acp/request.rs) · [历史恢复失败](../../skill-coexistence/dimcode.md#网关探针)

两种架构的 `cli_local` 独立对照待提供对应架构入口和隔离的 DimCode 配置。

2026-12-07 在 ARM64 开发网关用 `openai/gpt-6.2-sol` 完成真实订阅编辑器任务。流式中继的工具结果与加密推理项回放通过定向验证，隔离回环验证了缺少工具能力时的拒绝。原生 Chat 回环仍在上游请求字段比对失败，订阅正向回环仍卡在原生会话恢复。 [订阅回执](../../ACP验收.md#dimcode-回执openai-订阅)

## 统一回归入口

在目标机先以 `rustc -vV` 记录原生 host。Apple 芯片将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的受审安装树。Intel 无制品场景直接使用同一入口。每种架构预期命中 1 项，包含两个隔离场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_dimcode -- --ignored --exact --nocapture
```

Intel 门控用例预期命中 1 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib dimcode_macos_intel_limits_model_sources_to_cli_local
```

原生回执记录 OS、Rust host、源码版本、退出码和实际命中数。Apple 芯片另记录制品版本与摘要、请求协议、脱敏认证布尔值、两轮及同 ID 工具结果、取消和撤权后的推理计数。Intel 记录两条连接的选模拒绝及零推理请求。
