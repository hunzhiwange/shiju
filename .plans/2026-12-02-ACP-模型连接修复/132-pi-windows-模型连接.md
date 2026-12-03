# 任务 132 · PI · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：任务 48 的双架构生产合同仍为 `pending`，缺少固定依赖树的受审 Pi 成套制品、脚本引擎绑定与受限工具隔离。公共解析器已接入缺制品的连接/选模拒绝，双负向分支已写齐、待统一回归；正向 Chat 会话仍缺实施输入。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 48](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `pi` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/pi.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/pi.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/pi.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对当前 Agent 与引擎版本、私有 Provider 及工具结果。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_pi` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_pi -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_pi -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 快速实施记录

已编写独立双架构夹具和驱动用例，修正前序 Windows 探针的选模拒绝断言。原生 API key 分支预期停在 Pi 平台准入，ChatGPT 分支预期停在 Windows 本机连接授权。当前两条分支均预期上游零推理，前者独立于任务 6。

公共入口已接入缺制品的选模与连接拒绝场景，可独立回归双负向路径。正向 Chat 由任务 48 提供受审安装与隔离产物后再接入并运行。两架构均未执行 Cargo、单元测试、红绿灯或实机验收。本卡保留，复跑命令见 [Windows 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/pi.md)。

## 2026-12-03 接续核对

- 已消除旧解析阻塞：当前 `parse_card` 对非数字员工的 `runtime: null` 调用 `validate_prelaunch_rejections`，仅接受连接/选模拒绝。`run` 无运行时场景不要求制品目录，已有 `acp_bound_windows_pi` 登记及双架构夹具均可复用。原生 API key 的选模拒绝和 Windows ChatGPT 的连接拒绝分别断言上游零请求，实施完整，待统一回归；未运行，不声称通过。
- 共享提交 `16d86e170a` 已支持 ZIP 中受审 Node 加绝对脚本、`node_modules/@scope` 路径和完整文件树校验。旧“只能固定参数、无法使用 npm scope 路径”的阻塞已消除，不能继续沿用。当前 `NativeArtifact::validate` 仍拒绝 `engine_version`，引擎仍须为 PE；Pi 驱动仍按空参数脚本入口定位并启动引擎，不能直接消费 Node 加脚本的 Windows 合约。
- 任务 48 最新交付 `60690d07fc` 已补私有 APPDATA/LOCALAPPDATA、XDG 与临时目录，独立 Windows 用例覆盖别名拒绝、私有 Unicode 路径复用、不安全路径及模型来源关闭，另有 `acp_pi_windows` 协议/门禁用例和探针测试。本轮不重复增写测试，不修改共有驱动或共享接线。
- 正向 Chat / `cli_local` 继续阻塞：需任务 48/53 交付分架构 Node、补丁后适配器、脚本引擎及固定依赖树成套制品与启动身份绑定，Pi 私有 HOME/USERPROFILE 及受限工具隔离接口。当前共享启动配置仅允许 GLM/Kimi，未开放 Pi。现有单文件 PE 无依赖树，Node ZIP 入口尚不足以兑现 Pi 引擎和隔离合同，无等价正式路径。
- 可独立推进：两架构负向用例不依赖真实账号或受审运行时，按本卡命令统一回归；正向 Chat 不依赖任务 6，待上述实施输入后接续。ChatGPT 另需任务 6 的 Windows 本机授权，且须验证 Pi Chat 与绑定 Responses 的协议边界，不以转换能力推定可用。
- 本轮仅静态核对与证据更新；未执行 Cargo、测试、打包或实机验收。负向待回归，正向实施未完成，因此保留本卡和 `已阻塞` 总状态。原生回归另需 x64、ARM64 授权 Windows 主机；真实账户回执独立采集。
