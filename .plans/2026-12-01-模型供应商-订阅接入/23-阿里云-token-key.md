# 任务 23：阿里云 Token Plan API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：完成「阿里云 Token Plan API Key」，并通过正式入口验证行为。

来源：[官方或上游说明](https://www.alibabacloud.com/help/en/model-studio/opencode)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/alibaba_token_tests.rs`

## 上下文

已核实的 models.dev 套餐条目为 `alibaba-token-plan-cn / alibaba-token-plan`。通用手工/环境 Key 按任务 5/6 提供的网关能力处理。

## 专属约束

不复制随目录变动的长模型清单。发布前核对官方文档、models.dev 当前条目与已授权账号结果。

## 实施步骤

1. 添加 Alibaba Token Plan 的地域/模型入口与已有通用认证。个人与团队的已有 Key 指向厂商规定的套餐地址，目录按套餐可用模型显示。
2. 在网关注册该套餐的稳定连接。用 models.dev 已有的地区、协议、模型与 endpoint。只有厂商行为需要时才在本卡新建对应子模块。限制上游凭据的发送域，按选中连接而非模型名称选择档位。

## 测试与验收

- 新用例以 `model_connection_alibaba_token` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_alibaba_token`
- 预期失败。Token Plan Key 连接后只出现 Coding Plan 或普通目录，地址不匹配。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_alibaba_token`
- 验收证据。覆盖个人及团队 Key 的授权结果和国区/国际区路由，证明其他阿里云连接可独立选用。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。用基于已核实目录条目的缓存样本，以及本地上游请求记录和流响应。实际网关选择、路由转换与失败映射保持启用。
