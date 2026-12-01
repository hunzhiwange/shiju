# 任务 15：GitLab Duo 个人访问令牌

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5  
状态：未开始

目的：完成「GitLab Duo 个人访问令牌」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/plugin/provider/gitlab.ts:67)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/gitlab_pat.rs`
- 新建 `crates/vw-agent/src/provider/connections/gitlab_pat_tests.rs`

## 上下文

OpenCode 使用 PRIVATE-TOKEN 发现 GitLab Duo 模型，令牌与实例绑定。

## 专属约束

采用项目所需最小作用域。

## 实施步骤

1. 登记 GitLab 的 PAT 方法及实例参数，按 GitLab 官方规则设置鉴权和所需作用域，从当前项目发现有权限的 Duo 模型及受支持的工作流。用现有流处理执行普通会话。

## 测试与验收

- 新用例以 `model_connection_gitlab_pat` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_gitlab_pat`
- 预期失败。通用 Bearer 路径无法连到 GitLab PAT 工作流发现接口。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_gitlab_pat`
- 验收证据。PAT 到正确实例，模型受项目和权限限制。撤销或连接删除后请求被拒。SaaS 与自托管地址分别验证。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。本地服务模拟厂商授权、模型与推理响应。使用真实网关连接选择、作用域和协议分派。
