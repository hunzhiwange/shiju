# 任务 22：阿里云 Coding Plan API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：完成「阿里云 Coding Plan API Key」，并通过正式入口验证行为。

来源：[官方或上游说明](https://www.alibabacloud.com/help/en/model-studio/coding-plan-faq)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/alibaba_coding_tests.rs`

## 上下文

已核实的 models.dev 套餐条目为 `alibaba-coding-plan-cn / alibaba-coding-plan`。通用手工/环境 Key 按任务 5/6 提供的网关能力处理。

## 专属约束

不复制随目录变动的长模型清单。发布前核对官方文档、models.dev 当前条目与已授权账号结果。

## 实施步骤

1. 添加两地 Coding Plan 连接预设，依据厂商协议选套餐专属 base URL，保留已有 Alibaba 模型协议转换。
2. 在网关注册该套餐的稳定连接。用 models.dev 已有的地区、协议、模型与 endpoint。只有厂商行为需要时才在本卡新建对应子模块。限制上游凭据的发送域，按选中连接而非模型名称选择档位。

## 测试与验收

- 新用例以 `model_connection_alibaba_coding` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_alibaba_coding`
- 预期失败。Coding Plan Key 到普通 DashScope 地址或与 Token Plan 混为同一条连接。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_alibaba_coding`
- 验收证据。国区、国际区与普通 API 路由区分。Claude 类工具协议和额度错误可验证。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。用基于已核实目录条目的缓存样本，以及本地上游请求记录和流响应。实际网关选择、路由转换与失败映射保持启用。
