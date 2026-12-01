# 任务 40：DigitalOcean Gradient 浏览器 OAuth

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「DigitalOcean Gradient 浏览器 OAuth」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/digitalocean.ts:45)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/digitalocean_oauth.rs`
- 新建 `crates/vw-agent/src/provider/connections/digitalocean_oauth_tests.rs`

## 上下文

OpenCode 有 DigitalOcean 浏览器授权与专属推理 Router 发现。

## 专属约束

现有 DigitalOcean Access Token 的通用入口按当前官方协议验证。

## 实施步骤

1. 依据官方许可注册 OAuth 客户端，绑定当前连接并处理刷新/撤销，使用账号 Gradient Router 发现实际模型，兼容推理经授权地址发出。

## 测试与验收

- 新用例以 `model_connection_digitalocean_oauth` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_digitalocean_oauth`
- 预期失败。旧目录只显示静态模型，浏览器授权完成无法发现账号的 Router。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_digitalocean_oauth`
- 验收证据。OAuth 状态和 Router 作用域正确。切换账号移除旧 Router。推理与断开有新证据。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
