# Qwen Code Linux 模型连接静态记录

2026-12-02 核对仓库源码与制品合同。本轮未运行 Cargo 检查、编译、单测、红绿灯、回环或实机验收，实际命中 0 项。两种原生架构的 Rust host、Node.js 和 Qwen 版本、退出码、推理请求计数、认证布尔值及真实账户结果均待采集。

| Rust host | 固定版本与架构制品 |
| --- | --- |
| `x86_64-unknown-linux-gnu` | Qwen Code 0.26.7、Node.js 22+、x64 Landlock、ripgrep 和 OpenTUI |
| `aarch64-unknown-linux-gnu` | Qwen Code 0.26.7、Node.js 22+、ARM64 Landlock、ripgrep 和 OpenTUI |

正式安装从固定 npm 包应用 v2 模型来源补丁和 Linux 守卫覆盖。两种架构都用 `qwen-0.26.7-model-source-linux-v2/qwen-acp.mjs --acp`，启动器的仓库 SHA-256 为 `6101c46cfebba3a92f125e54e068b2c07ae5c406f8d0744787bf6bc0635279dc`。发现阶段核对启动器、补丁后的包树及本架构 ELF 文件。夹具用 `installed` 检查这个固定入口，安装配置沿用任务 40 的隔离流程。 [制品合同](../../../../../patches/acp-model-source/qwen/linux.json) · [正式启动器](../../../../../patches/acp-model-source/qwen/launch-linux.mjs) · [Linux 安装与隔离](../../mcp-acceptance/linux/qwen.md)

## 模型来源与回归用例

- Qwen 客户端协议固定为 Chat Completions。共享提交 `5fe52fb082` 移除了旧流入口的绑定连接统一拒绝。Linux 的固定入口当前用于 `cli_local`，注册表没有该入口的宿主受管启动分支。Linux 守卫覆盖要求受管启动具备可信私有父进程、已附加的宿主工具守卫和关联当前 ACP 会话的 prompt 上下文。已有启动器只接受单个 `--acp` 或 `--version` 参数。Linux `session_model` 继续受平台门控。 [生产分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Linux 注册表](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/qwen.rs) · [守卫覆盖](../../../../../patches/acp-model-source/qwen/apply-linux.py)
- 受管配置固定 OpenAI Provider、会话模型别名和私有回环 `/v1`，给子进程传入会话中继 bearer。v2 补丁在主内容生成器创建和辅助生成配置解析时统一使用固定认证及生成配置，`extra_body.model` 指向所选模型。Linux 上的这条绑定路径需在宿主守卫接线并获得原生回执后验证。 [Qwen 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs) · [v2 补丁](../../../../../patches/acp-model-source/qwen/patch.json)
- 两种架构分别使用真实网关选模、合成 API key 或回环 ChatGPT 授权。API key 的上游协议为 Chat，ChatGPT GPT-6.1 Sol 的上游协议为 Responses。两个分支均预期在 `PUT /session/{id}/acp-model-source` 返回现有平台拒绝，推理上游零请求。平台门控先于协议检查，所以现有用例只预期平台拒绝。即使有独立的 ChatGPT 授权，当前绑定路由合同也要求 Qwen 原生 Chat 路由，Responses 型连接缺少适配路由。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/qwen.json) · [选模顺序](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定协议合同](../../../../../crates/libs/llm-runtime/src/prompt.rs)
- 正向 `cli_local` 对照沿用任务 40 的纯净 Qwen HOME、原生 OpenAI Provider 配置和回环 Chat 上游。探针已有多轮、原生权限及工具调用 ID、取消后续轮和网关重启后恢复覆盖，本轮没有运行。绑定 Chat 的两轮和同一工具 ID 及结果回放、主辅助请求的模型与认证、取消和撤权均待原生受管路径具备运行条件后验证。真实账户需单独收集已授权回执。 [Linux 原生对照探针](../../../../../scripts/acp_skill_coexistence/qwen_linux_acceptance.py)

## 统一回归

在两种非 root 的 Linux GNU 原生主机分别执行 `rustc -vV`。准备无凭据安装树，按夹具保留完整 `config/acp-runtime` 制品目录，将同架构 Node.js 22+ 放入树内的 `bin/node`，并把 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该树。原生正向对照使用上述 Linux 安装验收命令和独立原生配置。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_qwen_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_qwen -- --ignored --exact --nocapture
```

每种架构预期命中 2 个驱动单测和 1 项集成用例，集成用例含两个独立选模分支。分别保存实际 OS、Rust host、运行时版本及摘要、源码版本、命令、退出码、有效断言数与脱敏回执。若选模拒绝且推理请求为零，实际请求协议和认证布尔值记为不适用。红灯未执行，旧拦截依据见共享提交，当前对照结果待回归。
