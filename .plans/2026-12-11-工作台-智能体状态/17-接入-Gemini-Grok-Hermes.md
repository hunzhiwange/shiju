# 任务 17　接入-Gemini-Grok-Hermes

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 3】 依赖：任务 1、11、12 的身份与通用判定接口

状态：未开始

目的：让 Gemini、Grok、Hermes 的工作台终端反映真实执行、等待和返回输入的过程。

来源任务：无

预计会话范围：处理 Gemini、Grok、Hermes 的产品判定和接线。沿用共用观察器，规则按公共 ID 隔离。

## 文件

- 新建：`crates/libs/app-launch/src/workbench_pty/activity/interrupt.rs`、`crates/libs/app-launch/src/workbench_pty/activity/interrupt_tests.rs`
- 修改：`crates/libs/app-launch/src/workbench_pty/activity.rs`
- 测试：`crates/libs/app-launch/src/workbench_pty/activity/interrupt_tests.rs`

## 上下文

三者有终端中断、取消和等待提示。grok 是 ACP 键，原生公共 ID 是 grokbuild。不能按所有应用共享的 Esc 字样直接判断。

查阅 `/Users/xiangmin/worker/code/herdr/src/detect/manifests` 下 gemini.toml、grok.toml、hermes.toml。

## 测试计划

- 行为　让 Gemini、Grok、Hermes 的工作台终端反映真实执行、等待和返回输入的过程。
- 失败验证测试　在 `crates/libs/app-launch/src/workbench_pty/activity/interrupt_tests.rs` 中新增 `cli_workbench_activity_interrupt_live_turns`。先从现有 program_status 输入各产品的可复核执行序列，用独立的测试模块验证，再接入生产判断。
- 失败验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_interrupt_live_turns`
- 预期失败原因　这三个正式入口未接入按应用区分的状态规则，活动帧目前无法映射出 Working。
- 通过验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_interrupt_live_turns`
- 开发验证　用上述过滤命中命名测试，逐项核对逐产品工作、交互和完成序列。
- 任务内验收　每个产品均有逐帧断言，工作时 Working，有可识别的交互等待时 Blocked，确认输入态为 Idle，空白、正文或串台样本不得产生假活动。
- 统一回归　任务 28 逐项核对原生列表的真实会话及已验证的状态边界。
- 模拟策略　复用真实 PTY 观察器或同入口的字节回放，只模拟外部 CLI 输出和时间推进。保留控制序列、原始宽高、分包及相邻帧，在输入正文嵌同样文字作反例。

## 步骤

1. 在 activity.rs 先用测试路径属性加载 interrupt_tests.rs。确认产品样本后接入 interrupt.rs，按本组 ID 注册命中分支，不改其他产品的默认值。
2. Gemini 用 esc_cancel_working 和 apply_or_allow_change 对照取消提示与变更确认，区分正文和底栏。
3. Grok 以 grokbuild 分派，核验标题、权限范围选择、问答、等待工具和活动底栏。进度信号只有在本版本实际发送且格式已验证时采用。
4. Hermes 对照标题、危险命令审批、澄清问题、凭据输入和中断提示。只匹配面板框架，不读取凭据值。
5. 每个产品验证连续两轮、拒绝或取消、重绘、窗口变窄和引用旧提示。只把有明确证据的就绪信号映射为 Idle。无可区分信号时保留 None，记录无法验证的版本和路径。

## 验证

- 运行　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_interrupt_live_turns`
- 预期　每个产品均有逐帧断言，工作时 Working，需要人处理时 Blocked，确认输入态为 Idle，空白、正文或串台样本不得产生假活动。
- 所需证据　保留红绿断言、退出码、有效用例数与失败数。列明 Gemini、Grok、Hermes 各版本的样本来源、状态时间线、未提供的能力和反例。任一应支持的入口未接线或缺少必要样本时保留缺口。
