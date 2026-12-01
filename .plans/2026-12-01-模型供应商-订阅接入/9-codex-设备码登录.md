# 任务 9：Codex 旧版设备码订阅登录

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「Codex 旧版设备码订阅登录」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/openai.ts:184)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/codex_device.rs`
- 新建 `crates/vw-agent/src/provider/connections/codex_device_tests.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/codex_device.rs`
- 复用并阅读 `crates/libs/gateway-agent-apps/src/agent_apps_auth_start.rs`
- 复用并阅读 `crates/libs/model-transport/src/codex_oauth_transport.rs`

## 上下文

已有设备码签发、轮询和 Codex Token 刷新。设备码可以用于无本机浏览器的支持场景。

## 专属约束

复用现有许可。设备码开启条件沿用官方账号能力。

## 实施步骤

1. 用原设备码适配和账户存储提供网关会话，正确传播轮询间隔、过期、取消和拒绝。在设备码经授权成功后发布同一用户选择的 Codex 模型和转发绑定。

## 测试与验收

- 新用例以 `model_connection_codex_device` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_codex_device`
- 预期失败。一次 pending→成功的设备授权无法从普通模型连接页选用。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_codex_device`
- 验收证据。待授权、降速、过期和取消行为有覆盖。成功后的请求命中同一账号的受信 Codex 模型。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
