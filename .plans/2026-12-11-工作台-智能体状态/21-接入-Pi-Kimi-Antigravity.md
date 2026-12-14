# 任务 21　接入-Pi-Kimi-Antigravity

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 4】 依赖：任务 17 写完 activity.rs 的分派入口

状态：未开始

目的：让 Pi、Kimi、Antigravity 的工作台终端反映真实执行、等待和返回输入的过程。

来源任务：无

预计会话范围：处理 Pi、Kimi、Antigravity 的产品判定和接线。沿用共用观察器，规则按公共 ID 隔离。

## 文件

- 新建：`crates/libs/app-launch/src/workbench_pty/activity/indicators.rs`、`crates/libs/app-launch/src/workbench_pty/activity/indicators_tests.rs`
- 修改：`crates/libs/app-launch/src/workbench_pty/activity.rs`
- 测试：`crates/libs/app-launch/src/workbench_pty/activity/indicators_tests.rs`

## 上下文

Pi 有工作文本和边框，Kimi 的月相与点阵标记依赖当前布局。Antigravity 的原生公共 ID 是 agy。对照真实版本确认审批能力。

查阅 `/Users/xiangmin/worker/code/herdr/src/detect/manifests` 下 pi.toml、kimi.toml、antigravity.toml 与产品可用的事件来源。

## 测试计划

- 行为　让 Pi、Kimi、Antigravity 的工作台终端反映真实执行、等待和返回输入的过程。
- 失败验证测试　在 `crates/libs/app-launch/src/workbench_pty/activity/indicators_tests.rs` 中新增 `cli_workbench_activity_indicators_live_turns`。先从现有 program_status 输入各产品的可复核执行序列，用独立的测试模块验证，再接入生产判断。
- 失败验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_indicators_live_turns`
- 预期失败原因　三个应用在分派中尚无专用判定，有持续工作或当前授权面板时仍返回 None。
- 通过验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_indicators_live_turns`
- 开发验证　用上述过滤命中命名测试，逐项核对逐产品工作、交互和完成序列。
- 任务内验收　每个产品均有逐帧断言，工作时 Working，有可识别的交互等待时 Blocked，确认输入态为 Idle，空白、正文或串台样本不得产生假活动。
- 统一回归　任务 28 逐项核对原生列表的真实会话及已验证的状态边界。
- 模拟策略　复用真实 PTY 观察器或同入口的字节回放，只模拟外部 CLI 输出和时间推进。保留控制序列、原始宽高、分包及相邻帧，在输入正文嵌同样文字作反例。

## 步骤

1. 在 activity.rs 先用测试路径属性加载 indicators_tests.rs。确认产品样本后接入 indicators.rs，按本组 ID 注册命中分支，不改其他产品的默认值。
2. Pi 观察 working_literal 和 working_border。若已有明确上报则优先，禁止仅按回答中的 Working 一词定性。未证实阻塞形态时记录能力缺口。
3. Kimi 区分 current_approval_panel、question_panel、后台任务状态、月相与点阵转动。静态月亮图案和历史面板为负例。
4. Antigravity 核对 permission_prompt、trust_prompt、question_prompt、底部取消提示和转动标志。确保只匹配 agy 终端，不接管桌面登录或变更认证权限。
5. 每个产品验证连续两轮、拒绝或取消、重绘、窗口变窄和引用旧提示。只把有明确证据的就绪信号映射为 Idle。无可区分信号时保留 None，记录无法验证的版本和路径。

## 验证

- 运行　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_indicators_live_turns`
- 预期　每个产品均有逐帧断言，工作时 Working，需要人处理时 Blocked，确认输入态为 Idle，空白、正文或串台样本不得产生假活动。
- 所需证据　保留红绿断言、退出码、有效用例数与失败数。列明 Pi、Kimi、Antigravity 各版本的样本来源、状态时间线、未提供的能力和反例。任一应支持的入口未接线或缺少必要样本时保留缺口。
