# 任务 5：适配手工 API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 3】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「适配手工 API Key」，并通过正式入口验证行为。

来源：本次 ShiJu 模型供应商调研与仓库现状。

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 修改 `crates/libs/gateway-auth/src/lib.rs`
- 新建 `crates/vw-agent/src/provider/connections/manual_key.rs`
- 新建 `crates/vw-agent/src/provider/connections/manual_key_tests.rs`

## 上下文

通用 Key 覆盖 OpenAI、Anthropic、Gemini、xAI、Poe 及标准兼容厂商。协议适配决定鉴权头。账户槽位与保护措施由任务 1 提供。

## 实施步骤

1. 登记通用手工 Key 方法，供 models.dev 中明确元数据和已有协议的供应商使用。校验用户选定的供应商及自定义目标，凭据密封存在当前网关作用域。
2. 复用现有模型探测与请求转换，区分 OpenAI Bearer、Anthropic x-api-key、Gemini x-goog-api-key。额度或认证失败映射现有错误。保留配置和 CLI 呼叫入口的现有行为。

## 测试与验收

- 新用例以 `model_connection_manual_key` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_manual_key`
- 预期失败。通过远端网关保存后用普通会话请求。当前实现依赖桌面本地写入，网关侧没有对应选择，设备分离时断言失败。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_manual_key`
- 验收证据。远端网关保存、选择、执行、断开操作均可证实。三种协议的请求头正确且凭据不出现在 DTO。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。临时网关存储和实际转发，模型服务由本地 HTTP 捕获。
