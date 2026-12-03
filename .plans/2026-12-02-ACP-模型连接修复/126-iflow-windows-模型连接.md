# 任务 126 · iFlow · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：Windows 两架构 iFlow 合同仍为 pending，缺可供正式安装消费的受审完整 npm 运行树与补丁后清单，私有启动目录尚未接入 iFlow。共享 Node/绝对脚本绑定及无制品拒绝场景接线已具备；现有拒绝分支单独待回归。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 42](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `iflow` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/iflow.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/iflow.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/iflow.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对固定 ACP 参数和私有 base URL，覆盖模型真实工具续轮。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_iflow` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_iflow -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_iflow -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 实施与回归交接

- 已登记双架构独立夹具，在当前合同下预期 Chat 供应商连接在选模阶段拒绝，ChatGPT 在创建连接阶段拒绝。已编写两项 Windows iFlow 单测，覆盖客户端 Chat 协议及两种模型来源的受审制品门槛。
- 静态核对确认本 key 受审运行树与私有启动目录缺口。原生供应商正向和独立 `cli_local` 等受审制品与安全启动接线。任务 6 的本机登录待验仅影响 ChatGPT。共有解析器已支持无制品的连接与选模拒绝场景，不再先返回 `missing reviewed runtime metadata`。
- 本轮未执行 Cargo 检查、编译、测试、红绿灯或实机验收。实际运行用例数为 0，无退出码、协议或认证实测结果。补验命令及两轮工具回放、取消、撤权取证要求见[静态记录](../../docs/dev/acp/model-connection-acceptance/windows/iflow.md)。

## 2026-12-03 接续核对

- 共享提交 `16d86e170a` 已绑定固定 Node、绝对脚本及精确 argv；旧共享独立 EXE 限制已消除。iFlow 双架构仍缺可消费的受审完整运行树、补丁后文件摘要与正式安装合同，不能将候选直接开放。
- `parse_card` 已调用 `validate_prelaunch_rejections`，执行器在无运行时目录时仍可执行真实网关连接与选模拒绝。现有双架构夹具两场景及四项 `windows_iflow_` 单测已齐，无新增重复测试。它们可独立统一回归，预期各架构命中 1 项集成用例及 4 项驱动单测。
- 正向分支仍等前序 Windows 任务 42/共享任务 53 交付受审 Node/npm 运行树、安装/发现/启动重验、iFlow 私有目录及进程隔离；ARM64 另需补充 ripgrep 兼容性回执。当前私有会话入口只允许 GLM。共有 iFlow 参数断言与已验明绝对脚本的适配归本 key macOS 卡或任务 136，不在无制品条件下提前放行。
- 任务 6 已有私有授权适配与用例，生产门槛仍关闭，仅影响 ChatGPT；不阻断供应商 Chat 拒绝对照。正向路径因实施输入缺失保留已阻塞，拒绝分支单独待回归。详见证据文档的接续结论。
- 本轮只做源码、合同与文本核对；未运行 Cargo、测试、原生或账户验收，实际用例数为 0，无新增退出码与运行回执。补验沿用上方及证据文档的槽位命令，不修改公共计划或提示词。
