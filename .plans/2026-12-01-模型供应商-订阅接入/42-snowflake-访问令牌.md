# 任务 42：Snowflake Cortex PAT / Bearer

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5  
状态：未开始

目的：完成「Snowflake Cortex PAT / Bearer」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/snowflake-cortex.ts:84)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/snowflake_pat.rs`
- 新建 `crates/vw-agent/src/provider/connections/snowflake_pat_tests.rs`

## 上下文

OpenCode 将 PAT / Bearer 作为有账号表单的独立方法。

## 专属约束

明确显示 PAT 的账号作用域，遵循使用者的 Cortex 角色权限。

## 实施步骤

1. 登记账号和 PAT/Bearer 方式，规范受信 Cortex 地址及鉴权，选择该账号有权的模型和协议。使用通用密钥存储。

## 测试与验收

- 新用例以 `model_connection_snowflake_pat` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_snowflake_pat`
- 预期失败。手工 token 缺少账户参数，出现旧账号域或默认未配置地址。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_snowflake_pat`
- 验收证据。token 只发相符 Cortex 服务，断开或过期返回准确的状态，两种连接不互相覆盖。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
