# Snow Windows 模型连接静态记录

Windows 合约固定 Snow npm 0.9.14，候选入口为 `bundle/cli.mjs --acp`，两架构的补丁后入口 SHA-256 合约值均为 `07480f1361ae6a5a6aed0ad5cdfa5d495b1beaa1ee9669c7c65df01b95268e5c`。前序任务 36 在提交 `75fb04bf1e` 提供候选补丁和网关门控探针。 [Windows 合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/snow.json) · [前序制品与隔离记录](../../windows/snow.md)

| 原生 Rust host | 固定候选要求 | 原生回执 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | Node.js ≥22 x64，ripgrep 1.18.0 x64（PE Machine `0x8664`） | `pending`，待采集 |
| `aarch64-pc-windows-msvc` | Node.js ≥22 ARM64，ripgrep 1.18.0 ARM64（PE Machine `0xaa64`） | `pending`，待采集 |

Snow 正式安装器尚缺受审 Node/npm 布局和完整依赖锁。共享工作区的 `windows.rs` 已出现 standalone ZIP 中固定 `node.exe`、脚本摘要、绝对脚本参数及精确 argv 身份校验，但这不是 Snow 的可安装制品，不能据此把候选改为 reviewed。Windows 对 `pending` 返回安装拒绝，发现入口为空，`session_model` 和 `cli_local` 均报告 `UnsupportedCli`。Windows 共享启动配置当前只为 GLM 分配私有配置目录。Snow 需要在既有 DACL、重解析点防护和 Job 进程隔离下验证固定 Node 与脚本入口，并从请求私有目录提供 `SNOW_CONFIG_DIR`。 [Windows 安装和发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [私有启动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

## 正式选模与协议

提交 `5fe52fb082` 将旧聊天流对 ACP 绑定连接的统一拒绝替换为按来源能力与协议准入。Snow 正式分派使用所选模型的配置协议。Snow 驱动以 `requestMethod` 选择 SDK，Chat、Responses 和 Messages 走私有回环 `/v1`，Gemini 走 `/v1beta`。Chat 还要求模型支持温度参数。驱动把会话中继令牌写入私有配置。Windows 上这些分支的实际请求均待原生运行确认。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [正式分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Snow 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/snow.rs)

| 连接分支 | 静态预期 |
| --- | --- |
| 原生 API key | 每架构分别用 Chat、Responses、Messages、Gemini 构造同协议连接，保存并选中合成连接后，正式选模预期命中 `UnsupportedCli`，回环推理上游零请求。首个正向对照用支持 temperature 的 Chat，独立于 ChatGPT 登录。 |
| ChatGPT GPT-6.1 Sol | 配置对应 Responses。当前 Windows 公共夹具旧连接入口预期返回 `unsupported model connection method`，回环推理上游零请求。任务 6 的本机授权接入公共用例后，继续验证 Snow 平台门控及 Responses 会话。此处连接阶段的拒绝只描述当前夹具入口。 |
| `cli_local` | 当前制品门控关闭此来源。前序接通后，使用独立 `SNOW_CONFIG_DIR` 验证。候选补丁支持同一活动会话连续两轮，并关闭 `loadSession`，重启恢复需要验证明确拒绝。 |

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/snow.json) · [正式选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [连接及零推理断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

## 统一回归

`acp_bound_windows_snow` 已登记。2026-12-03 静态复核确认共有解析器已允许没有 runtime 的连接阶段和选模阶段拒绝：`parse_card` 调用 `validate_prelaunch_rejections`，子进程通过可选 runtime 继续调用真实网关用例。双架构现有五个 case 均属于这些阶段，旧 `missing reviewed runtime metadata` 阻塞已消除，无需改解析器或重复添加夹具。该拒绝分支待统一回归，可独立于 Snow 安装和 ChatGPT 正向授权执行；它不能证明适配器已启动。可启动的成功场景仍需通过正式发现和制品核验。 [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_snow -- --ignored --exact --nocapture
```

在两种原生架构分别运行，每架构预期命中 1 项端到端用例。受审运行时接通后，沿用同版本正向回环的协议帧，从正式聊天入口核对精确模型、两轮回复、原工具调用 ID 和结果回放、取消以及撤权后零推理请求。错误来源继续核对拒绝阶段和零请求。隔离回环与获授权的真实账户分别留证。 [正向回环参考](../macos/snow.md)

本轮未运行 Cargo、单元测试、红绿灯或实机探针，实际运行用例数为 0。两架构的 OS、Rust host、安装版本及摘要、退出码、实际协议、脱敏认证布尔值和账户回执均待采集。零请求场景的上游请求协议和认证布尔值不适用。

## 本次接续结论（2026-12-03）

- 保留已阻塞的是成功会话实施分支：任务 53 仍需交付两架构固定 Node、完整 npm 依赖与补丁摘要的受审安装布局，并为 Snow 接通 Windows 私有启动目录和 `SNOW_CONFIG_DIR`。当前 `profile.rs` 的 Windows 目录创建仍只允许 GLM。现有通用 Node ZIP 支持不能代替 Snow 依赖图、可选原生扩展和安装布局审查；PATH、全局 npm 或手工未审安装没有等价安全路径。
- API key 的四协议拒绝分支已写齐，独立待回归；ChatGPT 连接拒绝也已写齐。任务 6 已实现测试范围的 Windows 私有凭据保护，但 `chatgpt::available_locally` 的生产门槛仍为 Unix，故保留当前 `unsupported model connection method` 预期。ChatGPT 正向会话仍需前序开放生产本机入口并接入公共夹具，不能把单元夹具授权当作本机生产授权。
- 现有 Snow 驱动测试已覆盖协议配置、temperature 拒绝、私有配置和撤权清理；本卡不改共有驱动，也不重复添加相同测试。没有运行 Cargo、单元测试或实机验收，无新增退出码和原生回执，有效运行数仍为 0。
