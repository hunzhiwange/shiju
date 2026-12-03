# Kiro CLI · Windows 模型连接静态记录

| Rust host | 制品与启动状态 |
| --- | --- |
| `x86_64-pc-windows-msvc` | 合约为 `pending`。任务 45 固定了 Kiro CLI 3.0.0 MSI 和其中的 `kiro-cli.exe`，入口 SHA-256 为 `60367fedd9f679f00c6f0d19e7c676b9ec8879514527a0917250fc06c3eff9f2`。托管安装缺少受审 MSI/CAB 路径。 |
| `aarch64-pc-windows-msvc` | 合约为 `pending`。缺 3.0.0 原生制品及摘要。 |

候选参数为 `acp --agent-engine v3 --auth-method cli`。生产启动会先验证 Windows 托管入口与参数。Kiro 驱动从 `acp` 基础参数追加引擎和鉴权参数，其私有目录实现也依赖 Unix 权限。Windows 原生引擎入口、参数接线、受保护 DACL、重解析点和 Job 隔离仍待前序任务确认。 [前序静态记录](../../windows/kiro.md) · [Windows 制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/kiro.json) · [Kiro 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kiro.rs)

共享修复 `5fe52fb082` 已将旧 `stream_inner` 的 ACP 绑定连接通用拒绝替换为按平台能力、模型能力和协议准入。Kiro 的正式分派固定使用 Responses。新增单测覆盖工具可用时的原生 `/v1/responses` 路由、模型锁与 Bearer 合同、缺少工具能力时的路由拒绝，以及双模型来源的平台门槛。 [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Windows 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kiro_windows_tests.rs)

| 双架构对照 | 预期阶段 | 上游推理请求预期 |
| --- | --- | --- |
| 合成 API key，Responses → Responses | 回环供应商连接建好后，选模返回 `UnsupportedCli`。这个分支独立于 ChatGPT 登录。 | 0 |
| ChatGPT GPT-6.1 Sol，Responses → Responses | 当前 Windows 夹具在创建连接时预期返回 `unsupported model connection method`。任务 6 的 Windows 原生授权链路接通后，按当时的制品门槛补验选模或会话结果。 | 0 |
| 独立 `cli_local` | 当前待受审制品。就绪后用隔离的 Kiro 原生配置验收。 | 待取证 |

## 统一回归

已登记 `acp_bound_windows_kiro`。夹具包含两个启动前拒绝场景，双架构均缺可填写的托管制品。共享提交 `20f8c0ed88` 已接通无制品的启动前拒绝场景：`parse_card` 对缺少 `runtime` 的 bound 卡调用 `validate_prelaunch_rejections`，只接受 connection / selection 拒绝；子进程无需运行时安装树即可进入真实网关。可启动场景仍要求受审制品校验。旧 `missing reviewed runtime metadata` 阻塞已消除，这两条拒绝分支可独立进入统一回归。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/kiro.json) · [测试登记](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_kiro_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_kiro -- --ignored --exact --nocapture
```

每个原生架构预期命中两项单测和一项集成测试。受审安装和私有启动接通后，从正式聊天入口补验两轮 Responses SSE、两轮保持同一绑定模型、工具调用 ID 与结果回放、取消关闭上游流、错误来源及撤权后零新增请求。回环和获授权真实账户分别记录 OS、Rust host、源码和运行时版本及摘要、退出码、有效测试数、实际协议和脱敏认证布尔值。 [macOS 原生 Responses 对照夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/kiro.json)

本轮完成静态核对和用例编写。Cargo、单元测试、红绿灯、Windows 原生回环与真实账户均未执行，实际执行用例数为 0。

## 2026-12-03 接续核对

任务 129 保持 `已阻塞`，阻塞范围为正向原生模型连接的实施，不是上述拒绝分支。当前安装器增加了 ZIP、单文件 PE 和 tar.gz 路径，但仍无 MSI/CAB 提取；`kiro.json` 双架构仍为 `pending`。任务 45 的最新交付已补技能环境覆盖拒绝，与受管模型正向启动是独立路径，不能据此开放连接。

- x64 所缺输入：任务 53 的受审 MSI/CAB 数据提取与托管发布，以及在原生 Windows 私有目录观测并固定的 V3 Node/引擎、脚本和补丁身份。现有 PE 路径不能直接消费 MSI，Darwin V3 补丁摘要不能替代 Windows 身份。
- ARM64 所缺输入：同版原生发行制品、摘要与许可依据，或受审源码构建；随后仍需对应的 Windows V3 身份和隔离接线。
- 正式启动还有明确拒绝点：`AcpLaunchProfile::new_for_agent` 的 Windows 私有目录仅放行 GLM；Kiro 自有 `private_directory` 在非 Unix 拒绝。应由前序平台任务/共享所有者在受审身份明确后复用 DACL、重解析点和进程隔离接通，不能只放开平台条件。
- 可独立回归：现有两项 `windows_kiro_` 驱动单测，以及双架构 JSON 中 API key 选模拒绝、ChatGPT 连接创建拒绝。任务 6 虽已编写 Windows 授权实现和用例，生产入口仍关闭，因此 ChatGPT 拒绝期望保持不变；这不阻塞 API key 原生 Responses 的独立对照。登录门槛将来开放后应重新核对该夹具期望。

本次未新增重复测试或修改共有实现。仅核对正式能力入口、驱动分派、前序交付和现有用例；未运行 Cargo、测试或实机验收，有效执行数为 0。拒绝分支按上方命令交任务 136 统一回归；正向两轮、工具回放、取消及撤权待前序输入就绪后补验，不能将本静态记录视为通过回执。
