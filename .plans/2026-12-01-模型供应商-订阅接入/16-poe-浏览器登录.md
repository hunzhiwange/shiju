# 任务 16：Poe 浏览器授权换 API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「Poe 浏览器授权换 API Key」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/poe.ts:26)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/poe_oauth.rs`
- 新建 `crates/vw-agent/src/provider/connections/poe_oauth_tests.rs`

## 上下文

Poe 插件的浏览器流程最终返回可用于 Poe API 的 Key。过期时重新授权，Poe 用账号积分计费。

## 专属约束

手工 Poe API Key 复用通用方式和同一 Poe 端点。

## 实施步骤

1. 实现官方 Poe 浏览器 PKCE 流程，按期限存储返回 Key，接入现有 Poe 兼容 API 路由。返回的连接摘要标注 Poe 账号与积分计费属性。

## 测试与验收

- 新用例以 `model_connection_poe_oauth` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_poe_oauth`
- 预期失败。已登录的 Poe 授权响应没有路径创建可用的普通会话连接。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_poe_oauth`
- 验收证据。浏览器返回 Key 后可流式对话。过期显示需重登。Poe Key 和浏览器连接可各自选用。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
