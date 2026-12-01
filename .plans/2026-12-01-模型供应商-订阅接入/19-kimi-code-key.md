# 任务 19：Kimi Code 套餐 API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：完成「Kimi Code 套餐 API Key」，并通过正式入口验证行为。

来源：[官方或上游说明](https://www.kimi.com/code/docs/en/third-party-tools/opencode.html)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/kimi_code_tests.rs`

## 上下文

已核实的 models.dev 套餐条目为 `kimi-code-plan-cn / kimi-code-plan-global`。通用手工/环境 Key 按任务 5/6 提供的网关能力处理。

## 专属约束

不复制随目录变动的长模型清单。发布前核对官方文档、models.dev 当前条目与已授权账号结果。

## 实施步骤

1. 绑定 Kimi Code 地区、套餐地址和 Key。沿用真实客户端标识，按实际目录匹配 Anthropic 或 OpenAI 兼容接口。保留思考档位、强制思考与账号上下文限制。
2. 在网关注册该套餐的稳定连接。用 models.dev 已有的地区、协议、模型与 endpoint。只有厂商行为需要时才在本卡新建对应子模块。限制上游凭据的发送域，按选中连接而非模型名称选择档位。

## 测试与验收

- 新用例以 `model_connection_kimi_code` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_kimi_code`
- 预期失败。Kimi Code 套餐路由回落到 Moonshot 按量端点，或对只支持思考的模型发送关闭思考的请求。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_kimi_code`
- 验收证据。国内及国际都发送到正确套餐地址，权限不足和无效思考档位可区分。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。用基于已核实目录条目的缓存样本，以及本地上游请求记录和流响应。实际网关选择、路由转换与失败映射保持启用。
