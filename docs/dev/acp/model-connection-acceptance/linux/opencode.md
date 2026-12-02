# OpenCode · Linux 模型连接

本轮完成静态核对和用例编写。x86_64 与 aarch64 均待原生回归。未执行 Cargo、单元测试、实机验收或真实账号请求，暂无退出码、命中数、实际协议和认证布尔值。

## 制品与会话边界

任务 36 的托管入口为 `config/acp-runtime/opencode-1.19.5-model-source-linux-v1/node_modules/opencode-ai/reviewed/opencode`，固定参数为 `acp`。x86_64 使用 `opencode-linux-x64-baseline`，aarch64 使用 `opencode-linux-arm64`。正式发现校验对应 ELF 架构及补丁后 SHA-256。夹具使用 `installed` 验证正式启动入口和摘要，因为此 Linux 安装档的 `discover_host` 为空。夹具里的摘要为安装清单预期值。 [Linux 前序验收](../../mcp-acceptance/linux/opencode.md) · [正式安装档](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/opencode.rs) · [制品清单](../../../../../patches/acp-model-source/opencode/linux.json)

旧版 `stream_inner` 统一拒绝绑定连接。提交 `5fe52fb082` 改为检查已审的会话启动和所选连接合同。当前 Linux 没有 OpenCode 的 `session_model` 驱动注册，正式网关在解析所选模型前返回 `UnsupportedCli`，启动侧也拒绝该来源。两种架构的夹具分别建立合成 API key（GPT-5.5）和回环 ChatGPT 授权（GPT-6.1 Sol），断言选模拒绝、上游推理零请求。两个场景均使用 Responses 作为候选模型合同。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/opencode.json) · [选模顺序](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [平台启动门槛](../../../../../crates/libs/llm-runtime/src/acp/model_source/mod.rs)

## 待验分支

- **原生 Responses 绑定**。共享驱动按所选模型确定协议，经 `@ai-sdk/openai` 将 Responses 主请求和辅助代理指向同一私有中继。配置生成路径为每次启动隔离 XDG 配置，为租户、项目、会话和来源隔离持久数据、状态与缓存，并在 Unix 上校验目录属主和 `0700` 权限。Linux 待建立受审隔离启动后，再分别核对两类连接的主请求、标题等辅助请求、两轮原生工具调用及相同 ID 与结果的回放、取消时上游流关闭、撤权后拒绝且上游无新增推理。Darwin 用例可作为请求断言参考。 [协议选择](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [共享配置驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/opencode.rs) · [Darwin 对照夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/opencode.json)
- **合同拒绝**。绑定模型需要带认证端点和工具能力。Linux 当前先命中平台门控，模型或协议级拒绝及其零请求结果待对应阶段复验。两个 Responses 组合均因 Linux 启动隔离缺证据而待验。 [绑定合同](../../../../../crates/libs/llm-runtime/src/prompt.rs)
- **原生本地配置**。任务 36 的 `cli_local` 探针用 OpenCode 自有配置、当前会话完全访问授权及回环 Chat Completions，覆盖多轮、取消、撤权和恢复。该 Chat 路径只作对照。两个架构的回环结果和获授权真实账户回执均待采集。 [Linux 本地模式及双架构命令](../../mcp-acceptance/linux/opencode.md)

## 统一回归

在两种原生 GNU 主机分别执行 `rustc -vV`，记录 OS、Rust host、源码版本和 OpenCode 版本。按任务 36 准备对应架构的无凭据制品树，并将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向其根目录。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_opencode -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_opencode_
```

网关红绿灯沿用同一精确入口，按各自源码版本记录实际命中阶段。当前每个架构预期命中一项网关测试，含两组独立连接场景。记录退出码和脱敏的 `acp-bound-runtime`、`acp-bound-result`。选模拒绝时上游协议和认证布尔值不适用。原生正向回环与真实账户回执分开登记。
