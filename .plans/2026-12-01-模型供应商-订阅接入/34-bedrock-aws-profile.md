# 任务 34：AWS Bedrock Profile / SSO

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「AWS Bedrock Profile / SSO」，并通过正式入口验证行为。

来源：[官方或上游说明](https://opencode.ai/docs/providers/#bedrock)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/bedrock_profile.rs`
- 新建 `crates/vw-agent/src/provider/connections/bedrock_profile_tests.rs`

## 上下文

OpenCode 的外部连接使用 AWS Profile/默认凭据链，区域和身份参数与 Key 区分。

## 专属约束

使用仓库依赖中可用的官方接口或最小支持路径。角色/服务账号由当前网关已有权限委托。

## 实施步骤

1. 在运行主机通过 AWS 官方凭据链获取允许的 profile 或 SSO 身份，按 region 与模型合约执行 SigV4。按需枚举基础模型/推理配置，限制当前授权用户选择主机身份。

## 测试与验收

- 新用例以 `model_connection_bedrock_profile` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_bedrock_profile`
- 预期失败。环境存在 AWS_REGION 时无法取得安全的选中 profile/模型路由。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_bedrock_profile`
- 验收证据。角色或 SSO 过期给出重登提示。正确区域、服务签名和模型配置可捕获，跨用户绑定被拒。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地 SDK/命令测试替身只控制短期凭据与供应商结果，真实绑定、路由和协议仍执行。
