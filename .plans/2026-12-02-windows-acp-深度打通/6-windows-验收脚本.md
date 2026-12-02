# 任务 6 · Windows 网关与原生验收入口

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 1 · 依赖 无
- 状态 `未开始`
- 目的 建立同一 key 可独立重跑的 Windows ACP 原生深度检查。
- 来源 当前 Windows ACP 宿主及历史共存验收
- 会话范围 限定本卡所列入口、测试与必要接线。

## 文件

- `scripts/verify_acp_windows.py（新建）`
- `scripts/tests/test_verify_acp_windows.py（新建）`
- `docs/dev/acp/windows/README.md（新建）`

## 上下文

复用 scripts/acp_mount_integration.py、scripts/verify_acp_approval.py、scripts/verify_acp_skill_coexistence.py 的 ACP/SSE 与三轮策略判据。由本卡明确新 CLI、输入与输出，适配器卡不改公共解析器。

## 测试计划

- 失败与通过验证均运行 `py -3 -m unittest discover -s scripts/tests -p test_verify_acp_windows.py`。首先确认下面的目标断点，随后使用同一命令复跑。
- 以真实 Windows 文件/进程/协议行为证明结果，外部模型边界使用私有回环夹具。

## 实施步骤

为假成功先放反例，包括零轮次、只握手、错架构、借用旧调用 ID、拒绝轮触达服务、失败被吞。实现 `--agent <key> --gateway <绝对 exe> --expect deep` 及 `--list-agents`，原生启动临时回环网关或探测其子进程；管理私有目录、动态端口、独占会话和脱敏回执，统一非零退出及首失败记录。仅从内置 key 对应的 scripts/acp_windows/<key_with_underscores>.py 导入本卡定义的探针接口；同一探针记录该平台版本、模式、轮次和证据，不运行任意路径。子探针沉淀现有供应商协议差异，回环与真实模型分别报证。README 写明首次配置已授权私有账号、如何加载凭据引用、原始证据位置与清理。

## 完成证据

定向单测的正反对照均通过，`py -3 scripts/verify_acp_windows.py --list-agents` 与 42 项基线一致。用真实进程夹具跑网关、只读 MCP、SSE 及退出回执。证明两个不同 key 的探针可独立加载且私有目录/端口不串用。
