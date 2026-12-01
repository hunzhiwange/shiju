# 任务 6：适配网关环境变量 API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 3】  
依赖：任务 1、2、3  
状态：未开始

目的：完成「适配网关环境变量 API Key」，并通过正式入口验证行为。

来源：本次 ShiJu 模型供应商调研与仓库现状。

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/environment_key.rs`
- 新建 `crates/vw-agent/src/provider/connections/environment_key_tests.rs`

## 上下文

models.dev 的 env 列表有实际密钥和配置字段，AWS 区域、Vertex 项目与 ADC 路径等不能作为 Key。

## 实施步骤

1. 对明确的密钥变量登记环境连接，从当前执行网关进程解析，并按现有允许范围列为可选连接。响应仅包含方法名称和脱敏状态。
2. 云与构件的非密钥参数按语义处理，显式选择的账号或手工 Key 保持优先。验证变量缺失、移除和替换后的状态更新。

## 测试与验收

- 新用例以 `model_connection_environment_key` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_environment_key`
- 预期失败。将仅有地区配置的环境声明作为测试输入，当前通用 env 逻辑可把它当密钥。目标连接列表/选择断言失败。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_environment_key`
- 验收证据。环境 Key 只在授权主机解析，地区等非密钥值不参与鉴权，显式手工和订阅身份保持独立。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。用仓库环境覆盖 fixture 和本地 HTTP，避免污染真实机器全局变量。
