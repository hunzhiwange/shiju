# 任务 37：Azure OpenAI / Foundry API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：完成「Azure OpenAI / Foundry API Key」，并通过正式入口验证行为。

来源：[官方或上游说明](https://opencode.ai/docs/providers/#deployments)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/azure_key.rs`
- 新建 `crates/vw-agent/src/provider/connections/azure_key_tests.rs`

## 上下文

OpenCode 额外收集 Azure 资源名，并允许手工 Key 或专用环境变量。

## 专属约束

手工和环境变量均属于同一 Azure Key 协议能力。

## 实施步骤

1. 配置受信 Azure 资源地址、API 版本和部署 ID，使用任务 5/6 的 Key 能力及 Azure 所需请求头。按已有 Azure 部署发现规则构建可选模型与默认选择。

## 测试与验收

- 新用例以 `model_connection_azure_key` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_azure_key`
- 预期失败。通用 Key 路径遗漏 Azure 部署名与资源参数。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_azure_key`
- 验收证据。选择部署后请求发到对应资源，鉴权头与版本正确，Azure CLI 不参与此连接。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
