# GitHub Copilot Linux 模型连接静态记录

源码基线为 `146693a3a4`。Linux 深度接入任务 13 固定 GitHub Copilot 1.0.105。安装器校验平台 npm 包与提取载荷，注册表通过 `copilot-1.0.105-model-source-linux-v3/node_modules/.bin/copilot` 发现入口，以 `--acp --stdio --no-auto-update` 启动原生 `cli_local`。夹具校验该相对链接指向的 `embedded/index.js`，两种架构的固定入口 SHA-256 均为 `19f4cb854302397bdd880f5cde12ed069d373a630dce3f09a60e62b8ac8fcc4c`。下表列出的平台包摘要来自制品清单，原生安装后的实报版本与摘要待分别采集。 [前序验收](../../mcp-acceptance/linux/copilot.md) · [制品清单](../../../../../patches/acp-model-source/copilot/linux-artifacts.json)

| 原生 Rust host | 固定平台包 | 平台包内 SEA 可执行文件 SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `@github/copilot-linux-x64@1.0.105` | `3bd8bdc75670d7b4ec445725f6a5b9af66ee7ec49e6194646e4a40a0bc09091c` |
| `aarch64-unknown-linux-gnu` | `@github/copilot-linux-arm64@1.0.105` | `0e0bde8da81405c2e2bf76d072160c6ec74121721e0be5bbd08784af494d9a22` |

## 绑定连接

共享提交 `5fe52fb082` 替换了旧 `stream_inner` 对绑定连接的统一拒绝。当前 Copilot Linux 安装配置仅提供原生 CLI 发现，缺少受审的 Linux `session_model` 入口。正式网关在解析选定模型及准备中继前检查模型来源能力。双架构夹具通过已选连接分别提交 Chat API key、Messages API key、Responses API key 和 ChatGPT GPT-6.1 Sol，预期四种组合均在选模阶段返回 `UnsupportedCli`，并断言回环推理上游零请求。拒绝路径的请求协议和认证布尔值不适用。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [平台与协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/copilot.json)

共有驱动的 BYOK 配置根据供应商选用 Chat Completions 或 Anthropic Messages，并要求模型支持工具和 temperature。Copilot 的 OpenAI 协议分支明确拒绝 Responses。ChatGPT GPT-6.1 Sol 在 Linux 先命中平台门控，其 Responses 上游也超出当前驱动合同。缺少逐架构的受管隔离与授权回执，绑定连接的两轮回复、工具 ID 与结果回放、取消、撤权均待受审 Linux 启动路径建立后补验。 [BYOK 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/copilot.rs)

## 原生模型来源

已有 Linux 探针由正式网关走 `cli_local`，用隔离的 Copilot 配置指定独立回环 Chat 模型，并断言客户端候选端点零请求。正向探针包含两轮、工具调用 ID 和结果回放、审批、取消及重启恢复，均待逐架构执行。获授权的 GitHub 本机登录在单独的私有环境验收，仅留存脱敏状态。握手探针只记录广告的认证方式数量。 [原生 BYOK 对照探针](../../../../../scripts/acp_skill_coexistence/copilot_linux_acceptance.py)

## 统一回归

本轮未执行 Cargo 检查、编译、单元测试、红绿灯、原生回环或真实账户验收。两种架构实际执行用例数均为 0，原生 Rust host、退出码和认证结果待采集。各 GNU 主机先运行 `rustc -vV`，按前序验收准备无账户材料的固定安装树。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 设置为该暂存根，保留 `config/acp-runtime` 下的完整安装目录和内部相对链接，并备好原生 Node。每个架构预期命中 1 项绑定集成测试，覆盖四个选模拒绝场景。另按前序验收运行 `cli_local` 对照。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_copilot -- --ignored --exact --nocapture
```

按架构保存实际 OS、Rust host、适配器版本及摘要、源码版本、命令、退出码、有效用例数和脱敏的 `acp-bound-runtime`、`acp-bound-result`。回环和真实账户结果分别记录协议、认证布尔值及已执行分支。
