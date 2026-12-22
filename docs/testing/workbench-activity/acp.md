# 工作台 ACP 会话快照回归清单

本轮仅编写测试。43 个键均待回归，未运行产品或协议对端。各阶段实际会话数、测试数、退出码和本机无正向路径的键均待记录。表中列出断言预期，不能计为通过。

## 断言与证据范围

统一入口为 `cli_workbench_acp_activity_snapshot_all_profiles`。按注册表去重，分别以独立测试进程运行以下场景。每次精确筛选要求命中一个测试。稳定阶段按项目和会话 ID 比较列表与重复获取的项目快照，核对历史请求、模型来源、状态和账号可见性，要求 ACP 的 `agent_activity` 为空。

- 外部组使用 `cli_workbench_acp_external_activity_by_backend`。遍历 42 键，每键尝试 L（`cli_local`）和 S（`session_model`）。按 `llm_runtime::acp::model_source::drivers::capabilities` 判定，支持时要求创建成功，拒绝时要求 400 和 `ACP model source unavailable`。两种均支持的键没有来源拒绝样本。隔离流只替代网关上游。每个支持来源开两个会话，第一个依次审批两项后完成、拒绝后取消、断流，第二个等待中停止。比对发送、读取、订阅的轮次及消息，旧轮次与晚到事件不得改变终态。
- 线协议组使用 `cli_workbench_acp_routes_isolate_projects_and_correlate_approved_turns`。Python 对端在两个项目使用同一 Claude 配置，覆盖旧响应、审批回复、跨项目拒绝、取消和退出。只将此路径计入 Claude。
- 员工组使用 `cli_workbench_employee_activity_is_scoped_between_turns`。本地模拟账号服务与员工进程，两轮审批由网关回调驱动。缺目标、目标错配或 S 返回 400，无效身份返回 401。异账号和匿名快照不得泄漏员工会话。停止后旧审批不得改变退出状态。

## 逐键预期与缺口

平台列限定 Unix 测试入口，Windows 未覆盖。S 按目标平台、驱动和发布条件决定，L 的例外单列。若 L 和 S 均不可用，仅能核对拒绝。各行实机缺口包含供应商或员工正式进程、实际模型和授权环境。

|规范键|平台|来源条件|轮次与等待|终态|正向与拒绝用例|实机|
|---|---|---|---|---|---|---|
|aionrs|Unix|Linux 禁 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|amp-acp|Unix|禁 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|antigravity|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|auggie|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|autohand|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|claude|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组＋线协议组|未测|
|codebuddy|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|codex|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|copilot|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|cortex-code|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|corust-agent|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|cursor|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|deepagents|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|dimcode|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|dirac|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|droid|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|gemini|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|glm-acp-agent|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|goose|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|grok|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|harn|Unix|禁 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|hermes|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|iflow|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|junie|Unix|仅 Linux GNU 可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|kilocode|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|kimi|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|kiro|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|mimo-code|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|nova|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|omp|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|openclaw|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|opencode|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|pi|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|poolside|Unix|S 不可用时可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|qoder|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|qwen|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|sigit|Unix|Linux 禁 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|snow|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|stakpak|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|trae|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|vibe|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|vtcode|Unix|可 L，S 按平台|3＋1 轮，双审批及取消|断连、退出|外部组|未测|
|employee-acp|Unix|仅授权 L|2 轮，逐轮审批|停止退出|员工组|未测|

## 统一回归记录方法

在获准的 Unix 主机保留 `ACP snapshot` 脱敏行。外部组每个成功回放来源对应两个就绪、执行和等待会话，完成、断连、退出各一个。员工组独立计一个会话，线协议组的两个项目作为补充样本。按键汇总来源拒绝和缺少正向回放的项目。macOS 另跑恢复用例核对原会话加载和无重发。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib cli_workbench_acp_activity_snapshot_all_profiles -- --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib workbench_recovery_acp_loads_original_without_replaying_a_turn
```
