# 任务 18：OpenCode Go 套餐 API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：完成「OpenCode Go 套餐 API Key」，并通过正式入口验证行为。

来源：[官方或上游说明](https://opencode.ai/docs/console/harnesses/#sessions)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/opencode_go_tests.rs`

## 上下文

已核实的 models.dev 套餐条目为 `opencode-go`。通用手工/环境 Key 按任务 5/6 提供的网关能力处理。

## 专属约束

不复制随目录变动的长模型清单。发布前核对官方文档、models.dev 当前条目与已授权账号结果。

## 实施步骤

1. 绑定 Go 套餐公开推理地址及协议路径，使用现有会话 ID 生成 Go 要求的稳定会话头，按 Go 模型范围和响应限额处理。
2. 在网关注册该套餐的稳定连接。用 models.dev 已有的地区、协议、模型与 endpoint。只有厂商行为需要时才在本卡新建对应子模块。限制上游凭据的发送域，按选中连接而非模型名称选择档位。

## 测试与验收

- 新用例以 `model_connection_opencode_go` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_opencode_go`
- 预期失败。没有 Go 连接配置时，请求进入 Console 按量基础地址或缺少会话头。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_opencode_go`
- 验收证据。Go Key 只匹配 Go 地址，测试稳定会话头、模型可用范围和额度耗尽。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。用基于已核实目录条目的缓存样本，以及本地上游请求记录和流响应。实际网关选择、路由转换与失败映射保持启用。
