# 任务 16　校准-Claude-与-Codex-终端

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 3】 依赖：任务 11、12 的展示隔离与稳定判定

状态：未开始

目的：让 Claude Code、Codex 的工作台终端反映真实执行、等待和返回输入的过程。

来源任务：无

预计会话范围：处理 Claude Code、Codex 的产品判定和接线。沿用共用观察器，规则按公共 ID 隔离。

## 文件

- 新建：`crates/libs/app-launch/src/workbench_pty/activity/titles_tests.rs`
- 修改：`crates/libs/app-launch/src/workbench_pty/activity/titles.rs`
- 测试：`crates/libs/app-launch/src/workbench_pty/activity/titles_tests.rs`

## 上下文

当前 Claude 依赖首个转动字符与 ✳，Codex 依赖 Action Required 和旋转标志。标题可能被关闭、冻结或被项目名覆盖。托管和原生 Codex 共用展示判断。

核对 `/Users/xiangmin/worker/code/herdr/src/detect/manifests/claude.toml` 与 `/Users/xiangmin/worker/code/herdr/src/detect/manifests/codex.toml`。

## 专属约束

只改展示路径。不得修改恢复观察、权限确认、发送或自动重启条件。

## 测试计划

- 行为　让 Claude Code、Codex 的工作台终端反映真实执行、等待和返回输入的过程。
- 失败验证测试　在 `crates/libs/app-launch/src/workbench_pty/activity/titles_tests.rs` 中新增 `cli_workbench_activity_titles_live_turns`。先从现有 program_status 输入各产品的可复核执行序列，用独立的测试模块验证，再接入生产判断。
- 失败验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_titles_live_turns`
- 预期失败原因　标题关闭时，即使出现清晰的工作底栏或审批框，现有标题判断也返回未知。
- 通过验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_titles_live_turns`
- 开发验证　用上述过滤命中命名测试，逐项核对逐产品工作、交互和完成序列。
- 任务内验收　每个产品均有逐帧断言，工作时 Working，有可识别的交互等待时 Blocked，确认输入态为 Idle，空白、正文或串台样本不得产生假活动。
- 统一回归　任务 28 逐项核对原生列表的真实会话及已验证的状态边界。
- 模拟策略　复用真实 PTY 观察器或同入口的字节回放，只模拟外部 CLI 输出和时间推进。保留控制序列、原始宽高、分包及相邻帧，在输入正文嵌同样文字作反例。

## 步骤

1. 在 titles.rs 用测试路径属性加载独立测试。保持已有标题识别，补足标题关闭、普通标题和冲突信号时的判定。
2. Claude 核对 live_turn_working、live_blocked_form、bash_permission_prompt、MCP 问询和真实输入框。保留正确的标题路径，排除 transcript_viewer、模型菜单和引用的旧提示。
3. Codex 核对 osc_title_blocked、screen_working_fallback、trust_directory、live_strong_blocker。明确当前等待提示和工作标题冲突时的优先级，弱提示必须有布局佐证。
4. 验证两者标题开启与关闭、历史查看、后台任务和被清除的标题。委托给屏幕路径前确认当前应用身份，不把持久化项目标题当作状态。
5. 每个产品验证连续两轮、拒绝或取消、重绘、窗口变窄和引用旧提示。只把有明确证据的就绪信号映射为 Idle。无可区分信号时保留 None，记录无法验证的版本和路径。

## 验证

- 运行　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_titles_live_turns`
- 预期　每个产品均有逐帧断言，工作时 Working，需要人处理时 Blocked，确认输入态为 Idle，空白、正文或串台样本不得产生假活动。
- 所需证据　保留红绿断言、退出码、有效用例数与失败数。列明 Claude Code、Codex 各版本的样本来源、状态时间线、未提供的能力和反例。任一应支持的入口未接线或缺少必要样本时保留缺口。
