# OpenCode macOS 模型连接静态记录

源码基线为 `68823c2fd2`。本轮只核对源码、供应商制品和历史回执。未执行 Cargo、单元测试、红绿灯、ACP 进程或实机验收，实际测试命中 0 项。两种架构的实际 OS、Rust host、制品自报版本、退出码、请求协议和脱敏认证结果均待采集。

| 原生目标 | 制品与门控 | 待验分支 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 生产合约固定受管 OpenCode 1.19.5 v2。原始二进制 SHA-256 为 `feaafead8cd563af0c2dcb386b0757e4355e327ebb6bd1aaad5440fe2f83596c`，受审补丁产物为 `6749a41bbb0c4625cc171705587b6e37a6f1d1068329f238efc2054f83c4b519`。 | API key 与回环 ChatGPT OAuth 分别走原生 Responses。缺工具能力的模型应在选模时拒绝且零推理请求。 |
| `x86_64-apple-darwin` | 供应商提供原生 OpenCode 1.19.5。已静态校验 npm tarball SHA-512 与元数据一致，提取的 x86_64 Mach-O SHA-256 为 `4b15c8aab1844936e9e1d1327213355d94c820de8c7084fad88d3812a067d3d0`。当前驱动在 Intel 仅公布 `cli_local`。 | 用已安装的 Intel 制品验证 API key 与 ChatGPT 均在选模阶段拒绝且零推理请求。独立原生配置的 `cli_local` 待验。 |

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [Intel 发行元数据](https://registry.npmjs.org/opencode-darwin-x64/1.19.5) · [模型来源门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

旧版 `stream_inner` 对 ACP 绑定连接统一拒绝。共享修复 `5fe52fb082` 按受审驱动、模型工具能力与选中连接的原生认证路由做准入。OpenCode 驱动按所选 HTTP 协议为 Responses 启用 `@ai-sdk/openai`，为 Chat Completions 启用 `@ai-sdk/openai-compatible`。主模型和辅助 Agent 使用同一个会话别名，子进程只接收回环中继令牌。受限桌面沙箱仍只接受 Chat Completions，其 Responses 分支按当前合同拒绝。静态核对未发现需要修订的当前正式驱动分支。 [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [正式驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/opencode.rs) · [受限沙箱](../../../../../crates/libs/llm-runtime/src/acp/skill_mounts/opencode.rs) · [OpenCode 1.19.5 的无状态 Responses 配置](https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/provider/transform.ts)

正式网关夹具要求主请求与标题请求都到达所选模型的 `/v1/responses`，使用各自已选连接并保持 `store: false`。首轮通过原生 `read` 读取合成工作区文件，工具执行后的请求与第二轮都检查同一调用 ID、工具名称及读取标记。取消需要上游流实际关闭。撤权后主请求与标题请求计数均不得增加。XDG 单测覆盖私有目录权限、配置和历史的分离、主及辅助模型绑定。历史 arm64 Chat 回环仅用于独立原生配置和隔离对照。 [网关夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/opencode.json) · [XDG 单测](../../../../../crates/libs/llm-runtime/src/host_migration_21_tests/opencode.rs) · [OpenCode 1.19.5 的标题请求](https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/session/prompt.ts) · [历史 Chat 对照与原生配置入口](../../../../shiju/acp-model-source/evidence/opencode.md)

## 统一回归入口

分别在两个目标机上用 `rustc -vV` 核对原生 host，核对对应制品的 SHA-256 与 `--version`。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 设为无凭据的独立安装树。Apple 芯片使用夹具声明的受管安装路径并保留相对链接，Intel 只在该树提供原生的 `bin/opencode`。网关过滤条件在每种架构上预期命中 1 项。受限桌面回归、原生 `cli_local` 和真实 ChatGPT 账户请求分别留证。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_opencode -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib --features model-connection-test-support opencode_macos_title_uses_the_selected_responses_route_and_credential
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_model_source_opencode_responses_keeps_selected_routes_and_private_xdg
```

原生回执只保存目标、制品版本与摘要、源码版本、命令和退出码、有效测试数、协议、脱敏认证布尔值及执行分支。真实 ChatGPT 账户回执须在获授权的私有环境单独采集。
