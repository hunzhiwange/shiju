# iFlow 0.5.19 Windows 回执

双架构候选沿用 Darwin 固定版 `@iflow-ai/iflow-cli@0.5.19`，由原生 Node 22.22.3 加载 `bundle/entry.js --experimental-acp`。npm 归档包含 Apache-2.0 许可证。入口、引擎、锁文件和补丁的摘要已固定，归档 SRI 已与现有 `iflow-lock.json` 核对。两种 Node 制品均与官方发行摘要一致，已静态确认 PE 架构。供应商推荐在 Windows 安装 Node 22+ 后使用 npm，正式候选采用固定版。 [iFlow 文档](https://platform.iflow.cn/en/cli/quickstart) · [iFlow 原包](https://registry.npmjs.org/@iflow-ai/iflow-cli/-/iflow-cli-0.5.19.tgz) · [Node 官方摘要](https://nodejs.org/dist/v22.22.3/SHASUMS256.txt) · [独占合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/iflow.json)

| 架构 | iFlow 原包内的原生依赖 | 补充依赖 | 网关状态 |
| --- | --- | --- | --- |
| x64 | `x64-win32/rg.exe` 为 PE `0x8664`，锁中的两个 ConPTY 扩展均为 PE `0x8664` | 固定同架构 Node | 待共享安装与身份绑定 |
| ARM64 | npm 锁中的两个 ConPTY 扩展均为 PE `0xaa64`。iFlow 原包只有 x64 的 Windows ripgrep | 固定同架构 Node 和原生 ripgrep 15.2.0。ZIP 与 `rg.exe` 摘要已核对，PE 为 `0xaa64` | 待共享安装、身份绑定与替换版 ripgrep 兼容性验证 |

原版 `newSessionConfig` 先复制静态服务，再按服务名写入 `session/new.mcpServers`。同名覆盖仍可从固定原包中确认。原包 postinstall 脚本处理已有 ripgrep 文件。引擎按 `process.arch` 和 `process.platform` 查找内置文件，ARM64 的预期路径为 `vendors/ripgrep/arm64-win32/rg.exe`。ARM64 候选从 ripgrep 项目原生发行补该文件，需复验文件搜索和输出格式。 [ripgrep 15.2.0 发行](https://github.com/BurntSushi/ripgrep/releases/tag/15.2.0) · [Darwin ACP/MCP 历史](../mcp-acceptance/iflow.md) · [Darwin 技能对照](../skill-coexistence/iflow.md)

## 任务 53 接线

1. **首个断点是受管安装。** Windows `NativeArtifact::validate` 只接收独立 EXE，安装器只处理固定 ZIP，路径校验也拒绝 npm scope 的 `@`。`verify_native` 返回的参数无法绑定安装根目录内的脚本。沿用网关安装流程，增加固定 npm 锁的安装分支，在私有暂存目录关闭生命周期脚本，核对同架构 Node、锁定依赖及完整运行树，并将 Node 与绝对 JS 入口、固定 ACP 参数一起纳入发现和启动校验。仅对合法 npm scope 放行 `@`，延续普通文件、重解析点、大小写别名和设备名拒绝。ARM64 只从固定补充归档填入原生 ripgrep，保持原生架构与工具行为分别取证。核对自动升级禁用、Node 注入环境、MSI 启动 PATH 差异、冷装、取消、重试、幂等和篡改拒绝。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [安装器](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)
2. **受管模型和历史。** 原包两个 bundle 摘要与基础补丁输入相同，基础补丁写出固定 UTF-8 字节，避免 Windows 换行转换。iFlow 驱动的历史根和会话叶已接入共享的当前用户 DACL、所有者和重解析点检查。驱动现有参数断言只接收 `--experimental-acp`。共享脚本接线完成时，在生产入口先验证 Node、绝对脚本与完整原始参数，再让驱动核对 ACP 后缀并追加既有模型锁标记。发布受管改版前核对补丁后文件摘要，并验证私有目录内历史文件、路径替换拒绝、轮换凭据后的同 ID 恢复及跨租户隔离。固定模型和供应商登录分别用回环模型和获授权账号取证。 [模型驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/iflow.rs) · [基础补丁](../../../../patches/acp-model-source/iflow/apply.py)
3. **权限与挂载。** Linux 投影补丁以 `process.platform === "linux"` 作为入口，Windows 选中 Skill 也由共享门控统一拒绝。Windows 投影应绑定同一份受审制品与当前交互审批。沿用独立的项目与会话 MCP 来源、拒绝优先、一次性审批及撤权，不直接套用原版静态合并作为网关授权。复用已有客户端会话模式同步，验证取消终态后下一轮重施权限、同名覆盖、只读官方工具与 MCP 同轮的原调用 ID 及撤除后的零调用。分别检查未选静态服务的启动标记、旧批准重放及 stdio、HTTP、SSE 实际协商和拒绝。 [Linux 投影补丁](../../../../patches/acp-model-source/iflow/apply-linux-mcp.py) · [请求权限接线](../../../../crates/libs/llm-runtime/src/acp/request.rs) · [共享技能门控](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs)

## 统一回归

两种 Windows 11 原生架构各使用标准用户私有工作区。可选的 `SHIJU_ACP_WINDOWS_IFLOW_ARCHIVES` 指向本架构制品目录的绝对路径，文件名与发行 URL 尾段一致。探针会核对输入锁、基础补丁、npm 包和原生制品。当前网关拒绝安装和两种模型来源，负向探针的预期首个断点为 `iflow_windows_npm_entry_not_bound`。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_iflow_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_iflow_
py -3 scripts/verify_acp_windows.py --agent iflow --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

共享接线后，分别运行同版本原版和受管版。先核对真实 Node 和 ACP `initialize`、鉴权、首个模型回复、流终态、取消及进程回收，再按实际协商复验 `load` 或 `resume`、SSE 重连和重启后同 ID 恢复。用原版静态同名 MCP 与会话 MCP 对照覆盖顺序，再用受管版测试宿主批准、撤权、工具回传与隔离。分别归档回环和真实模型有效用例数、退出码、终态与回收观测。

本轮完成静态制品核对和测试编写。Cargo、单元测试、打包和 Windows 原生用例均未运行。两架构的实际 ACP 子进程、签名信任链、会话终态、回收记录和服务登录证据待回归。原生有效用例数为 0，双架构能力仍保持关闭。
