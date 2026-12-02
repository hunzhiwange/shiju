# OMP 18.22.0 Windows 回执

任务 12 的实施状态为已阻塞。两种架构的网关受管合约均为 `pending`，安装和两种模型来源仍关闭。已固定候选身份、补充网关拒绝探针，并在 OMP 受管驱动写入私有配置前加上 Windows 隔离门禁。

## 候选制品

| Windows 原生目标 | 官方文件 | 字节数 | 上游 SHA-256 |
| --- | --- | ---: | --- |
| x64 | `omp-windows-x64.exe` | 254575104 | `3987213b123ff424d66aa061f916314007bcb07226fafe15da70e3abd87569d7` |
| ARM64 | `omp-windows-arm64.exe` | 237312000 | `384667e3bec511ced2a4f5b07ae7ea8ccffd138da0e45910768161b95813e6a2` |

发行 API 与发布的校验清单一致。Darwin ARM64 的摘要与仓库既有回执一致。上游以 Bun 1.4.4 构建，发布脚本分别指定 `bun-windows-x64-baseline` 和 `bun-windows-arm64`，因此候选入口是直接执行该架构的 EXE 并传入 `acp`。上游发布附 MIT 许可。本轮只核对发行及源码元数据，PE、实际解包依赖、签名状态、Smart App Control 兼容性和原生启动待核实。 [发行](https://github.com/can1357/oh-my-pi/releases/tag/v18.22.0) · [校验清单](https://github.com/can1357/oh-my-pi/releases/download/v18.22.0/SHA256SUMS.txt) · [发布构建](https://github.com/can1357/oh-my-pi/blob/v18.22.0/scripts/ci-release-build-binaries.ts) · [CI](https://github.com/can1357/oh-my-pi/blob/v18.22.0/.github/workflows/ci.yml) · [许可](https://github.com/can1357/oh-my-pi/blob/v18.22.0/LICENSE)

## 交给任务 53 的共享接线

1. **安装是首个静态断点。** `acp-agent-registry/src/managed_runtime/windows.rs` 的 `NativeArtifact` 要求 ZIP；`install.py` 的 `install_windows_native` 通过 `zipfile.ZipFile` 打开制品。OMP 发布的是裸 EXE。最小修复是在现有共享安装器中显式支持单文件原生 EXE，校验固定大小和摘要后放进同一私有暂存树，继续使用 PE 机器类型校验、树校验和原子发布。验证冷装、重试、幂等、篡改拒绝和 MSI 启动的网关发现。
2. **受管运行仍缺 Windows 隔离入口。** `acp-client/src/client/process.rs` 的 `managed_workspace_io` 分支对 OMP 限定 Darwin ARM64，使用 `sandbox-exec`；OMP 启动器还调用基于 Seatbelt 的 Cortex stdio 沙箱。任务 9 的 Windows LPAC 启动器走私有 stdio，禁止子进程和网络，未向 OMP 提供工作区访问边界及专属回环模型端口。最小接线须保留这些默认拒绝，在受控执行路径上只开放本次工作区及私有状态，并让 OMP 只能访问本次模型和批准后的 MCP 共用端点。可复用 OMP 转接器的逐次审批、执行前撤销检查和清理逻辑。需要在两架构实测回环以外零出站、子进程拒绝、路径/重解析点约束、拒绝与取消后下游零调用、Job 回收，再决定能力档位。
3. **技能与能力回读。** `llm-runtime/src/acp/skill_mounts/mod.rs::validate` 在 Windows 统一拒绝选中技能，OMP 当前覆盖层又依赖 Seatbelt。应把共享 Windows 技能视图的读取授权限定到本次已选来源，再接 OMP 的 `skills.customDirectories`。另外 `llm-runtime/src/acp/controls.rs::annotate_model_source` 把版本存在直接映射为 `Darwin arm64`，应从已验证的运行时身份回读实际平台，避免将固定版本当成 Windows 证据。
4. **公共探针传输。** `scripts/verify_acp_windows.py::Context.coexistence` 只提供 SSE 服务并固定按 `sse` 校验。现有受审 OMP 桥接是宿主启动批准的 stdio 服务，然后转给 OMP 私有 HTTP。为公共夹具增加可审计且按挂载传输校验的 stdio 模式，并保留同一调用 ID 续轮与拒绝零调用检查。先验证默认、挂载、撤除、拒绝四轮，再补带空格及非 ASCII 的 Windows 路径、读/写/编辑范围、真实恢复与取消、模型与账号回读、禁用扩展和全链路回收。上游 ACP 源码声明 `loadSession`、`resume`、HTTP 和 SSE，其 Windows 行为待实测。 [固定 ACP 源码](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/coding-agent/src/modes/acp/acp-agent.ts)

## 复验

原生 Windows x64 和 ARM64 各运行一次。可选变量 `SHIJU_ACP_WINDOWS_OMP_CANDIDATE` 指向取得的同架构官方 EXE 绝对路径时，探针在进入网关拒绝分支前校验文件大小、PE 架构及摘要。探针只读取候选制品。当前网关应拒绝安装、提供空启动规格、将两种模型来源标为不支持，随后以 `omp_managed_raw_exe_install_unavailable` 返回深度验收失败。

```powershell
py -3 scripts/verify_acp_windows.py --agent omp --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_omp_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_omp
```

本轮未运行 Cargo、单元测试、打包或实机探针。两架构有效运行用例均为 0。尚无运行终态、签名或调用/回收实测数据，回环及真实模型验收均待完成。
