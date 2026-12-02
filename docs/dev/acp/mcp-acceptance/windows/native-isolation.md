# Windows ACP 原生隔离第 9 卡回执

Windows 宿主入口使用每次启动独有的低权限 AppContainer 身份。恢复主线程前校验身份、进程 Job、零能力和实际访问检查结果。网络、进程创建和宿主工作区访问由系统限制。宿主通过私有标准流处理经授权的调用。管道使用当前登录会话 SID，仅将已连接的子端继承给指定进程。启动期间的句柄持有进程原子加入 Job，随宿主异常退出一并回收。

支持范围限无网络能力、无需创建子进程、通过宿主协议读取授权内容的原生可执行文件。隔离进程仍可访问其 Windows 私有 profile 及系统明确授予低权限 AppContainer 的资源。需要直接工作区挂载、网络、Unix socket 或宿主配置文件映射的适配器继续保留能力门禁。正常退出和取消会执行 profile 删除。如果宿主被强制退出，Job 负责撤销进程与管道，磁盘及注册表 profile 可能残留，后续请求使用新身份。

待任务 53 在 Windows 11 x64、ARM64 标准用户环境分别运行以下命令。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-host-io --lib windows_acp_isolated_
```

测试已编写，覆盖协议读文件、跨工作区拒绝、其他会话进程隔离、直连拒绝与授权回环服务计数、取消和宿主异常退出。两种架构的通过用例数、实际服务端计数及系统清理证据待回归。本轮未运行 Cargo、单元测试、打包或实机验收，适配器支持状态未据此升级。

实现依据见 [AppContainer 启动](https://learn.microsoft.com/en-us/windows/win32/secauthz/implementing-an-appcontainer)、[进程启动属性](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute) 与 [管道访问控制](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)。
