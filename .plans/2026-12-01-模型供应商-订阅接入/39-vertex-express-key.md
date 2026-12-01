# 任务 39：Google Vertex AI Express Mode API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：完成「Google Vertex AI Express Mode API Key」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/google-vertex.ts:118)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/vertex_express_key.rs`
- 新建 `crates/vw-agent/src/provider/connections/vertex_express_key_tests.rs`

## 上下文

OpenCode 的 Vertex 插件将 GOOGLE_VERTEX_API_KEY 识别为 Express Mode Key，与 ADC 项目变量明确分开。

## 专属约束

仅公开支持的 Express Mode 模型和 API 方式可用。

## 实施步骤

1. 按官方 Express Mode 地址及支持协议绑定 API Key，校验供应商类型和项目参数。复用通用 Key，保留普通 Gemini API Key 和 Vertex ADC 独立。

## 测试与验收

- 新用例以 `model_connection_vertex_express_key` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_vertex_express_key`
- 预期失败。Express Key 进入 Vertex ADC 或 Gemini 按量接口，目标与认证断言失败。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_vertex_express_key`
- 验收证据。Express 连接路由正确，项目配置不会变成 Key，区分不支持的模型与认证失败。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
