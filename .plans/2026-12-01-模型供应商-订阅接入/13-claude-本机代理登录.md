# 任务 13：Claude Code 本机登录与代理会话

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「Claude Code 本机登录与代理会话」，并通过正式入口验证行为。

来源：[官方或上游说明](https://code.claude.com/docs/en/legal-and-compliance)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/claude_native.rs`
- 新建 `crates/vw-agent/src/provider/connections/claude_native_tests.rs`
- 复用并阅读 `crates/libs/acp-agent-registry/src/agent_registry.rs`
- 复用并阅读 `crates/libs/gateway-agent-apps/src/agent_apps_auth_start.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/claude_login.rs`

## 上下文

OpenCode 的 Claude Agent 依赖本机 Claude Code，并通过 SDK 获取模型和能力。ShiJu 已有原生 Claude 登录和 verified ACP 注册。

## 专属约束

以 Anthropic 许可为准，只接官方允许的本机运行时边界。需要第三方方案许可或该路径未获厂商许可时，本卡记录阻塞，产品保留授权的 Claude Code 原生入口和 Anthropic API Key。

## 实施步骤

1. 在获得授权的执行主机检测既有 Claude 登录和运行时，用官方支持的本机模式或现有 ACP 适配暴露模型、档位和会话事件。按支持范围绑定 agent runtime，处理缺少 CLI、无登录及 quota 事件。

## 测试与验收

- 新用例以 `model_connection_claude_native` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_claude_native`
- 预期失败。已登录的受支持本机运行时存在，但系统模型连接没有发现或将其错误当成普通 HTTP Key。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_claude_native`
- 验收证据。使用测试 ACP/CLI 边界证明模型、对话和取消，从未导出本机 OAuth 凭据。远端不适用场景返回明确状态。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。复用本机运行时测试接口，用虚构的受信 ACP/CLI 进程回报登录/模型/会话事件，实际网关状态与路由仍执行。
