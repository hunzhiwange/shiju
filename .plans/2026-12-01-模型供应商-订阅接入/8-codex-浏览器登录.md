# 任务 8：Codex 旧版浏览器订阅登录

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「Codex 旧版浏览器订阅登录」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/openai.ts:60)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/codex_browser.rs`
- 新建 `crates/vw-agent/src/provider/connections/codex_browser_tests.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/codex_browser.rs`
- 复用并阅读 `crates/libs/app-routing-services/src/adapter_selection.rs`
- 复用并阅读 `crates/libs/model-transport/src/codex_oauth_transport.rs`

## 上下文

Agent Apps 已实现 Codex 浏览器流程、账号绑定和 legacy transport。它与 Sign in with ChatGPT 使用不同的账号材料和推理路由。

## 专属约束

仅复用仓库既有官方账号和经授权运行时链路。新直接订阅使用任务 7。

## 实施步骤

1. 复用本机浏览器流程及已认证网关账号作用域，完成回环后绑定选定连接。用 openai-codex 套餐模型查找并走现有 Codex transport。处理 host 不支持回环并提供可用方式提示。

## 测试与验收

- 新用例以 `model_connection_codex_browser` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_codex_browser`
- 预期失败。使用浏览器模式完成合法回环后，普通模型会话未登记该连接。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_codex_browser`
- 验收证据。状态不符、过期或跨用户回环被拒。合法回环绑定账号并仅使用批准的旧版 Codex 目标。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
