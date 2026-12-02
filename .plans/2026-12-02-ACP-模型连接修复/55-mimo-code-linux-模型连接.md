# 任务 55 · MiMo Code · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：正式 Linux 安装仅支持 `cli_local`。双架构的生产托管进程和 MCP 隔离仍缺，任务 32 的补丁候选尚未接入正式驱动。已补两架构绑定选模拒绝夹具和 Chat 协议单测。Cargo、单测和实机均留待统一回归。

## 2026-12-03 接续核对

- 重读任务 32 的交付记录及当前正式入口：`linux_profiles/mimo_code.rs` 仍发布上游 `mimo-code-0.1.17-linux-cli-v1/mimo acp`；`drivers/mod.rs::linux_driver` 仅登记 aionrs、auggie、autohand，未登记 MiMo；`mimo_code.rs::configure_with_mcp` 仍在写配置前明确拒绝 Linux。阻塞尚未被共享实现消除。
- 候选源码、Bun、锁文件、补丁和双架构合同均已存在，不再笼统要求补交安装制品。缺的是正式受审托管入口：对应生成制品身份校验、Linux 文件/网络/子进程及 MCP 隔离、私有中继与会话撤权接线。现有 macOS Seatbelt 策略不能用于 Linux，候选 `acp --pure` 也不属于正式发现目录，故无可保持当前安全合同的等价路径。该前序实现由 Linux 深度接入任务 32 承接，共有驱动变更由任务 136 收口。
- 可独立推进的分支已补齐：保留两架构 API key Chat 与 ChatGPT Responses 的正式选模拒绝夹具；新增直接调用普通配置和 MCP 配置时的 Linux 门控单测，要求精确隔离错误、环境/命令/参数不变、不写私有配置且不设置会话模型；同时锁定 native-only 和未注册 Linux 托管驱动。既有 Chat wire、原生授权、Skill/MCP 拒绝单测保留。
- 本轮只编写测试和补充记录；未运行 Cargo、单元测试、回环、实机或账户请求，实际执行断言数为 0。已有拒绝分支待统一回归；整卡保留已阻塞，是因为正向托管链路仍缺实施，并非仅缺原生验证。未修改公共计划或其他任务。
- 解阻输入：任务 32 的正式受审 Linux 托管与 MCP 隔离交付及任务 136 的共享驱动接线；随后分别提供两 GNU 架构宿主及已授权账户，运行本卡原有槽位命令和静态记录中的 `acp_linux_mimo_code_` 过滤用例。不得仅修改夹具为成功或放开平台门控。

补验见 [Linux 静态记录](../../docs/dev/acp/model-connection-acceptance/linux/mimo-code.md)。隔离前序交付后，补正式托管 Chat 正向闭环、ChatGPT 协议拒绝、双架构回环与获授权账户的原生回执。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 32](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `mimo-code` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/mimo-code.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/mimo-code.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对受管 Chat 及工具结果回放，沿用已有选集策略。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_mimo_code` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_mimo_code -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_mimo_code -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
