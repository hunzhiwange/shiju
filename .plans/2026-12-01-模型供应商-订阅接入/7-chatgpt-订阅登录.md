# 任务 7：ChatGPT 订阅 OAuth

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「ChatGPT 订阅 OAuth」，并通过正式入口验证行为。

来源：[官方或上游说明](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/chatgpt.rs`
- 新建 `crates/vw-agent/src/provider/connections/chatgpt_tests.rs`
- 复用并阅读 `crates/libs/agent-app-services/src/auth_accounts.rs`
- 复用并阅读 `crates/libs/app-auth-core/src/flow.rs`

## 上下文

OpenCode 的 chatgpt.ts 用 Sign in with ChatGPT，官方文档规定动态注册、浏览器回环和公开 Responses。

## 专属约束

公开开源/本机授权与付费/远程托管资格分别核对。缺少已许可注册或真实账号时，先完成接线与模拟验证，按证据标记受阻范围。

## 实施步骤

1. 使用 ShiJu 官方认可的身份和稳定 host ID。校验 PKCE、state、nonce、签发者、受众与订阅推理 scope，连接后可刷新和撤销。以账号 /v1/models 权限及 openai-chatgpt 元数据生成模型。调用公开 /v1/responses，使用 stream=true 和 store=false。

## 测试与验收

- 新用例以 `model_connection_chatgpt` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_chatgpt`
- 预期失败。身份登录成功但缺少订阅 scope 时，系统的推理可用状态断言失败。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_chatgpt`
- 验收证据。身份与推理授权可区分。有授权的流式推理使用公开端点。额度或撤销后无 API Key 回落。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
