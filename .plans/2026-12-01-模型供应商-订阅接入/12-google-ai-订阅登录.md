# 任务 12：Google AI 套餐 OAuth

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「Google AI 套餐 OAuth」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/google-ai-plan.ts:83)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/google_ai_plan.rs`
- 新建 `crates/vw-agent/src/provider/connections/google_ai_plan_tests.rs`
- 复用并阅读 `crates/libs/model-protocol/src/native_gemini.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/gemini_refresh.rs`

## 上下文

OpenCode 的 google-ai-plan 插件受开关保护，使用订阅允许的 Gemini 模型和 Interactions 个人额度接口，与 Google Cloud ADC 及 Gemini Key 分开。

## 专属约束

OpenCode 客户端注册信息不能用于 ShiJu。Google 未公开或未许可的部分标记阻塞，保留已完成的证据。

## 实施步骤

1. 先确认 ShiJu 获准的 Google OAuth 客户端和额度接口。将 OAuth 同意、令牌身份校验、刷新以及 Google 要求的 DPoP 接到网关。注册独立套餐目录，按授权模型向官方个人额度接口发送 Bearer。

## 测试与验收

- 新用例以 `model_connection_google_ai_plan` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_google_ai_plan`
- 预期失败。用明示授权的假账号执行时，现有 Gemini 路由向 API Key 端点发送 x-goog-api-key 或无法选择套餐。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_google_ai_plan`
- 验收证据。使用个人额度地址、Bearer 和正确流。账号授权撤销、无套餐、临时限流区分。Gemini API Key 与套餐各自可选。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
