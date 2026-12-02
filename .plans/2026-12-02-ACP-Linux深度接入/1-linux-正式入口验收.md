# 任务 1｜建立 Linux 正式入口验收

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 1】　依赖：无

状态：未开始

目的：建立一个可按 ACP key 和架构重跑的正式入口验收。

来源：scripts/verify_acp_integration.py 的 platform_scenarios

会话范围：只做验收入口、公用生命周期检查和报告结构。适配器实现与供应商断言由各自任务接入。

## 文件

- 新建 `scripts/verify_acp_linux_backend.py` 与 `scripts/tests/test_verify_acp_linux_backend.py`。
- 读取并复用 `scripts/verify_acp_integration.py`、`scripts/verify_acp_approval.py`、`scripts/verify_acp_skill_coexistence.py` 与 `scripts/acp_model_source_fixture.py`。适配器模块由任务 5–46 创建。

## 步骤

1. 新入口固定参数 `--agent`、`--gateway-bin`、`--acp-bin`、`--aionrs-bin`、`--output`。仅接受当前注册表规范 key。使用仓库现有网关启动、请求和回环 fixture，校验非 root GNU、实际 ELF 架构和版本，不读取开发机凭据与个人配置。
2. 按 key 加载 `scripts/acp_skill_coexistence/<下划线形式的 key>_linux_acceptance.py` 的 `run(context)`。上下文提供临时 HOME、项目目录、绑定于本任务的网关和三个已校验的二进制路径，以及现有请求工具。模块以匿名化结构回报实际的安装/启动、模型、续轮、恢复、挂载、审批和清理阶段。凭据仅在进程内使用。先验证框架的成功和拒绝合同，缺模块、来源/能力缺证、空阶段、零断言或架构不符返回非零。
3. 报告逐阶段区分通过、明确不支持、受阻和失败。成功字段要求既有正式网关请求，也有上游/工具调用的实际效果。证据不落原始请求、OAuth 参数、配置原文、访问令牌。异常导出归类和退出码；结束收回自有环境。
4. 在两架构分别验证已有 `--linux-platform` 通路，保留开箱基线和后续回归可重跑命令。

## 测试计划

- 失败与通过使用 `python3 -m unittest discover -s scripts/tests -p test_verify_acp_linux_backend.py`。先写空报告、缺适配器模块、错架构、阶段缺证及密钥字段拒绝测试。实现前入口/拒绝合同缺失，完成后确认测试实数及预期拒绝。
- 基线运行 `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli --bin shiju && python3 scripts/verify_acp_integration.py --linux-platform --shiju "$CARGO_TARGET_DIR/debug/shiju"'`。
- 证据需含真实网关的选模、加载、取消、挂载和进程清理阶段及退出码。两个架构分开记录，不以 fixture 自测覆盖实机。
