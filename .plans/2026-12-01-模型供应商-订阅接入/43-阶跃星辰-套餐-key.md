# 任务 43：阶跃星辰 Step Plan API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：接通国内和国际区 Step Plan 账号的套餐 Key 及普通模型会话。

来源：[阶跃星辰套餐说明](https://platform.stepfun.com/step-code) · [OpenCode 目录快照](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/models-dev/snapshot.txt)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/stepfun_plan_tests.rs`

## 上下文

本地 OpenCode 目录含 `stepfun-step-plan` 和 `stepfun-ai-step-plan`。Step Plan 国区和国际区各自使用官方套餐 Key 与基础地址。

## 实施步骤

1. 按已核实的地区条目注册 Step Plan 连接，将两个地域选择接到通用手工及网关环境 Key。绑定对应套餐上游地址和模型，标准 StepFun 开放平台作为独立连接。
2. 用当前目录推导可用模型和协议。复用普通流式处理，解决套餐限额与模型不可用状态。网关继续按选中的连接发送凭据。

## 测试与验收

- 新用例以 `model_connection_stepfun_plan` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_stepfun_plan`
- 预期失败。使用国区和国际区构造会话，通用 StepFun 入口不能同时选择独立套餐目标与账单范围。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_stepfun_plan`
- 验收证据。两个地区的 Key 到对应套餐端点，成功流式响应可转发。标准 API 与套餐不串用，额度耗尽保留当前计费选择。记录退出码及实际测试数。
- 模拟边界。实际网关选择和协议栈运行，HTTP 服务替身记录套餐/标准路径与区域并发送上游格式的事件。
