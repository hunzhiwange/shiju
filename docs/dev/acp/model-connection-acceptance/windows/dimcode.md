# DimCode Windows 模型连接静态记录

| 原生 Rust host | 固定 0.5.28 制品 | 生产安装状态 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `dimcode-windows-x64@0.5.28` 的 TAR.GZ 内含 `package/bin/dimcode.exe`，固定参数为 `acp` | `pending`。已有离线 ZIP 候选制备入口，生产安装仍缺可消费的受审制品 |
| `aarch64-pc-windows-msvc` | 前序未找到同版本 ARM64 原生入口 | `pending`。需要固定 ARM64 制品或受审的同版本原生构建 |

x64 合约固定原入口 SHA-256 为 `27eeef507e07192394aa151c050f8097d805525d0c42ae2db1581535a92af796`，预期补丁产物 SHA-256 为 `c14ab283db5758b4bf83404b02f98e2e9038be8a2b69fe4611e53154105d3622`。两项均为合约值。正式注册表发现没有可暂存的受审运行时，两种来源能力都保持关闭。前序 Windows 任务 27/53 负责原生制品和安装隔离。 [固定合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/dimcode.json) · [前序制品及隔离记录](../../windows/dimcode.md)

共享提交 `5fe52fb082` 将旧聊天流对 ACP 绑定连接的统一拒绝改为按平台能力和协议准入。DimCode 正式分派固定为 Chat，受管驱动配置 OpenAI-compatible 的回环 `/v1` 端点及选中模型。Windows 实际请求协议待原生采集。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/dimcode.rs)

| 连接分支 | 当前源码对应的夹具预期 |
| --- | --- |
| API key，Chat → Chat | 网关保存并选中合成连接，正式选模返回 `UnsupportedCli`，回环推理上游零请求。此分支独立于 ChatGPT 登录 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 公共夹具经生产连接入口预期收到 `unsupported model connection method`，回环推理上游零请求。任务 6 原生授权具备后，先复核 Windows 制品门槛，再核对绑定协议。当前绑定选模传入空转换表，尚无此跨协议绑定的准入依据 |
| `cli_local` | 当前 Windows 合约关闭此来源。等前序原生支持可用后使用独立 DimCode 配置验收 |

[选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [ChatGPT 授权](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/dimcode.json)

## 统一回归

`acp_bound_windows_dimcode` 已登记。共有提交 `20f8c0ed88` 已消除原先的 `missing reviewed runtime metadata` 阻塞：`parse_card` 对非数字员工的无制品 Bound 卡片调用 `validate_prelaunch_rejections`，只接受连接或选模阶段拒绝。现有双架构夹具各含 API key 选模拒绝与 ChatGPT 连接拒绝，符合该入口，无需再改共有解析器或补写重复用例。这两个独立分支已实施，待统一回归；每架构预期命中 1 项端到端用例并执行两个拒绝场景。所有可启动的场景仍须用正式发现核对受审入口。 [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_dimcode_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_dimcode -- --ignored --exact --nocapture
```

## 正向链路仍缺的实施输入

前序提交 `82db138a9c` 已提供 `prepare_windows.py` 及 5 个独立单元用例：可从本地固定 x64 TGZ 离线制备单入口 ZIP，核验归档、原版、补丁、输出摘要与 PE 架构。它不执行供应商程序、不安装、不修改合约。ZIP 候选尚未实际制备，仍缺实际 ZIP 摘要、获授权的不可变 HTTPS 地址及重分发依据，不能作为生产安装交付。若这些输入不可提供，任务 53 仍须接通固定 TGZ 与受审二进制补丁；ARM64 仍缺同版本受审原生制品或具许可/授权依据的固定源码构建入口。两架构合约保持 `pending`，不以 x64 仿真代替 ARM64。

Windows 共享启动配置目前仅为 GLM 分配私有 DACL 根。前序接通受审入口并复用该私有目录能力后，先用正式聊天入口验收原生 Chat。核对固定 `acp` 启动、指向请求私有 `v2` 目录的 `DIMCODE_HOME` 和两个配置文件、精确选模、两轮回复、原工具调用 ID 与结果回放。运行时重建须核对 SQLite 恢复、原会话的连接修订绑定，以及取消与撤权后的上游请求边界。Windows 入口核验、重解析点约束和 Job 回收沿用前序路径。隔离回环及获授权真实账户分别留证。 [私有启动目录](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [私有配置用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/dimcode_windows_tests.rs)

本轮仅核对源码、既有独立测试及前序交付，未重复新增用例。正向启动的制品与共有接线仍属实施阻塞，拒绝分支不再受其阻塞。实际运行用例数为 0，未执行 Cargo、单元测试、红绿灯或 Windows 实机。两架构实际 OS、Rust host、适配器版本和摘要、退出码、请求协议与脱敏认证布尔值均待采集。零请求场景的上游协议和认证布尔值不适用。待原生证据齐备后再确认可发布能力。
