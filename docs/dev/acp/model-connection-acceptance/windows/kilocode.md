# Kilo Code · Windows 模型连接静态记录

| 原生 Rust host | 固定制品（7.8.18） | `kilo.exe` SHA-256 | 原生回执 |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | x64 baseline 独立 ZIP | `5a860a2f55ce0c1a96473461cb4092b1773f3210ab073c5d8bf073166908bbb5` | 待回归 |
| `aarch64-pc-windows-msvc` | ARM64 独立 ZIP | `dc7fa32f87d76516780f1371f0b0571b333b7ce6c785f2daf3a14f97cf739caa` | 待回归 |

任务 43 的安装合同固定完整安装树、原生 PE 架构、归档及文件摘要。正式入口用 `kilo.exe acp --pure` 经 stdio 启动。发现已校验的制品后可选择 `cli_local`，桌面原生启动仍要求当前完全访问授权。受管 `session_model` 还缺 Windows 私有启动 profile 和受限进程、技能隔离的接线及原生回执。制品合同的 `session_model` 维持关闭。 [前序安装和隔离记录](../../windows/kilocode.md) · [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/kilocode.json)

共享提交 `5fe52fb082` 将聊天入口对绑定连接的统一拒绝改成按受审驱动、真实协议及模型能力准入。Kilo Code 驱动导入 `@ai-sdk/openai-compatible`，客户端请求合同为流式 `POST /v1/chat/completions`。主模型和辅助模型都锁定同一会话别名，只向子进程提供会话中继令牌。Windows 正式分派在导入该配置前验证启动资格。现有 Windows 安装探针已改用正式选模入口当前的 `UnsupportedCli` 提示，并覆盖同为 400 的其他错误。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [会话模型锁](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kilocode.rs) · [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [Windows 探针](../../../../../scripts/acp_windows/kilocode.py)

| 场景 | 双架构静态预期 | 推理请求预期 |
| --- | --- | --- |
| API key，Chat → Chat | 创建并选中测试连接后，`session_model` 在选模阶段以 `UnsupportedCli` 拒绝。协议合同匹配，正向对话依赖 Windows 私有 profile 和进程隔离。 | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 绑定夹具在连接阶段预期为 `unsupported model connection method`。任务 6 的本机登录就绪后复验，现有 Chat 专用客户端合同还需核对 Responses 上游的路由准入。 | 0 |
| 独立 `cli_local` | 受审制品已安装时可用原生配置选模。Windows 探针在受管选模被拒后读取 `acp-options`，要求所选模型来源仍为 `cli_local`。原生对话需在专用环境取得当前完全访问授权，并使用独立配置和历史。 | 待回归 |

ChatGPT 本机授权只影响 ChatGPT 分支。API key 原生 Chat 连接可以独立复验。上表均为代码和合同推导，实际拒绝阶段及零请求尚待验证。

## 统一回归

双架构夹具固定各自的受审入口、版本和摘要，已由 `acp_bound_windows_kilocode` 登记。执行前需把架构对应的完整、无凭据安装树放入 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。任务 136 的提交 `20f8c0ed88` 已在复制时用 Windows 私有目录 helper 创建目标 `config/acp-runtime/windows`，正式发现继续校验 DACL、重解析点、入口和安装树。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/kilocode.json) · [测试登记](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有回归入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [正式发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)

在两种原生架构分别执行。Rust Windows 单测过滤器预期命中 6 项，集成入口预期精确命中 1 项并执行两个隔离场景。

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p test_kilocode_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_kilocode_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_kilocode -- --ignored --exact --nocapture
py -3 scripts/verify_acp_windows.py --agent kilocode --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

Windows 探针完成安装、选模回读和原生握手检查后，预期以 `kilocode_windows_restricted_runtime_unavailable` 报告受限运行缺口。

Windows 受管运行条件就绪后，从正式聊天入口补验原生 Chat 两轮回复、同一工具 ID 与工具结果回放、取消关闭上游流及错误来源、撤权后零新增请求。分别记录系统、Rust host、源码修订、版本和摘要、退出码、实际命中数、请求协议及脱敏认证布尔值。零请求时将协议与认证回执标为不适用。回环、合同拒绝、运行条件缺失、获授权账户结果各自留证。

本轮未执行 Cargo 检查、编译、单元测试、红绿灯和 Windows 实机。实际运行用例数为 0，退出码、推理请求和认证回执待采集。

## 2026-12-03 接续边界

静态复核确认任务 43 的双架构制品合同和任务 136 的暂存 DACL 已齐。现有六项 `windows_kilocode_` 单测与七项 Python 探针单测覆盖协议、入口、来源门禁、私有历史、管理员配置、完全访问及选模拒绝后保留原来源；绑定夹具保留双架构两场景，不重复添加同义用例。本轮未运行这些用例。

`session_model` 正向仍为实施阻塞：Windows 私有 profile 只放行 GLM；请求和子进程启动器仍把 Kilo 受限路径限定为 Darwin arm64；Windows 技能选集保持拒绝。尚需前序任务 53 / 共享任务 136 提供 Windows 扫描器或等效只读投影的受审制品摘要、辅助进程身份和受限进程及回环隔离合同，才能完成相应正式接线。原版 Windows PE 已受审不等于该受限运行合同已齐。

安装、握手、Chat 选模拒绝与零请求、拒绝后保留 `cli_local` 可在统一回归独立执行。`cli_local` 原生对话只依赖对应主机当前完全访问授权和隔离配置。任务 6 已完成 Windows 授权适配器及单测编写，现为待回归；ChatGPT 分支尚缺双架构、异用户和获授权浏览器回执，生产门槛保持关闭，不能阻断原生 Chat 的独立回归。当前宿主为 Darwin arm64，本轮未执行 Cargo、测试或实机，退出码与原生请求回执仍待采集。
