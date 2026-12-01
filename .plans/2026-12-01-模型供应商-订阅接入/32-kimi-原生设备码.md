# 任务 32：Kimi 原生设备码与代理会话

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「Kimi 原生设备码与代理会话」，并通过正式入口验证行为。

来源：[官方或上游说明](https://www.kimi.com/code/docs/en/kimi-code-desktop/getting-started.html)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/kimi_native.rs`
- 新建 `crates/vw-agent/src/provider/connections/kimi_native_tests.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/kimi.rs`
- 复用并阅读 `crates/libs/app-auth/src/auth/kimi_account/native.rs`
- 复用并阅读 `crates/libs/gateway-agent-apps/src/agent_apps_auth_start.rs`

## 上下文

ShiJu 已有 Kimi 原生设备码授权、账号绑定与用量查询。Kimi 文档面向第三方通用推理提供 Kimi Code 套餐 Key。

## 专属约束

第三方 HTTP 推理通过 Kimi 公开套餐 Key 能力接入。原生运行时不支持指定模型或普通会话时保留明确状态，只暴露受支持的会话操作。

## 实施步骤

1. 复用现有官方 Kimi 运行时/Agent Apps，通过已授权主机提供 native 选择，并显示账号实际可用模型、状态和额度。使用既有运行时转发会话事件。此连接的凭据只交给授权 Kimi 运行时。

## 测试与验收

- 新用例以 `model_connection_kimi_native` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_kimi_native`
- 预期失败。原生 Kimi 账号可登录但系统设置缺少对应运行时选择及模型状态。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_kimi_native`
- 验收证据。原生账号连接、模型列表与代理会话生效，撤销后原生调用失败。套餐 Key 路由独立。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。复用本机运行时测试接口，用虚构的受信 ACP/CLI 进程回报登录/模型/会话事件，实际网关状态与路由仍执行。
