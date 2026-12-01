# 任务 21：Z.ai 与智谱 GLM Coding Plan API Key

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】  
依赖：任务 1、2、3、5、6  
状态：未开始

目的：完成「Z.ai 与智谱 GLM Coding Plan API Key」，并通过正式入口验证行为。

来源：[OpenCode 源码](/Users/xiangmin/worker/code/opencode-dev/packages/ai/src/providers/zai-coding-plan.ts:14)

## 文件

- 修改 `crates/vw-agent/src/provider/connections.rs`
- 新建 `crates/vw-agent/src/provider/connections/glm_coding_tests.rs`

## 上下文

已核实的 models.dev 套餐条目为 `zai-coding-plan / zhipuai-coding-plan`。通用手工/环境 Key 按任务 5/6 提供的网关能力处理。

## 专属约束

不复制随目录变动的长模型清单。发布前核对官方文档、models.dev 当前条目与已授权账号结果。

## 实施步骤

1. 配置 Z.ai 与智谱对应的 Coding Plan 地址与协议能力。优先使用目录提供的协议，按已识别的 Chat、Messages、Responses 路由限制处理。只开放经厂商确认的组合。
2. 在网关注册该套餐的稳定连接。用 models.dev 已有的地区、协议、模型与 endpoint。只有厂商行为需要时才在本卡新建对应子模块。限制上游凭据的发送域，按选中连接而非模型名称选择档位。

## 测试与验收

- 新用例以 `model_connection_glm_coding` 为过滤前缀，先在上列测试文件编写行为断言。
- 失败验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_glm_coding`
- 预期失败。选择 Coding Plan 后当前实现使用标准按量地址或目录没有按付费方案拆开。
- 通过验证命令 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_glm_coding`
- 验收证据。国区与国际区指向实际套餐协议，套餐与按量 Key 独立，GLM 推理或工具流模型能力正确。记录每条验证命令退出码、实际运行和失败测试数。
- 模拟边界。用基于已核实目录条目的缓存样本，以及本地上游请求记录和流响应。实际网关选择、路由转换与失败映射保持启用。
