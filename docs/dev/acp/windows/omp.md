# OMP 18.22.0 Windows 回执

任务 12 的实施状态为已阻塞。x64 与 ARM64 已配置固定 PE 的网关安装和发现，代码待原生回归。两种模型来源仍关闭，受管启动缺少 Windows 隔离接线。

## 固定制品

| Windows 原生目标 | 官方文件 | 字节数 | 上游 SHA-256 |
| --- | --- | ---: | --- |
| x64 | `omp-windows-x64.exe` | 254575104 | `3987213b123ff424d66aa061f916314007bcb07226fafe15da70e3abd87569d7` |
| ARM64 | `omp-windows-arm64.exe` | 237312000 | `384667e3bec511ced2a4f5b07ae7ea8ccffd138da0e45910768161b95813e6a2` |

发行 API 与发布的校验清单一致。Darwin ARM64 的摘要与仓库既有回执一致。上游以 Bun 1.4.4 构建，发布脚本分别指定 `bun-windows-x64-baseline` 和 `bun-windows-arm64`，因此候选入口是直接执行该架构的 EXE 并传入 `acp`。上游发布附 MIT 许可。本轮只核对发行及源码元数据，PE、实际解包依赖、签名状态、Smart App Control 兼容性和原生启动待核实。 [发行](https://github.com/can1357/oh-my-pi/releases/tag/v18.22.0) · [校验清单](https://github.com/can1357/oh-my-pi/releases/download/v18.22.0/SHA256SUMS.txt) · [发布构建](https://github.com/can1357/oh-my-pi/blob/v18.22.0/scripts/ci-release-build-binaries.ts) · [CI](https://github.com/can1357/oh-my-pi/blob/v18.22.0/.github/workflows/ci.yml) · [许可](https://github.com/can1357/oh-my-pi/blob/v18.22.0/LICENSE)

## 共享接线复核

1. **安装代码已接通。** 共享提交 `cdbd137ec0` 新增 `archive_format: "pe"`，OMP 两架构合约均已接入。固定 HTTPS 下载使用上表的长度和摘要，发布目录唯一文件为 `omp.exe`，注册参数为 `acp`。共享入口复用私有暂存、PE 机器类型校验、原子发布及落盘身份校验。安装使用固定摘要验证完整性，Windows 签名策略沿用系统默认。冷装、取消重试、幂等、篡改拒绝和 MSI 网关重启后的发现待实测。 [任务 53 回执](packaging.md)
2. **受管运行仍缺 Windows 隔离入口。** `acp-client/src/client/process.rs` 的 `managed_workspace_io` 分支对 OMP 限定 Darwin ARM64，使用 `sandbox-exec`；OMP 启动器还调用基于 Seatbelt 的 Cortex stdio 沙箱。任务 9 的 Windows LPAC 启动器走私有 stdio，禁止子进程和网络，未向 OMP 提供工作区访问边界及专属回环模型端口。最小接线须保留这些默认拒绝，在受控执行路径上只开放本次工作区及私有状态，并让 OMP 只能访问本次模型和批准后的 MCP 共用端点。可复用 OMP 转接器的逐次审批、执行前撤销检查和清理逻辑。需要在两架构实测回环以外零出站、子进程拒绝、路径/重解析点约束、拒绝与取消后下游零调用、Job 回收，再决定能力档位。
3. **技能与能力回读。** 任务 53 已停止发布 Darwin 历史版本及平台字段，OMP 探针已加入字段缺省断言。Windows 请求、供应商准备及扫描器分派仍拒绝未受审技能选集，OMP 当前覆盖层依赖 Seatbelt。待隔离入口就绪，把共享 Windows 技能视图的读取授权限定到本次已选来源，再接 OMP 的 `skills.customDirectories`。
4. **公共探针传输已接通。** 任务 53 已提供 `Context.coexistence(transport="stdio")` 和按传输校验的下游审计。待受管 OMP 能把该 stdio 服务转给同端口私有 HTTP 后，复用它验证默认、挂载、撤除、拒绝四轮，核对调用 ID 和拒绝后零调用。另补带空格及非 ASCII 的 Windows 路径、读/写/编辑范围、真实恢复与取消、模型与账号回读、禁用扩展和全链路回收。上游 ACP 源码声明 `loadSession`、`resume`、HTTP 和 SSE，其 Windows 行为待实测。 [固定 ACP 源码](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/coding-agent/src/modes/acp/acp-agent.ts)

## 复验

原生 Windows x64 和 ARM64 各运行一次。探针通过真实网关检查冷装、发布后发现、PE 架构、固定长度和摘要、幂等及篡改拒绝，然后恢复探针私有文件。安装后两种模型来源应继续显示不支持，私有新会话的选模请求均应被拒绝。探针记录脱敏结果，随后以 `omp_reviewed_windows_isolation_missing` 返回深度验收失败。

可选变量 `SHIJU_ACP_WINDOWS_OMP_CANDIDATE` 指向已取得的同架构官方 EXE 绝对路径，探针额外校验其长度、PE 架构及摘要。设 `SHIJU_ACP_WINDOWS_OMP_STOCK=1` 可增加原版对照。探针复制已经校验的网关安装文件，重新核验私有副本，在 Job 中查询版本及进程架构，再由网关诊断入口发起 ACP 初始化。诊断使用私有状态、离线参数并关闭扩展和 LSP。该对照只观察启动与握手，网关受管深度验收仍返回非零。

```powershell
py -3 scripts/verify_acp_windows.py --agent omp --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_acp_windows_omp.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_omp_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_omp
```

本轮未运行 Cargo、单元测试、打包或实机探针。两架构有效运行用例均为 0。尚无运行终态、签名或调用/回收实测数据，回环及真实模型验收均待完成。

## 2026-12-03 快速续查

当前共享工作区的 `process-sandbox/src/windows.rs::spawn` 仍仅接受 Job、EXE 和参数，固定使用系统目录作为 cwd，并创建不授予网络及子进程权限的 LPAC。没有工作区、模型配置或专属回环端点的传入接口。`acp-client/src/client/process.rs` 的 OMP 分支仍在启动前要求 Darwin ARM64。首个实施断点没有解除，模型能力继续关闭，任务保持已阻塞。

本轮补齐安装探针的身份复核：幂等安装返回后和篡改夹具恢复后，重新检查固定长度、PE 架构及 SHA-256，避免仅凭安装状态回读就记录成功。新增 4 个独立单测方法，覆盖 x64/ARM64 正反架构、同长度篡改、截断、相对/链接入口、网关能力及未经审计的版本/平台身份拒绝；同步更新安装复核次数断言。测试已编写，未运行。

已评估的替代路径：普通 Job 只能收容生命周期，不能替代 OMP 所需的文件和网络隔离；现有离线 LPAC 不能承载 OMP 的 HTTP 模型与 MCP；Darwin Python/Seatbelt 启动器不能作为 Windows 实现。未以这些路径开启能力，也未修改冻结共享文件。

任务 53 需提供可绑定本次私有状态、只读工作区和唯一模型/MCP 端点的 Windows 受控执行接口，并在 ACP 宿主接入等效启动路径；之后本卡才可替换平台拒绝和启动器。外部验收仍需 x64、ARM64 标准用户 Windows 11 环境及对应网关产物。上述命令留待统一回归，本轮没有新增运行证据。
