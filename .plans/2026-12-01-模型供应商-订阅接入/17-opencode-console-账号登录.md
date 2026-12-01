# 任务 17：OpenCode Console 账号设备授权

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「OpenCode Console 账号设备授权」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/opencode.ts:104)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/opencode_console_oauth.rs`
- 新建 `crates/vw-agent/src/provider/connections/opencode_console_oauth_tests.rs`

## 上下文

OpenCode Console 内置账号走设备流程与工作区选择，网关模型权限与当前工作区挂钩。

## 专属约束

若 Console 未向外部客户端开放本接法，记录授权阻塞和已确认支持的 Go 服务 Key 入口，二者单独验收。

## 实施步骤

1. 核对面向外部客户端的正式设备注册。允许时用授权的客户端 ID 启动、轮询、刷新，绑定选定工作区和推理服务，读取工作区可用模型。仅实现模型连接能力。

## 测试与验收

- 新用例以 `model_connection_opencode_console_oauth` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_opencode_console_oauth`
- 预期失败。通过 Console 设备授权拿到工作区后，系统没有该授权状态和模型。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_opencode_console_oauth`
- 验收证据。工作区切换刷新模型。未授权工作区及风控拒绝可见。请求和响应只属于选定工作区。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
