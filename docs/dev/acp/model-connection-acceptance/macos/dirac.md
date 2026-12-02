# Dirac · macOS 绑定模型连接

2026-12-02 静态核对。本轮未执行红灯、绿灯、单元测试或原生验收，实际运行测试数为 0。两种架构的 Rust host、Node 和 CLI 实际版本、进程退出码、请求协议及认证布尔值均待采集。真实账户待独立验收。

| 原生 Rust host | 固定制品与当前门控 | 回归预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 npm `dirac-cli@0.5.24` 和 `@modelcontextprotocol/sdk@1.32.2`，宿主修订为 `dirac-0.5.24-model-source-v2`。入口 `node_modules/.bin/dirac` 指向 `dist/shiju-dirac.mjs`，摘要为 `abbc5f72264b5bf4da8692a93bdcc27e4490d95a9a230632885d77da8fed2096`。绑定启动核对制品。 | API key 的原生 Chat 回环预期完成两轮、原生读工具回放、取消和撤权。Responses 型 ChatGPT 连接预期在选模阶段按协议拒绝，推理零请求。 |
| `x86_64-apple-darwin` | 原版 npm 发行物的 JavaScript 入口 `dist/cli.mjs` 可用于本地 CLI 对照，仓库本地缓存副本摘要为 `c88e043f590a520da3345050e32bbe6930a68cefad60945ef4a7d14648217429`。Intel 缺少受审绑定运行时回执，通用托管安装及客户端模型能力门控仅覆盖 Darwin arm64。 | API key 和 ChatGPT 均预期在选模阶段按平台拒绝，推理零请求。Intel 原生 Node 与独立 `cli_local` 路径待验。 |

[受审制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [安装和注册](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [平台门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [历史 arm64 v2 回执](../../skill-coexistence/dirac.md)

共享修复 `5fe52fb082` 将旧流入口的统一拒绝改为按正式适配器、活动模型、工具能力和连接的原生协议准入。Dirac 将显式 Provider 变量指向本地 Chat 中继，绑定令牌放入 `DIRAC_API_KEY`，并通过 `DIRAC_DIR`、`DIRAC_DATA_DIR` 和 `--config` 选择会话私有的 0700 目录。网关负责上游认证，启动配置释放时撤销中继令牌。当前绑定选模要求原生协议匹配，因此夹具中的 Responses 型 `gpt-6.1-sol` 与 Dirac 的 Chat 协议不兼容。

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Dirac 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/dirac.rs) · [启动配置的生命周期](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

固定版 Dirac 的 OpenAI 兼容客户端携带 `reasoning_effort`，正向模型夹具显式声明推理能力。回环用真实网关、受管 ACP 和无凭据工作区。首轮预期读出合成 `models.json`，检查匹配的 Chat 工具调用 ID 和结果内容，再由 `respond` 返回标记。第二轮在同一会话检查该工具历史并返回第二个标记。第三轮保持上游流打开并由网关取消。撤权后要求原会话调用被拒绝，且推理计数不再增长。消息回放、完成和取消形态、撤权错误文本等待原生回执核对。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/dirac.json) · [正式网关回归入口](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs) · [Dirac 本地模型来源历史记录](../../../evidence/acp-onboarding-dirac.md)

## 统一回归

在两种原生主机上分别以 `rustc -vV` 确认 host，并记录 `dirac --version`、Node 版本及制品摘要。将无凭据的专用目录设为 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。Apple 芯片暂存完整 v2 安装树并保留相对 npm 入口链接。Intel 将 `bin/dirac` 指向同一暂存树内的原版文件并保留相对路径。需要 Node 时使用与目标架构匹配、兼容固定包的 `bin/node`。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_dirac -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_dirac_
```

端到端入口预期各命中 1 项、2 个隔离场景。单元测试预期 Apple 芯片 3 项、Intel 4 项。记录实际源码版本、原生 host、退出码、命中数以及脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。获授权的真实账户和原版 `cli_local` 使用独立私有配置补验。
