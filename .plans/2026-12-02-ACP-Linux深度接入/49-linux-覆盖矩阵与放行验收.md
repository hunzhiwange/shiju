# 任务 49｜核对 42 个 ACP 的 Linux 能力矩阵

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】　依赖：批次 2、3

状态：未开始

目的：汇总逐架构、来源和能力证据，阻止发布状态超过实际验证范围。

来源：`BUILT_IN_AGENT_DEFINITIONS`、安装/能力查询与任务 5–48 的验证产物

会话范围：只处理覆盖和发布声明核验，修复文档或验证汇总逻辑。

## 文件

- 新建 `docs/shiju/acp-model-source/linux-support-matrix.md` 与 `scripts/verify_acp_linux_matrix.py`、`scripts/tests/test_verify_acp_linux_matrix.py`。
- 读取 `docs/dev/acp/mcp-acceptance/linux/` 以及全部脱敏报告，对照历史 `docs/shiju/acp-model-source/support-status.md` 和 `docs/shiju/acp-full-access/support-matrix.md`，标明新旧时间和适用平台。

## 步骤

1. 以正式注册表的 42 个规范 key 核对报告；数字员工采用内置专用列。按 key、架构、版本、来源记录安装、续轮/恢复、技能、MCP、审批、取消与清理。每个通过声明关联报告和摘要，检查候选提交、原生架构、执行路径与实际结果。
2. 显示已通过、明确不支持、待实机和阻塞的差别。逐项比对历史 macOS 已支持能力。两个架构按各自证据发布，原生安装成功不勾选客户端选模或挂载。存在未闭环、禁止抬升的组合时按源任务编号和角色记录接续路径。
3. 实现只读矩阵核验命令，校验 key 唯一性、报告双架构标签、摘要与完成字段。拒绝重复 key、缺关键证据却标通过、仅 fixture 自测或绕过正式能力条件的记录。引用任务 47 的四种包结果和任务 48 的公共、macOS 回归。任何对外发布另按现有授权。

## 测试计划

- 先写缺失 key、重复架构、未验证却标通过等失败用例，再实施并通过 `python3 -m unittest discover -s scripts/tests -p test_verify_acp_linux_matrix.py`。
- 运行 `python3 scripts/verify_acp_linux_matrix.py --evidence-root docs/dev/acp/mcp-acceptance/linux --matrix docs/shiju/acp-model-source/linux-support-matrix.md`。预期输出与注册表一致的 42 个 key 及各架构可用/受限计数，发布状态只能由当前证据推导。
- 交接验收矩阵完整性、失败组合和定位链接。已阻塞的适配器保留独立任务和最后证据，汇总不会将受阻项标绿。
