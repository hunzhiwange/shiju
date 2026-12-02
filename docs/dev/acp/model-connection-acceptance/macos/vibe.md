# Mistral Vibe macOS 模型连接静态记录

源码基线为 `9b922e0e56`。本轮只实施代码、接线和编写用例。原生宿主、制品运行、请求协议、认证布尔值、退出码和真实账户回执均待验。未执行红灯、绿灯、Cargo 检查、编译或单测，实际运行用例数为 0。

| 原生目标 | 制品与门控 | 待回归的夹具期望 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 正式安装为 Mistral Vibe 3.0.4 v4，入口 `config/acp-runtime/vibe-3.0.4-model-source-v4/bin/vibe-acp` 无额外原生参数。受管选模依赖补丁后制品校验。 | 已选 Chat API key 经正式网关送达两轮，读取合成 `models.json`，回送并续轮重放同一工具调用 ID 和结果。随后取消挂起请求，撤权后上游请求不增加。 |
| `x86_64-apple-darwin` | 当前受管 wheel 固定为 arm64，Intel 缺少受审核的原生制品，平台只公布 `cli_local`。 | 独立网关用例分别建立模拟 Chat API key 与 ChatGPT 授权，均预期在选模阶段按平台拒绝，上游推理为零。Intel 启动和原生来源隔离仍缺制品回执。 |

Apple 芯片 wheel SHA-256 为 `16ee71ef4481dd1b93bc47279b2c76124f6e654ad24d14c9415eea9095f0b0e9`。夹具入口摘要 `80547aa0b83be7cd1d63536ff041daf93cae8b43fd7c6ee645ff1da67927b7b1` 取自仓库 v4 历史记录。历史 Darwin arm64 回执另外覆盖三种原生协议及本地来源；当前绑定连接与 Intel 尚无原生结果。 [受管制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [v4 制品历史回执](../../skill-coexistence/vibe.md) · [模型来源历史回执](../../../../shiju/acp-model-source/evidence/vibe.md)

共享提交 `5fe52fb082` 移除了聊天链路对绑定连接的统一拒绝。静态核对另发现，原选模按去除首尾空白的适配器名称推导协议，Vibe 启动按原始字符串匹配，规范化前后可出现选模通过、启动拒绝。本次让选模和启动共用 Vibe 的协议判断。驱动用例覆盖 Chat、显式或 URL 选定的 Responses、Messages，以及 Vibe 对 Gemini 的 Chat 客户端映射。Vibe 模型配置仍将主模型、压缩及标题、智能审批模型绑定到同一型号和私有中继。 [Vibe 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vibe.rs) · [模型连接准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)

Apple 芯片负向对照包括 Gemini API key 和 ChatGPT。当前绑定准入要求原生协议，Gemini 上游与 Vibe 的 Chat 客户端协议不相同，预期选模拒绝。ChatGPT 的 GPT-6.1 Sol 走原生 Responses 协议判断。夹具声明工具能力，保留温度能力默认值，预期 Vibe 启动按既有温度要求拒绝。两组均要求零上游推理。ChatGPT 真实账户的型录与启动结果待验。 [绑定连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/vibe.json)

Chat 正向夹具预计产生四个脚本化推理请求。若 Vibe 发送后台标题请求，夹具对其另外核对协议端点、模型和认证，并要求撤权前后计数不增加。压缩、智能审批和本地配置隔离需按历史原生入口另跑对照。 [标题请求夹具](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests/vibe_macos.rs) · [原生来源探针](../../../../shiju/acp-model-source/evidence/vibe/manifest.json)

## 统一回归

分别在两种原生主机用 `rustc -vV` 核对宿主。Apple 芯片需在无账号资料的专用树准备 v4，并将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该树。使用原生 Python 3.12 和可复制的运行时树，检查可执行入口及所有符号链接。受管虚拟环境若引用安装树之外的解释器，需先将原生解释器及其依赖纳入专用树，以便夹具在隔离目录复制制品。记录入口 `--version`、摘要和退出码。Intel 选模分支使用空的隔离目录，可直接运行下列入口。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_vibe_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib --features model-connection-test-support vibe_title_requires_the_bound_chat_endpoint_model_and_credential
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_vibe -- --ignored --exact --nocapture
```

驱动用例预计在 Apple 芯片命中 1 项、Intel 命中 2 项。标题的测试夹具断言在 Apple 芯片预计命中 1 项。绑定回环入口两种架构预计各命中 1 项。回归时保留 `acp-bound-runtime`、`acp-bound-result`、实际退出码与有效用例数。Intel 预期只产生拒绝回执，原生启动证据仍取决于受审核制品。真实账户只在已获授权的私有环境另行采集。
