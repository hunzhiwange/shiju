# 任务 41：Snowflake Cortex 浏览器 OAuth

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「Snowflake Cortex 浏览器 OAuth」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/snowflake-cortex.ts:93)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/snowflake_oauth.rs`
- 新建 `crates/vw-agent/src/provider/connections/snowflake_oauth_tests.rs`

## 上下文

OpenCode Cortex 插件支持账号/角色和浏览器 OAuth，按账号生成 Cortex 路由。

## 专属约束

厂商 OAuth 注册信息仅使用授权实例配置。

## 实施步骤

1. 对授权的 Snowflake 域绑定账号、可选角色与客户端，验证回调及刷新，构建当前角色可用模型与 Cortex 推理路由。

## 测试与验收

- 新用例以 `model_connection_snowflake_oauth` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_snowflake_oauth`
- 预期失败。切换 Snowflake 账号或角色会让通用配置仍使用旧端点和权限。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_snowflake_oauth`
- 验收证据。角色与账号切换可验证，错误不包含 token，过期可刷新或重登，正式协议能够流式转发。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
