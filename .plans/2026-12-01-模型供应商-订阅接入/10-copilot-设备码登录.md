# 任务 10：GitHub Copilot 设备码登录

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「GitHub Copilot 设备码登录」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/github-copilot.ts:59)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/copilot_device.rs`
- 新建 `crates/vw-agent/src/provider/connections/copilot_device_tests.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/copilot.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/copilot_token.rs`
- 复用并阅读 `crates/libs/app-routing-services/src/adapter_selection.rs`
- 复用并阅读 `crates/vw-agent/src/model_relay/copilot_transport.rs`

## 上下文

已有 Copilot 托管 OAuth 和会话 Token 解析。OpenCode 按账号和 Copilot 模型详情确定端点和可用协议。

## 专属约束

使用既有 GitHub 客户端授权和域名允许规则。

## 实施步骤

1. 复用 Copilot 设备码流程并绑定 public/Enterprise 实例。校验席位、正确解析账号推理地址和 /models，依据 supported_endpoints 选择 Responses、Chat Completions 或 Messages。给用户展示真实不支持的能力。

## 测试与验收

- 新用例以 `model_connection_copilot_device` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_copilot_device`
- 预期失败。用 Enterprise 的设备流选中只支持 Messages 的模型，当前普通模型目录既没有该连接又不能按模型路由。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_copilot_device`
- 验收证据。不同实例令牌不会互发。无席位、设备码过期和账号切换处理正确。协议与流式工具调用均可验证。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
