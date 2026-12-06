# Hermes Agent macOS 模型连接静态记录

原有平台和安装边界以 `20f8c0ed88` 为基线。账户复验使用 macOS ARM 受管入口和连接绑定的 `openai/gpt-6.2-sol`。原生 API key 回环和 Intel 对照仍待执行。

| 原生目标 | 制品与门控 | 待验分支 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 Hermes Agent 0.19.0 v3 使用 Python 3.12 和 `bin/hermes acp`。注册表按 wheel 合约核对安装后的补丁文件。装有受审制品时公布客户端模型来源。 | API key 绑定经正式网关完成两轮 Chat、同 ID 工具结果回放、取消和撤权。OpenAI 官方订阅允许 Chat → Responses。非官方 Responses 端点在选模阶段拒绝。 |
| `x86_64-apple-darwin` | 编译目标门控只公布 `cli_local`。网关在处理选模请求时将 `session_model` 判定为 `UnsupportedCli`，此判断先于模型查找、协议判定和进程启动。 | 无制品夹具覆盖 Chat API key 和 ChatGPT 连接，二者均预期在选模阶段按平台拒绝，且推理上游零请求。Intel 原生启动与 `cli_local` 隔离对照仍需对应制品。 |

夹具锁定历史 Apple 芯片 v3 入口摘要 `e66a196bceb0124acc9979a4187c8af49dbc48cb8c1cc67b482dfa32b9b33beb`。源 wheel 合约摘要为 `bd0bac012aee38a60894781f4597dc29ee7bedb3448540249921f10d3bef327f`。历史 v3 回执覆盖同一 Chat 入口以及受限原生技能和会话恢复。 [受管制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [历史 v3 回执](../../skill-coexistence/hermes.md)

共享提交 `5fe52fb082` 移除了旧聊天路径对已绑定供应商连接的统一拒绝。当前选模检查受审安装和模型的原生协议、文本、流式及工具能力。Hermes 使用 `/v1/chat/completions`，允许合成 API key 绑定选中的 Chat 模型。Darwin arm64 的受管启动可经官方 token sharing 中继连接 Responses。网关在订阅连接内保存必要的加密推理和工具历史，转换前核对工具结果中的函数名与调用 ID，并将非流式辅助调用的上游 SSE 转回 Chat JSON。负向夹具使用非官方 Responses 端点验证选模拒绝和零推理请求。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [客户端协议和平台门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

Intel 的两个负向场景先通过网关创建并选中合成连接，再向 `PUT /session/{id}/acp-model-source` 提交选模。共享套件检查 HTTP 拒绝、生产错误文案及回环推理计数为零。Intel 单测用同一来源校验函数断言 `session_model` 被拒绝、`cli_local` 通过能力检查。 [来源校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [网关验收断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

正向夹具使用明确支持温度和工具的合成模型。驱动为主模型、辅助任务和委派生成私有路由，启动时追加 `--session-model-binding`，将所选连接授权留在网关侧。夹具沿用 `full_access=false` 和原生只读沙箱，仅预置合成工作区技能。首轮通过 `skill_view` 取得标记，检查当轮和续轮重放相同工具调用 ID 及结果。第三轮等待上游流后取消，再撤权并断言推理请求数仍为四。机器管理配置冲突、辅助请求是否触发以及套件能否准确捕获四个流式请求一并留待原生核查。 [Hermes 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/hermes.rs) · [只读沙箱](../../../../../crates/libs/acp-client/src/client/hermes_sandbox.rs) · [绑定连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/hermes.json)

## 统一回归入口

在两种目标机分别以 `rustc -vV` 核对原生 host。Apple 芯片将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据安装树。按夹具路径放入受审 v3，并提供与该架构匹配的 Python 3.12 及依赖。测试会复制运行时，入口和解释器链接需要在复制树内可解析。运行前核对本机 Python 架构、版本、`hermes acp --version` 的退出码和入口摘要。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_hermes_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_hermes -- --ignored --exact --nocapture
```

单测过滤预计 Apple 芯片命中 1 项、Intel 命中 2 项。两种架构的绑定命令预计各命中 1 项，各含两个隔离场景。Intel 的绑定命令无需设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。原生回执保存 OS、Rust host、源码版本、命令、退出码、实际用例数及脱敏的 `acp-bound-runtime`、`acp-bound-result`。Apple 芯片另记录制品版本与摘要、请求协议和认证布尔值。

两种架构的 `cli_local` 分别使用隔离的 Hermes 原生配置补对照。已有 Darwin arm64 的历史来源回执，本轮未复跑。真实供应商账户仍待获授权后单独采集。 [历史模型来源回执](../../../../shiju/acp-model-source/evidence/hermes.md)
