# Dirac · macOS 绑定模型连接

2026-12-07 在 macOS ARM 开发网关验证了真实 OpenAI 订阅。受管 Dirac 0.5.24 通过 Chat → Responses 中继绑定 `openai/gpt-6.2-sol`，七次推理请求返回 HTTP 200，并在 Rue.js 工作区完成三个文件写入。[订阅回执](../../ACP验收.md#dirac-回执openai-订阅)

| 原生 Rust host | 固定制品与当前门控 | 回归预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 npm `dirac-cli@0.5.24` 和 `@modelcontextprotocol/sdk@1.32.2`，宿主修订为 `dirac-0.5.24-model-source-v2`。入口 `node_modules/.bin/dirac` 指向 `dist/shiju-dirac.mjs`，摘要为 `abbc5f72264b5bf4da8692a93bdcc27e4490d95a9a230632885d77da8fed2096`。绑定启动核对制品。 | API key 的原生 Chat 回环覆盖两轮、原生读工具回放、取消和撤权。ChatGPT 回环夹具验证缺工具能力时在选模阶段拒绝，推理零请求。 |
| `x86_64-apple-darwin` | 原版 npm 发行物的 JavaScript 入口 `dist/cli.mjs` 可用于本地 CLI 对照，仓库本地缓存副本摘要为 `c88e043f590a520da3345050e32bbe6930a68cefad60945ef4a7d14648217429`。Intel 缺少受审绑定运行时回执，通用托管安装及客户端模型能力门控仅覆盖 Darwin arm64。 | API key 和 ChatGPT 均预期在选模阶段按平台拒绝，推理零请求。Intel 原生 Node 与独立 `cli_local` 路径待验。 |

[受审制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [安装和注册](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [平台门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [历史 arm64 v2 回执](../../skill-coexistence/dirac.md)

Dirac 将显式 Provider 变量指向本地 Chat 中继，绑定令牌放入 `DIRAC_API_KEY`，并通过 `DIRAC_DIR`、`DIRAC_DATA_DIR` 和 `--config` 选择会话私有的 0700 目录。网关负责上游认证，启动配置释放时撤销中继令牌。Apple 芯片上已绑定的官方 OpenAI Token Sharing 连接可将 Dirac 的 Chat 请求转换为 Responses，沿用模型工具能力和推理强度校验。

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Dirac 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/dirac.rs) · [启动配置的生命周期](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

固定版 Dirac 的 OpenAI 兼容客户端携带 `reasoning_effort`，正向模型夹具显式声明推理能力。macOS ARM 原生网关夹具命中 1 项，两个隔离场景均通过。API key 的 Chat 回环完成两轮，读工具结果按原调用 ID 回放，第三轮取消及撤权后拒绝通过，共 4 次推理请求。订阅夹具在选模阶段拒绝缺少工具能力的模型，推理零请求。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/dirac.json) · [正式网关回归入口](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs) · [Dirac 本地模型来源历史记录](../../../evidence/acp-onboarding-dirac.md)

## 统一回归

在两种原生主机上分别以 `rustc -vV` 确认 host，并记录 `dirac --version`、Node 版本及制品摘要。将无凭据的专用目录设为 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。Apple 芯片暂存完整 v2 安装树并保留相对 npm 入口链接。Intel 将 `bin/dirac` 指向同一暂存树内的原版文件并保留相对路径。需要 Node 时使用与目标架构匹配、兼容固定包的 `bin/node`。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_dirac -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_dirac_
```

端到端入口预期各命中 1 项、2 个隔离场景。单元测试预期 Apple 芯片 3 项、Intel 4 项。记录实际源码版本、原生 host、退出码、命中数以及脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。获授权的真实账户和原版 `cli_local` 使用独立私有配置补验。
