# 任务 36：Azure OpenAI / Foundry Entra ID

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「Azure OpenAI / Foundry Entra ID」，并通过正式入口验证行为。

来源：[官方或上游说明](https://opencode.ai/docs/providers/#azure)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/azure_entra.rs`
- 新建 `crates/vw-agent/src/provider/connections/azure_entra_tests.rs`

## 上下文

OpenCode 使用已登录 Azure CLI 的租户、订阅和资源，发现部署并将 catalog 模型绑定到部署名。

## 专属约束

调用只读的 CLI/资源能力，使用受信 Azure 域名和当前用户明确授权。

## 实施步骤

1. 复用经授权执行主机上的 az 登录，按租户与订阅从官方方式解析短期 token，并查 Azure 资源和部署清单。将部署作为可选模型并调用匹配的模型协议。

## 测试与验收

- 新用例以 `model_connection_azure_entra` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_azure_entra`
- 预期失败。同模型在两个订阅有不同部署名时，旧目录直接向公共模型 ID 发请求。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_azure_entra`
- 验收证据。租户、订阅、资源和部署 ID 正确。对缺登录和无权限给出明确错误，验证实际流。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地 SDK/命令测试替身只控制短期凭据与供应商结果，真实绑定、路由和协议仍执行。
