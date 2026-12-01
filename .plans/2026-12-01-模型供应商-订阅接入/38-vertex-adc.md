# 任务 38：Google Vertex AI ADC / 项目凭据

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「Google Vertex AI ADC / 项目凭据」，并通过正式入口验证行为。

来源：[官方或上游说明](https://opencode.ai/docs/providers/#vertex)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/vertex_adc.rs`
- 新建 `crates/vw-agent/src/provider/connections/vertex_adc_tests.rs`

## 上下文

OpenCode 从 ADC 和项目位置解析云凭据。Vertex Gemini、Anthropic 及 OpenAI 兼容模型各自选择适配。

## 专属约束

当前 Web 或远端调用者只可使用管理员明确授予且可追溯的主机身份。

## 实施步骤

1. 在授权网关主机读取官方 ADC，按项目、地区和模型生成受信请求端点。支持 ADC 就绪、失效、跨项目无权并记录选定的执行身份，复用对应协议和流。

## 测试与验收

- 新用例以 `model_connection_vertex_adc` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_vertex_adc`
- 预期失败。仅存在 GOOGLE_CLOUD_PROJECT/ADC 路径时旧通用逻辑会误识别 Key 或无法解析正确身份。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_vertex_adc`
- 验收证据。验证运行身份和资源权限、项目/区域隔离、模型协议路由，客户端不收集 ADC 内容。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地 SDK/命令测试替身只控制短期凭据与供应商结果，真实绑定、路由和协议仍执行。
