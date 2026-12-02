# DeepAgents 0.1.42 Windows 回执

第 39 卡已补候选制品合同、Windows 适配补丁和网关拒绝探针。x64 和 ARM64 的生产合同均为 `pending`。本轮读取官方发布制品及锁文件，核对来源、大小和摘要。运行验证待统一执行，Cargo、单元测试、安装打包及 Windows 实机验收均未运行。

| 架构 | 候选输入 | 生产门控 | 原生证据 |
| --- | --- | --- | --- |
| x64 | Node.js 22.22.3 官方 win-x64 ZIP、DeepAgents ACP 0.1.42、引擎 1.16.5 | 安装、发现和两个模型来源继续关闭 | 待回归 |
| ARM64 | Node.js 22.22.3 官方 win-arm64 ZIP、同版 npm 适配器与引擎 | 安装、发现和两个模型来源继续关闭 | 待回归 |

## 制品与文件策略

- npm 归档为 MIT 许可。上游入口是 `package/dist/cli.js`，引擎通过锁文件解析为 `deepagents@1.16.5`。候选以架构对应的绝对 `node.exe` 启动固定 JS 文件，npm 安装应使用同包的 `npm-cli.js` 和 `npm ci --ignore-scripts`，保留完整依赖锁。两个 npm 归档已核对 SHA-256、入口和许可文件摘要，并记录注册表 SHA-512 SRI。官方 Node ZIP 的 SHA-256 与发布清单相符，合同另记录 `node.exe` 与 `npm-cli.js` 摘要，签名链待取证。 [Windows 合同](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/deepagents.json) · [依赖锁](../../../../crates/libs/acp-agent-registry/src/managed_runtime/deepagents-lock.json) · [npm 发行元数据](https://registry.npmjs.org/deepagents-acp/0.1.42) · [Node 发布清单](https://nodejs.org/dist/v22.22.3/SHASUMS256.txt)
- 原版 0.1.42 的 `dist/cli.js` 广告 `loadSession=true`、MCP HTTP/SSE 为 false，`session/new` 未读取所选的 MCP 服务。文件读写在宿主回调失败时回退至本地后端。先在私有目录复验这两项原版差异，再应用 v5 守卫和 Windows overlay。补丁按 UTF-8/LF 写入，避免 Windows 默认字符集或换行改变受管文件摘要。 [现有 v5 合同](../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [补丁](../../../../patches/acp-model-source/deepagents)
- 候选沿用 v5 的宿主读写和失败关闭，屏蔽其余本地文件、编辑和 shell 工具。Windows overlay 只接受带独立凭据的会话回环 MCP 投影，原始 stdio 进程由宿主启动。投影工具仅凭单次批准执行，保留原 ACP 工具调用 ID。Win32 技能视图使用宿主投影的普通目录，访问正文和附件仍经 ACP 文件回调。改变技能列表、服务列表或投影凭据后，旧 ACP 连接拒绝 `session/load`，需要宿主重新核算授权并创建相应的新会话。
- 网关探针会查安装广告、精确安装拒绝、默认命令及安装发现、模型来源广告和两类选择拒绝。通过这些断言后仍上报 `deepagents_reviewed_windows_runtime_unavailable`，保留深度验收失败状态。可选提供私有输入目录 `SHIJU_ACP_WINDOWS_DEEPAGENTS_INPUTS`，探针会校验 ZIP、tgz 及指定成员并记录摘要。 [探针](../../../../scripts/acp_windows/deepagents.py)

## 任务 53 的共享接线

1. **安装和固定身份。** `managed_runtime/windows.rs` 的 `NativeArtifact::validate` 只接受独立 ZIP 和 PE 入口，路径校验还排除 npm 作用域目录中的 `@`。`managed_runtime/install.py` 的 Windows 分派无法消费 Node 加锁 npm 输入。增加固定 Node/npm 运行时类型，或使用经过复验的首方独立发行。务必钉住完整文件树、解释器 PE 机器类型和固定脚本，沿用私有 DACL、重解析点检查与原子发布。默认命令、安装发现和来源广告均应以实际安装身份为准。切勿使用 PATH 搜索 npm shim 作为替代入口。
2. **模型配置与二次验真。** `model_source/mod.rs::verify_session_model_config` 对启动前配置执行固定参数校验。DeepAgents 驱动随后追加 `--model openai:<id> --workspace <path>`，而 `acp-client/src/client/process.rs` 在真正启动时把最终参数传给 `windows.rs::verify_identity` 做原样比较。固定供应商入口与由宿主批准的动态参数必须分别验证。仅允许已绑定的模型、原工作区和私有回环中继，拒绝额外参数、环境覆盖、符号链接和入口替换。
3. **MCP 与技能。** `llm-runtime/src/acp/request.rs` 的受管 MCP launch 分派及 `vw-agent/src/session/llm/acp/model_source/mod.rs` 的投影发布名单没有 DeepAgents。`skill_mounts/mod.rs` 仍只给 Darwin ARM64 开门。将已核验的 Windows DeepAgents 接入宿主受审 MCP 投影，复用按调用 ID、工具名、实参和当前授权签发的一次性批准，强制交互审批。先证明候选的普通目录与网关 `SessionSkillView` 投影身份一致，再在同一受管入口启用技能。恢复时重建挂载与审批状态，覆盖撤权、跨项目和旧投影凭据拒绝。文件回调与 stdio 服务均须落在宿主现有的 Windows 文件、进程与权限边界。

## 统一回归

在两个架构的标准用户 Windows 11 各自从私有环境运行下列命令。先检查发布输入和拒绝基线，再使用同版原生制品验证启用后的深度场景。

```powershell
py -3 scripts/verify_acp_windows.py --agent deepagents --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_deepagents_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_deepagents
```

用原版及私有候选分别验证 ACP 协商与文件回退差异。候选准备时先对已校验的固定 npm 树应用 `apply.py` 并核对 v5 摘要，再应用 `apply-windows.py`。接线后覆盖安装取消与重试、幂等、重启发现、摘要篡改、模型绑定与账户错误、选择集变化、批准与拒绝、宿主拒写无回退、同 ID 结果续轮、取消、回放和子进程回收。使用无害 Python/Node stdio 夹具核实真实调用和原生进程架构，并分别记录回环及已授权的真实模型用例数、终态、网关和制品摘要及清理结果。
