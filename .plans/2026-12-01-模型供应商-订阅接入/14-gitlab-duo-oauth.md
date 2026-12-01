# 任务 14：GitLab Duo 浏览器 OAuth

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「GitLab Duo 浏览器 OAuth」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/gitlab.ts:130)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/gitlab_oauth.rs`
- 新建 `crates/vw-agent/src/provider/connections/gitlab_oauth_tests.rs`
- 复用并阅读 `crates/libs/model-transport/src/upstream.rs`

## 上下文

OpenCode 的 GitLab 插件绑定签发实例，并通过 gitlab-ai-provider 按项目发现 Duo 模型与工作流。

## 专属约束

自托管实例的 OAuth 注册由其管理员配置，不能用其他实例的客户端身份。

## 实施步骤

1. 按 GitLab 公开的 OAuth 合约使用正确客户注册和回环，保存实例标识，按账号及项目探测 Duo 工作流模型，串行刷新会轮换的 refresh token。复用 ShiJu 协议桥，按授权实例执行普通会话。

## 测试与验收

- 新用例以 `model_connection_gitlab_oauth` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_gitlab_oauth`
- 预期失败。构造两个 GitLab 实例时，无方式可让 OAuth token 与工作目录的 Duo 目录和端点一起绑定。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_gitlab_oauth`
- 验收证据。切换实例、项目和 OAuth 账号会更新模型。错误实例不能取得 token。并发刷新只消费一次，Duo 流正确恢复。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
