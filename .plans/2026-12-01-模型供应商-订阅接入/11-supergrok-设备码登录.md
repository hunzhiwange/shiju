# 任务 11：SuperGrok 设备码订阅登录

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「SuperGrok 设备码订阅登录」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/xai.ts:40)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/supergrok_device.rs`
- 新建 `crates/vw-agent/src/provider/connections/supergrok_device_tests.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/xai.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/xai_refresh.rs`
- 复用并阅读 `crates/libs/model-transport/src/xai_oauth_transport.rs`

## 上下文

xAI 原生托管设备 OAuth 已存在，OpenCode 将 SuperGrok 和手工 Key 注册到 xai 的两个方法。

## 专属约束

沿用 ShiJu 真实客户端标识及 xAI 正式授权。

## 实施步骤

1. 复用 xAI 设备流程和 token 轮换，只在授权 xAI 目标发送订阅凭据。用现有 xAI 响应适配验证套餐模型、实际支持的传输和重登。普通 xAI Key 继续走通用路径。

## 测试与验收

- 新用例以 `model_connection_supergrok_device` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_supergrok_device`
- 预期失败。在存在 XAI_API_KEY 时选订阅设备连接，旧普通聊天优先使用环境凭据。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_supergrok_device`
- 验收证据。同一 xAI 模型明确区分订阅和 Key。刷新、撤销、过期和响应流可观察。未满足套餐权限时状态明确。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
