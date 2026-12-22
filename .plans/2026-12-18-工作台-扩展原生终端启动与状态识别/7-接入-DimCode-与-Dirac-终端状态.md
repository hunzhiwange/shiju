# 任务 7: 接入 DimCode 与 Dirac 终端状态

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】 依赖：批次 1

状态：未开始

目的：基于本机已安装产物核查并实现 `"dimcode"`（DimCode，命令 `dim`）与 `"dirac"`（Dirac CLI，命令 `dirac`）两款扩展原生 CLI 的分层状态识别。

来源任务：无

预计会话范围：仅修改 `activity/dim_dirac.rs` 并新建独立单测 `activity/dim_dirac_tests.rs`，与同批次其余任务零文件冲突。

## 文件

- 新建：
  - `crates/libs/app-launch/src/workbench_pty/activity/dim_dirac_tests.rs`
- 修改：
  - `crates/libs/app-launch/src/workbench_pty/activity/dim_dirac.rs`
- 测试：
  - `crates/libs/app-launch/src/workbench_pty/activity/dim_dirac_tests.rs`

## 上下文

本机已安装两款 Node CLI：`dimcode`（`/opt/homebrew/lib/node_modules/dimcode`，可执行文件 `dim`，`AppId::DimCode` 键为 `"dimcode"`）与 `dirac-cli`（`/opt/homebrew/lib/node_modules/dirac-cli`，可执行文件 `dirac`，`AppId::Dirac` 键为 `"dirac"`）。

## 专属约束

只在 `dim_dirac.rs` 内部通过 `#[cfg(test)] #[path = "dim_dirac_tests.rs"] mod tests;` 挂载单测，不修改 `activity.rs`、`osc.rs` 或 `launch.rs`。注意 `"dimcode"` 的可执行文件名为 `dim`，须确保传入错误 `app_id = "dim"` 时仍返回 `None`，仅对标准键 `"dimcode"` 生效（协议层内部可兼容 `app=dimcode` 与 `app=dim`）。发现无侵入状态上报环境变量时记录在模块顶部注释供任务 9 接线。

## 测试计划

- 行为：`program_status` 对 `"dimcode"` 与 `"dirac"` 准确识别经实证的 `Working`、`Blocked`、`Idle` 状态，拒绝正文同名文字干扰与非标准键 `"dim"` / `"shell"` 串台。
- 失败验证测试：`crates/libs/app-launch/src/workbench_pty/activity/dim_dirac_tests.rs` 中的 `cli_workbench_activity_dimcode_and_dirac_live_turns`
- 失败验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_dimcode_and_dirac_live_turns`
- 预期失败原因：`dim_dirac.rs` 初始桩函数恒返回 `None`，两款产品的活跃轮次帧与阻塞帧断言失败。
- 通过验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_dimcode_and_dirac_live_turns`
- 开发验证：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_dimcode_and_dirac_`
- 任务内验收：两款产品分别覆盖两轮交互流转、窄屏折行、纯 OSC 零 `vt100::Parser` 分配、正文干扰反例及 `"dim"`/`"shell"` 跨键隔离。
- 统一回归：任务 9 汇总环境变量接线并执行网关 46 项身份跨层回归。
- 模拟策略：使用真实 `WorkbenchPty` 回放从本机 `dimcode` 与 `dirac-cli` 源码核实的脱敏 ANSI/OSC 序列，不依赖外部网络。

## 步骤

1. 核查本机 `/opt/homebrew/lib/node_modules/dimcode` 与 `/opt/homebrew/lib/node_modules/dirac-cli` 源码，确认两款 CLI 是否原生支持 `OSC 7501`（及对应环境变量开关）、`OSC 9;4`、`OSC 0/2` 标题，以及交互 TUI/REPL 底部的工作状态指示、权限确认/提问面板与空闲输入提示符结构。
2. 在 `dim_dirac.rs` 末尾挂载 `#[cfg(test)] #[path = "dim_dirac_tests.rs"] mod tests;`，先编写失败测试 `cli_workbench_activity_dimcode_and_dirac_live_turns`。
3. 实现 `"dimcode"` 与 `"dirac"` 分层状态判定：
   - 优先消费 `snapshot.osc7501()`（兼容 `app=dimcode` / `app=dim` 与 `app=dirac`）及已核实的协议/标题信号；
   - 在有可见屏幕输出时按需检查有界底部行，区分当前活跃确认/提问阻塞框（`Blocked`）、底部执行/中断提示（`Working`）与空闲输入态（`Idle`）。
4. 验证重绘防抖、窗口缩窄、正文干扰反例、纯 OSC 零分配与 `"dim"`/`"shell"` 跨应用隔离，在模块顶部注释记录核查版本与环境变量结论。

## 验证

- 运行：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_dimcode_and_dirac_`
- 预期：两款产品的状态流转与反例隔离测试全部通过，失败数为 0。
- 所需证据：记录槽位号、双缓存目录绝对路径、两款产品核查版本与源码依据、失败与通过验证输出、有效测试数及任务 9 环境变量结论。
