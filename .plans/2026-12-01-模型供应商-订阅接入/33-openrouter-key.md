# 任务 33：OpenRouter API Key 与账号模型发现

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5  
状态：未开始

目的：完成「OpenRouter API Key 与账号模型发现」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/openrouter.ts:92)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/openrouter_key.rs`
- 新建 `crates/vw-agent/src/provider/connections/openrouter_key_tests.rs`

## 上下文

OpenCode 用 Key 请求 /models/user，按账号配置限制可选模型并保留规范的请求来源。

## 专属约束

该卡负责 OpenRouter 多于通用方法的账号目录行为。

## 实施步骤

1. 复用通用 Key，发现当前连接的 OpenRouter /models/user，合并 models.dev 元数据。端点覆盖按既有安全边界核对，保留 OpenRouter 的协议和请求归属。

## 测试与验收

- 新用例以 `model_connection_openrouter_key` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_openrouter_key`
- 预期失败。账号 A 对同一目录模型允许时，切换到账号 B 仍会显示 A 的权限。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_openrouter_key`
- 验收证据。两套账号模型快照正确，发现失败和切换不泄露旧列表。普通会话使用当前账号 Key。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
