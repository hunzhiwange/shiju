# 任务 29：KUAE Cloud Coding Plan API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：完成「KUAE Cloud Coding Plan API Key」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/core/src/models-dev/snapshot.txt)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/kuae_coding_tests.rs`

## 上下文

已核实的 models.dev 套餐条目为 `kuae-cloud-coding-plan`。通用手工/环境 Key 按任务 5/6 提供的网关能力处理。

## 专属约束

不复制随目录变动的长模型清单。发布前核对官方文档、models.dev 当前条目与已授权账号结果。

## 实施步骤

1. 用目录提供的套餐条目注册 KUAE Cloud 连接，核对官方地址、模型和模型协议后接入手工 Key。
2. 在网关注册该套餐的稳定连接。用 models.dev 已有的地区、协议、模型与 endpoint。只有厂商行为需要时才在本卡新建对应子模块。限制上游凭据的发送域，按选中连接而非模型名称选择档位。

## 测试与验收

- 新用例以 `model_connection_kuae_coding` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_kuae_coding`
- 预期失败。目录条目存在但无法产生已授权的 KUAE 套餐会话配置。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_kuae_coding`
- 验收证据。定向证明套餐绑定、模型和协议可用，并正确处理认证失败。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。用基于已核实目录条目的缓存样本，以及本地上游请求记录和流响应。实际网关选择、路由转换与失败映射保持启用。
