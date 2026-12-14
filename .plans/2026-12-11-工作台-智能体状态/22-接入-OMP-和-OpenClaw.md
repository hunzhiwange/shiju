# 任务 22　接入-OMP-和-OpenClaw

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 5】 依赖：任务 6 的样本与任务 21 写完 activity.rs

状态：未开始

目的：让 OMP、OpenClaw 的工作台终端反映真实执行、等待和返回输入的过程。

来源任务：无

预计会话范围：处理 OMP、OpenClaw 的产品判定和接线。沿用共用观察器，规则按公共 ID 隔离。

## 文件

- 新建：`crates/libs/app-launch/src/workbench_pty/activity/omp_openclaw.rs`、`crates/libs/app-launch/src/workbench_pty/activity/omp_openclaw_tests.rs`
- 修改：`crates/libs/app-launch/src/workbench_pty/activity.rs`
- 测试：`crates/libs/app-launch/src/workbench_pty/activity/omp_openclaw_tests.rs`

## 上下文

herdr 为 OMP 提供插件示例，未提供这两项的同名清单。OpenClaw 的后台服务日志与交互终端要分开核实。

查阅 `docs/testing/workbench-activity/native-gaps.md` 和 `/Users/xiangmin/worker/code/herdr/src/integration/assets/omp/herdr-agent-state.ts`。

## 专属约束

先落实有证据的产品。缺少任何必要版本的有效信号时标出具体缺口，禁止写恒定 None 的伪接入。

## 测试计划

- 行为　让 OMP、OpenClaw 的工作台终端反映真实执行、等待和返回输入的过程。
- 失败验证测试　在 `crates/libs/app-launch/src/workbench_pty/activity/omp_openclaw_tests.rs` 中新增 `cli_workbench_activity_omp_openclaw_live_turns`。先从现有 program_status 输入各产品的可复核执行序列，用独立的测试模块验证，再接入生产判断。
- 失败验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_omp_openclaw_live_turns`
- 预期失败原因　现有分派无法消费这两个应用的已验证事件或活动区域，持续执行阶段仍为未知。
- 通过验证命令　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_omp_openclaw_live_turns`
- 开发验证　用上述过滤命中命名测试，逐项核对逐产品工作、交互和完成序列。
- 任务内验收　每个产品均有逐帧断言，工作时 Working，有可识别的交互等待时 Blocked，确认输入态为 Idle，空白、正文或串台样本不得产生假活动。
- 统一回归　任务 28 逐项核对原生列表的真实会话及已验证的状态边界。
- 模拟策略　复用真实 PTY 观察器或同入口的字节回放，只模拟外部 CLI 输出和时间推进。保留控制序列、原始宽高、分包及相邻帧，在输入正文嵌同样文字作反例。

## 步骤

1. 在 activity.rs 先用测试路径属性加载 omp_openclaw_tests.rs。确认产品样本后接入 omp_openclaw.rs，按本组 ID 注册命中分支，不改其他产品的默认值。
2. OMP 按已验证事件区分轮次开始、执行、等待、结束与清除。无插件时只接受本版本可复现的交互区域信号，不复制 Pi 规则。
3. OpenClaw 使用已核实的交互入口和界面结构。服务启动、健康检查、连接中、网关日志及排队提示不得直接表示正在执行。
4. 无专用报告时验证本产品可见提示与回到输入态的证据。已有上报按应用和会话校验，禁止自动写入用户插件或配置。
5. 每个产品验证连续两轮、拒绝或取消、重绘、窗口变窄和引用旧提示。只把有明确证据的就绪信号映射为 Idle。无可区分信号时保留 None，记录无法验证的版本和路径。

## 验证

- 运行　`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_omp_openclaw_live_turns`
- 预期　每个产品均有逐帧断言，工作时 Working，需要人处理时 Blocked，确认输入态为 Idle，空白、正文或串台样本不得产生假活动。
- 所需证据　保留红绿断言、退出码、有效用例数与失败数。列明 OMP、OpenClaw 各版本的样本来源、状态时间线、未提供的能力和反例。任一应支持的入口未接线或缺少必要样本时保留缺口。
