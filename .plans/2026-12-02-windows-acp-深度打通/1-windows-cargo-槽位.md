# 任务 1 · Windows 原生 Cargo 槽位

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 1 · 依赖 无
- 状态 `未开始`
- 目的 把仓库当前只支持 POSIX 的槽位入口扩到 Windows，保留现有槽位和自有进程清理语义。
- 来源 当前 Windows ACP 宿主及历史共存验收
- 会话范围 限定本卡所列入口、测试与必要接线。

## 文件

- `scripts/cargo_slot.py`
- `scripts/tests/test_cargo_slot.py`

## 上下文

现有入口在 os.name != 'posix' 时直接拒绝，子进程组回收和祖先核对用 POSIX API。本卡独占槽位工具，Windows Rust 任务只在验证阶段等待其就绪。

## 测试计划

- 失败与通过验证均运行 `py -3 -m unittest discover -s scripts/tests -p test_cargo_slot.py`。首先确认下面的目标断点，随后使用同一命令复跑。
- 以真实 Windows 文件/进程/协议行为证明结果，外部模型边界使用私有回环夹具。

## 实施步骤

增加 Windows 原生测试，启动已知短命子进程、树形派生以及持有者/外部进程对照。现版本的 run 会在执行子命令前报不支持。以仓库现有原子 mkdir、owner.json、缓存环境、退出码为基础补 Windows 父子关系及 Job Object 收尾。覆盖 Ctrl+C、非零退出、并发领取、祖先持有继承和持有者无法确认的情况。避免按进程名或无所有权 PID 终止。

## 完成证据

命令在原生 PowerShell 的有效测试数和退出码；补跑 `py -3 scripts/cargo_slot.py cargo --version`，证明入口转交原生 Cargo 且退出后自有锁释放。在 macOS 运行 `python3 -m unittest discover -s scripts/tests -p test_cargo_slot.py`，复用原有测试。
