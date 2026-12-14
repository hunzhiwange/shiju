# 任务 13　校准-OpenCode-终端状态

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】 依赖：任务 2 分离后的 OpenCode 专用逻辑

状态：未开始

目的：复现截图中的 OpenCode 执行、权限和完成过程，保证原生报告和底栏判断不会互相覆盖。

来源任务：无

预计会话范围：只维护 OpenCode 专用信号，复用已落库的 OSC 和屏幕路径，不改通用观察器。

## 文件

- 新建：`crates/libs/app-launch/src/workbench_pty/opencode_tests.rs`
- 修改：`crates/libs/app-launch/src/workbench_pty/opencode.rs`、`crates/libs/app-launch/src/workbench_pty_tests.rs`
- 测试：`crates/libs/app-launch/src/workbench_pty/opencode_tests.rs`、`crates/libs/app-launch/src/workbench_pty_tests.rs`

## 上下文

当前 Activity::report 接受 OSC 7501 根状态并忽略带 id 的分支，screen_status 读取末端 12 行。备用屏幕本身不足以证明空闲，截图中完成耗时也无法证明正在执行。

对照 `/Users/xiangmin/worker/code/herdr/src/detect/manifests/opencode.toml` 与 `/Users/xiangmin/worker/code/herdr/src/integration/assets/opencode/herdr-tui-session.js`。区分宿主根汇总和插件选中会话语义。

## 测试计划

- 行为　复现截图中的 OpenCode 执行、权限和完成过程，保证原生报告和底栏判断不会互相覆盖。
- 失败验证测试　在 `crates/libs/app-launch/src/workbench_pty/opencode_tests.rs` 中新增 `cli_workbench_opencode_live_turn_evidence_wins_over_history`。先用备用屏幕中的普通答复、历史中断提示和无输入框空屏断言不能直接认定空闲。
- 失败验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_opencode_live_turn_evidence_wins_over_history`
- 预期失败原因　原逻辑在找不到工作提示时直接按 alternate_screen 判空闲，部分回答引用和过期底栏也可能误报。
- 通过验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_opencode_live_turn_evidence_wins_over_history`
- 开发验证　用上述过滤命中命名测试，逐项核对状态断言。
- 任务内验收　真实活动时 Working，当前权限或问答为 Blocked，确认输入态或根结束为 Idle，无证据为 None。重复刷新不消费终端内容。
- 统一回归　任务 28 用 OpenCode 与 Claude 并列验收，区分插件启用和未启用。
- 模拟策略　使用带尺寸的脱敏 PTY 字节回放，拆分 BEL、ST、UTF-8 和 OSC。截图仅提供界面上下文，不作为实际控制序列。

## 步骤

1. 在 opencode.rs 用测试路径属性接入新文件。补充根 working、blocked、idle、clear，子会话更新和清除、未知应用、畸形或重复字段、根清除后旧帧及重新上报的序列。
2. 先核对产品根信号的实际生命周期。有效根报告优先，子状态不覆盖根，清除后不复活旧屏幕。插件已有汇总时不在网关重新猜子会话归属。
3. 无有效上报时基于当前界面定位 permission_required、interrupt_hint_working 和 progress_bar_working。核实当前输入框或稳定结束条件，用版本证据区分问答、权限、取消、异常与完成。
4. 覆盖 Build、模型名、耗时、速度、引用旧提示、进度条、窄屏、重绘、切换会话和连续两轮。既有底栏用例用单独路径代表就绪，按真实样本补完整输入框，保留对历史提示、活动帧和根报告优先级的断言。新增单一路径无法证明空闲的反例。

## 验证

- 运行　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_opencode_live_turn_evidence_wins_over_history`
- 补充核对　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_pty_tracks_opencode_root_status_across_reads`
- 补充核对　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_opencode_follows_the_live_footer_until_native_status_arrives`
- 预期　真实活动时 Working，当前权限或问答为 Blocked，确认输入态或根结束为 Idle，无证据为 None。重复刷新不消费终端内容。
- 所需证据　保留红绿断言、退出码、有效用例数与失败数。给出原生上报和无插件两条时间线，列明来自产品实测、源码或合成边界的样本。
