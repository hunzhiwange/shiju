# 任务 31：OpenCode Console 服务账号 API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5  
状态：未开始

目的：完成「OpenCode Console 服务账号 API Key」，并通过正式入口验证行为。

来源：[官方或上游说明](https://opencode.ai/docs/console/harnesses/#base-urls)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/opencode_console_key.rs`
- 新建 `crates/vw-agent/src/provider/connections/opencode_console_key_tests.rs`

## 上下文

OpenCode 内置区分 Console 账号登录和服务账号 API Key。Console 推理和 Go 使用不同基础路径。

## 专属约束

只发送到供应商已确认的 Console 推理地址。

## 实施步骤

1. 给服务账号 Key 注册 Console 连接入口，绑定自身项目允许的工作区入口、目录和 API 基础地址。按 OpenCode Console 合约附加请求元数据与稳定会话标识。

## 测试与验收

- 新用例以 `model_connection_opencode_console_key` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_opencode_console_key`
- 预期失败。将 Console 服务账号 Key 连接普通会话时，当前没有正确的套餐/推理网关配置。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_opencode_console_key`
- 验收证据。模拟工作区的模型权限和流协议。Console 对话发到其正式路由，与 Go 用途和请求位置区分。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
