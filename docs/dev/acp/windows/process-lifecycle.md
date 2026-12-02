# Windows ACP 进程生命周期技术回执

第 4 卡进程回收接线提交为 `6a4d216914`。**网关在进程创建窗口内异常退出的回收仍待补齐。** Windows x64 和 ARM64 的原生回归均待执行。

## 现有行为和影响

ACP 代理与宿主终端各用一个私有、不可继承、关闭即终止的 Job。Windows 先创建挂起的根进程，宿主成功分配 Job 后才恢复执行。分配失败会返回启动错误，并请求终止仍挂起的进程。宿主在创建成功后、分配 Job 前被强制终止时，关闭该 Job 无法回收尚未加入的挂起根进程。根进程此时尚未执行 ACP 或终端代码。分配成功后的异常退出已有进程树测试夹具，原生结果待回归。 [Job 接线](../../../../crates/libs/acp-host-io/src/windows_job.rs) · [客户端测试](../../../../crates/libs/acp-client/src/client/process_tests.rs)

持久队列 owner 单独启动，Windows 允许分离且确认子进程未归入任何 Job 后，才恢复运行。正常运行的 owner 应跨提交方退出继续工作，之后自行拥有其前台 ACP 进程。宿主 Job 阻止分离时返回启动失败。提交方若在已分离的 owner 恢复前被终止，同步检查和恢复流程也可能被截断，留下挂起的 owner，验收需与正常运行的 owner 存活分别记录。 [后台启动](../../../../crates/libs/acp-owner-process/src/queue_owner_process.rs) · [后台测试](../../../../crates/libs/acp-owner-process/src/queue_owner_process_tests.rs)

## 创建时归属的接入条件

- Win32 支持用 `CreateProcessW`、`STARTUPINFOEXW` 和 `PROC_THREAD_ATTRIBUTE_JOB_LIST` 在创建时绑定 Job。仓库的 Cargo 槽位用这条路径与 `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 一起向子进程传递限定的标准句柄。Windows 验收脚本使用同一组属性启动外层网关，输入接到 NUL，输出接到日志文件。这些脚本各自拥有原生进程句柄。 [Win32 进程创建属性](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute) · [Cargo 槽位](../../../../scripts/cargo_slot.py)
- 仓库固定使用稳定 Rust。标准库的 `spawn_with_attributes` 和属性列表仍需 nightly。锁定的 Tokio 1.54.1 将 `spawn_with` 放在 `tokio_unstable` 后，且回调须返回标准库的 `Child`。直接调用 Win32 得到的是原生句柄，稳定接口无法把它们重新装入当前的 Tokio `Child` 和三路 stdio。现有工具 Shell 也采用挂起后分配。当前 ACP 生产入口沿用原接线。 [标准库 CommandExt](https://doc.rust-lang.org/stable/std/os/windows/process/trait.CommandExt.html#tymethod.spawn_with_attributes) · [Tokio 1.54.1](https://docs.rs/tokio/1.54.1/tokio/process/struct.Command.html#method.spawn_with) · [工具 Shell](../../../../crates/libs/tool-shell/src/shell/termination_windows.rs)
- 补齐需要稳定的创建属性及异步子进程接口，或一条专用的 Windows 原生启动路径。后者需显式持有启动参数、环境、工作目录、进程句柄及异步管道。接入须保留 EXE、Node 和批处理入口现有的解析及参数限制，保留受管启动的环境清理、代理的双向协议管道、诊断的 stderr 重定向和终端输出，限制继承的句柄，并在嵌套 Job 拒绝时返回启动错误。持久 owner 继续走独立生命周期。 [命令构建](../../../../crates/libs/acp-host-io/src/spawn_command_options.rs) · [代理启动](../../../../crates/libs/acp-client/src/client/process.rs) · [终端接线](../../../../crates/libs/acp-host-io/src/terminal.rs)

## 原生验收判据

在 Windows 11 标准用户的 x64 和 ARM64 主机上，设置同步点，分别在子进程成功创建后尚未执行用户代码、以及子树已启动时强制终止网关。通过为本轮根进程及子进程持有的句柄确认退出，记录对应 PID、退出状态及同步点。验收外层 Job 应保持存活，避免它代为清理而掩盖网关缺口。另验证单个会话取消不会终止另一会话，终端 kill 和 release 只回收自有子树，已正常运行的持久 owner 在允许分离的宿主退出后仍存活，受限宿主明确拒绝启动 owner。

已有测试源码覆盖分配后的宿主退出、取消隔离、超时、启动失败、终端关闭和队列 owner 的分离行为。本轮未运行 Cargo、单测、打包或实机验证。创建窗口的可重复故障注入及原生回执仍待补齐。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-client --lib windows_acp_process_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-host-io --lib windows_acp_terminal_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-owner-process --lib windows_acp_owner_
```
