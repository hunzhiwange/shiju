# Pi Windows 回执

任务 48 仍为 `已阻塞`，阻塞位置已推进到受限工具/MCP 接线与原生验收。Windows x64、ARM64 的生产组件安装配方、发现身份和固定 Node/脚本入口已实现；`cli_local`、`session_model` 均保持关闭。本轮未运行安装、Cargo、单元测试、打包或实机验收。

## 当前生产实现

- `managed_runtime/windows/pi.json` 复用 Gemini 的 `components` 格式和生产安装器。每架构固定 253 个官方组件、18,245 个最终文件；不依赖新增 ZIP 托管，不执行 npm、生命周期脚本或构建工具。下载、原始文件树、补丁及最终文件树均有固定摘要，继续使用私有暂存、原子发布和重启后完整发现校验。
- 固定 Node 22.22.3、pi-acp 0.0.22、Pi 0.73.1。Node 及许可证来源与 Gemini 相同；许可证保留原字节，命名为 `LICENSE-Node.txt`，避免 `.node` 后缀被当作原生插件。两个架构分别选择原锁中的 Clipboard MSVC 插件，已静态检查对应 PE 机器类型和 DLL 标志。
- `node.exe` 的完整 argv 为安装根内的绝对 `node_modules/pi-acp/dist/index.js`，没有解释器开关或 npm 包装器。仅对 Windows 官方适配器 bundle 应用固定文本补丁：RPC 子进程使用同一 `process.execPath`，首参数是同一安装根内的 `engine/node_modules/@mariozechner/pi-coding-agent/dist/cli.js`。新建和加载会话均经过原版的同一 spawn 方法；拒绝 `PI_ACP_PI_COMMAND` 替代入口，保留原有 RPC 参数和恢复会话参数。
- Pi 驱动在写状态及凭据前调用 `verify_windows_acp_installation`，校验完整安装、解释器、脚本和全部 argv，再额外校验引擎入口摘要。Windows 分支不再把 Node 当作适配器脚本定位，不回退 PATH。非 Windows 驱动保留原入口。
- `PI_ACP_STATE_DIR` 沿用驱动按租户、项目、会话绑定的私有持久目录。存在绑定 relay 时，适配器将 HOME/USERPROFILE 指向驱动已创建的 `PI_CODING_AGENT_DIR`；RPC 禁用自动技能、扩展及提示模板。驱动复用上一轮 APPDATA/XDG/临时目录 DACL 接线，并启用连接环境隔离。受限工具没有因此获得支持。

## 原锁与输入追溯

生成器 `patches/acp-model-source/pi/freeze_windows.py` 仅下载和检查源材料、生成静态配方，不启动供应商进程、不装包、不编译、不打包。`windows-sources.json` 保存每个运行包的原锁位置、精确版本、SRI、归档 URL/SHA-256 和目标安装路径。

| 原始锁 | 固定源码提交 | SHA-256 |
| --- | --- | --- |
| pi-acp package-lock.json | `8be5f22769f71d759aa48d798416c56e8be101ef` | `e257ee4cbe345ee0de44714d34401ed2ed14de41abc2c6ed7511b1a3d923c606` |
| pi-mono package-lock.json | `781152fc24841dc54b22284514604048ebe5e2c9` | `25db3fdf4e786beb588bc37b9203891fbfd987a55853896f9a34b69c683be6bb` |

从原锁递归解析运行依赖、非可选 peer 及适用平台的可选依赖，保留嵌套版本和工作区来源。工作区链接消费同版本官方 npm 包，并核对发布元数据的 gitHead、dependencies 与原锁；两个直接输入另外核对上一轮已固定的完整归档和入口摘要。适配器 SDK 和引擎的依赖分别安装，避免不同 Zod/SDK 版本被扁平替换。

仅排除其它 OS/CPU 的可选包、纯类型声明包，以及交互终端可选 Koffi。原版 Pi TUI 仅在交互 Windows VT 输入中动态加载 Koffi，失败时无法区分 Shift+Tab 与 Tab；ACP RPC 不走此交互入口。纯类型包在排除前核对锁中 SRI 并检查只含声明、元数据和许可证。node-fetch 包内的 `@types/*.d.ts` 声明另记摘要，不作为运行文件发布；没有修改依赖的 JavaScript。

Pi 独占解包器不改变共享配方或通用 TAR 策略。固定 agent-base 7.1.4 原包同时包含 `package/./dist/index.js` 和 `package/dist/index.js`：仅对前者核对相同字节后跳过，物化唯一规范文件。长文件名采用受限 PAX path/size，忽略不会恢复的时间、所有者和旧 node-tar 描述；拒绝链接、稀疏数据、未声明文件和其它别名。Windows 私有暂存使用本地驱动器 verbatim 路径容纳 SDK 长路径，不更改系统策略。

## 当前边界及后续实施

`reviewed` 仅表示生产安装合约已固定，不能作为原生安全或功能通过的回执。两个模型来源仍为 false，网关不得公布验证版本或平台；适配器原版不实现挂载 MCP，Windows 的技能挂载和受限读取门禁继续拒绝。

共享 `AcpLaunchProfile::new_for_agent` 尚未允许 Pi。完整受限入口仍需宿主提供项目/技能只读、私有状态写入、仅模型通路和扩展外部子进程无凭据环境，并将经批准的 MCP 连接到 Windows 隔离进程和 Job 生命周期。不能直接启用 Darwin 补丁、以离线 stdio 隔离替代模型网络通路或放开终端。上述是剩余实施依赖，不再将 Node/npm 安装格式作为阻塞。

## 留待统一回归

新增独立 Rust 用例覆盖生产双架构合约、完整 Node/脚本/引擎身份及篡改、驱动 argv 边界；Python 用例覆盖原锁解析、可选架构筛选、真实共享组件入口装配、固定补丁、原包冗余成员、PAX、路径/链接拒绝及原生插件架构。只完成代码编写、静态源材料核对、修改文件格式化与差异检查，测试执行数为 0。

两种 Windows 11 原生标准用户环境分别执行，先提供当前架构授权网关产物：

```powershell
py -3 scripts/verify_acp_windows.py --agent pi --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p 'test_pi_windows*.py'
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_pi_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_pi_
```

探针现在走真实生产网关安装两次，核对完整文件树、发现后的绝对 argv 和幂等，再检查两种模型来源及版本/平台的准确拒绝。安装部分通过后仍以 `pi_windows_restricted_tools_not_bound` 停在受限工具边界，不能视为 deep 通过。后续还需冷装取消/重试、网关重启发现、篡改和架构不符、签名信任链及 x64/ARM64 原生原版握手，再做模型来源、鉴权、MCP 同 ID 续轮、审批拒绝/取消、恢复、撤除、秘密不出界和进程回收。当前双架构原生有效用例数均为 0。
