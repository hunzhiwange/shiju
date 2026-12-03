# 任务 99 · Stakpak · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：Windows 深度接入任务 15 / 53 尚未将已交付的管道桥候选、受控模型/MCP 转发和技能投影装配为受审隔离启动制品；ARM64 另缺固定原生制品。Chat 正向链路仍无法实施。ChatGPT 生产入口另待任务 6 的双架构原生授权回执。

提交 `59ee22bee` 补齐双架构夹具和 Windows 驱动单测，分别覆盖 API key 的选模拒绝、ChatGPT 的连接拒绝与 Stakpak Chat wire。当前共有解析器已允许仅含启动前拒绝的无制品场景，x64 暂存目录私有 DACL 也已接线，两项旧实施阻塞已消除；拒绝分支待统一回归。具体回归入口见 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/stakpak.md)。本轮未运行 Cargo、单元测试、红绿灯和实机验收，实际测试数为 0。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 15](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `stakpak` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/stakpak.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/stakpak.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/stakpak.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对隔离配置、Provider key 与代理子请求。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_stakpak` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_stakpak -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_stakpak -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 快速接续复核

- 前序 `616be47785` 已交付 `windows_stdio.py`、Windows 管道叠加补丁、摘要清单及 7 个测试；`windows-bridge.json` 仍为 `not_deployed`。不再把“缺兼容 Windows 管道实现”列为未实施项，缺的是完整受控启动/转发契约与受审制品装配。
- 正式 Windows 合约仍为 x64 官方原包、ARM64 pending，两个模型来源均关闭；`stakpak::configure` 在写私有配置前拒绝 Windows。没有可保持隔离边界的等价正向入口。
- 已有三个 Windows 驱动用例覆盖双来源拒绝、Chat wire 和未受审入口不写配置。双架构夹具已覆盖 API key 选模拒绝与 ChatGPT 连接拒绝；当前共用入口已消除无制品解析及私有 DACL 缺口，以上分支实施完整、独立待回归，不新增重复测试。
- 任务 6 已实施 Windows 授权存储和定向单测、状态待回归；生产本机门槛仍为 Unix，不将“测试已实现”解释为 Windows ChatGPT 已开放。
- 仍缺输入：任务 15 / 53 的完整受控启动/模型与 MCP 转发/技能投影制品及身份；ARM64 固定 PE/ZIP、版本和摘要；ChatGPT 分支另需任务 6 原生回执及正式门槛开放。分别解除对应分支阻塞，不阻止现有拒绝对照回归。
- 使用 `do-task-plans-speed`，本轮仅静态阅读与文档差异检查；未运行 Cargo、测试、打包或实机验收，实际测试数 0。保留本卡以跟踪仍缺实施输入，补验使用上方命令及持久记录中的 `windows_stakpak_` 命令。公共 `plan.md` / `prompt.md` 保持原样。

## 扩到前序 15/53 的实施交付

已交付宿主 LPAC stdio 调度、复用正式中继 handler 的绑定模型流通路、固定许可源码及原生模型扩展补丁；离线制备已产出完整候选源码与摘要回执。具体生产库入口、无 Cargo 制备命令、组合代码及 12 个新测试见 [Windows 通路说明](../../patches/acp-model-source/stakpak/WINDOWS.md)。没有开启来源、扩大网络权限或下发凭据。

不再把“缺受控模型传输实现”笼统列为阻塞。当前完整正向路径还缺 LPAC 安全的原生初始化、宿主选模目录与工具/MCP/技能投影，以及双架构构建制品身份和正式安装/启动绑定；ChatGPT 另保留任务 6 门槛。总体已阻塞，这条传输切片及现有拒绝分支独立待回归。本轮仅源码制备、语法与差异检查，未运行 Cargo、测试或实机验收，实际测试数 0。

## 最小纯聊天初始化接续

已复用共享任务的 `windows-initialization.patch`，不再把 LPAC 安全初始化或宿主选模目录列为该单轮纯聊天切片的未实施项。现有 actor / LPAC 会话管道 / 正式 StakpakStdioRelay 已有调用者，profile 固定当前绑定模型 ID。新增无 Cargo 的原生 PE 候选打包入口，输出固定 ZIP、许可与来源、摘要及 pending standalone 安装字段；当前源码已制备到 `/tmp/shiju-stakpak-windows-source/initialized-current`。

该切片为待回归：剩余为双架构原生构建、PE/ZIP 身份评审、实际 Chat 和隔离回执；生产合约及来源保持关闭。完整原计划涉及的工具/MCP/技能、跨租约历史及 ChatGPT 门槛仍单独受限，不以单轮聊天代替其验收。新增 4 个契约/打包用例均未执行；未运行 Cargo、测试或实机验收，实际测试数 0。详细命令见 `patches/acp-model-source/stakpak/WINDOWS.md`。
