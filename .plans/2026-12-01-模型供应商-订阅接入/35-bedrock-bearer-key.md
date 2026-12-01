# 任务 35：AWS Bedrock API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：完成「AWS Bedrock API Key」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/amazon-bedrock.ts:49)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/bedrock_key.rs`
- 新建 `crates/vw-agent/src/provider/connections/bedrock_key_tests.rs`

## 上下文

OpenCode 为 Bedrock 注册手工 API Key 和 AWS_BEARER_TOKEN_BEDROCK，区别于 SigV4。

## 专属约束

仅 AWS_BEARER_TOKEN_BEDROCK 可作为自动 Key。

## 实施步骤

1. 配置受信 Bedrock 地区端点及模型和 Bearer，复用通用 Key 与环境机制并验证 Bedrock 的实际请求能力。

## 测试与验收

- 新用例以 `model_connection_bedrock_key` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_bedrock_key`
- 预期失败。现有通用 Key 入口在 Bedrock 配置中把 region 当作 Key 或鉴权方式不匹配。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_bedrock_key`
- 验收证据。模型也支持 Profile 时依然按照选中连接发 Bearer，地区互相隔离。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
