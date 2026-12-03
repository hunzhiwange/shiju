# Codex ACP 2.5.0 Windows 回执

x64 与 ARM64 已新增固定 Node ZIP＋ACP tgz＋完整引擎 tgz 的生产组合安装接线，安装合约为 `reviewed`，两种模型来源开关仍关闭。各架构 53 个文件／33 个 PE 映像已在非 Windows 主机离线制备、应用补丁与核对摘要；尚无 Windows 原生安装/运行回执。后文固定制品和历史缺口为前序依据，当前实现与回归入口见 [模型连接记录](../model-connection-acceptance/windows/codex.md)。 [双架构合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/codex.json)

## 固定制品

| 制品 | 归档 SHA-256 | 原版入口 SHA-256 |
| --- | --- | --- |
| Codex ACP 2.5.0，两架构共用 `dist/index.js` | `9206b1543a9e997e7ffcf1be3d5dab60dc3d43b672f1de6dd30ff2a7ca1c280e` | `15de6b2dd5203876a48b12861378bcf87040d623ab2159e05052dc9d54c32b16` |
| Codex 0.165.0 x64 `bin/codex.exe` | `53ebec84d5a380bbb654a796e695576a4dbd2c228ec9bc02982f2013f261969d` | `d4b2e6a054ea1dfe53217f9d8942c5f8a9f4b76171a1e0bb76ced5759915300a` |
| Codex 0.165.0 ARM64 `bin/codex.exe` | `1552083d87ed064880f652cadcdf472e1f3acfde2f6f2c73965a9d591c3b3217` | `f8a536fc74dc05de2ea84c0fff9f92e95fd78e076cc0dc578c837f6ff00daa1d` |

下载上述归档及同版 Darwin arm64 引擎、npm 包装器，核对 SHA-512 与 npm 固定版本的 `dist.integrity`。Darwin 引擎入口与历史回执的 `a4509915…9e9a85a` 一致。适配器声明 Apache-2.0，依赖声明允许 `@openai/codex@^0.165.0`，因此原版对照也须固定到 0.165.0。引擎两包声明 Apache-2.0，附带语音组件的第三方声明。双架构 PE 头分别为 `0x8664`、`0xaa64`，主入口、代码模式宿主、命令运行器及沙箱安装器均带 PE 证书表，随包 `rg.exe` 无证书表。Authenticode 签名信任、npm 签名与溯源验证、干净环境的实际运行时依赖和重分发条件待复核。 [适配器](https://registry.npmjs.org/@agentclientprotocol/codex-acp/-/codex-acp-2.5.0.tgz) · [包装器](https://registry.npmjs.org/@openai/codex/-/codex-0.165.0.tgz) · [x64](https://registry.npmjs.org/@openai/codex/-/codex-0.165.0-win32-x64.tgz) · [ARM64](https://registry.npmjs.org/@openai/codex/-/codex-0.165.0-win32-arm64.tgz) · [上游 0.165.0](https://github.com/openai/codex/releases/tag/rust-v0.165.0) · [Darwin 原版与受管对照](../mcp-policy-audit/coexistence/codex.md)

Windows 补丁在原有 model-source 补丁之后应用。补丁后入口摘要为 `289ef5606eb359f7498faed83234a18562442e966480987a003e11c046cb6d37`。保留适配器的 `package.json`，将平台包的 `vendor/<target>` 子树放到同级 `engine/`。在这个布局中，ACP app-server、浏览器登录和 `cli` 分支都直接启动绝对路径的 `engine/bin/codex.exe`，拒绝 `CODEX_PATH` 覆写，避免原版 npm 回退和 Windows shell 转义。受管启动保持 `cli --shiju-model-source`，Chat 兼容场景将禁用 Web 搜索的配置同步到使用持久历史的引擎启动参数。Windows 驱动复用现有私有 DACL 校验创建独立历史根和会话目录。 [Windows 补丁](../../../../patches/acp-model-source/codex/codex-acp-2.5.0-windows-engine.patch) · [Codex 驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codex.rs)

## 前序任务 53 的历史接线与验收缺口（本轮安装接线已接续）

1. **安装、发现和启动。** `managed_runtime/windows.rs::NativeArtifact::validate` 要求 `standalone` 布局、PE 入口并禁止 `engine_version`；`install.py::install_windows_native` 固定按 ZIP 解包；`managed_runtime/codex.rs` 是 Linux 启动、ELF 和权限校验；`acp-client/src/client/process.rs` 的已审 JavaScript 入口先例目前专属 GLM。最小接线是在现有受管入口绑定双架构固定 Node、适配器脚本及整棵引擎文件树，复用私有暂存、原子发布与进程 Job。若用固定 ZIP，将原生 Node 配对一个受审原生启动入口，使网关保留零默认参数；若扩展 GLM 的绝对脚本路径机制，则校验唯一固定参数前缀并更新 Codex 驱动的零参数校验。保持静态发现、启动和模型来源校验使用同一已装身份。验证冷装、取消重试、幂等、篡改拒绝、重启发现、MSI 派生 PATH、错误架构及 PATH 上的 `npx`。验证带空格、中文及可合法出现在路径中的 shell 特殊字符的 argv。
2. **私有历史、模型与登录。** `model_source/profile.rs::new_for_agent` 的 Windows 私有租约只给 GLM；`model_source/mod.rs::verify_session_model_config` 在进入 Codex 驱动前校验注册层来源和命令。最小改动是在已核验的 Codex 身份下复用 Windows DACL 租约，再用本卡的历史根函数。将网关诊断中的平台标签与已验证入口绑定，确保未启用时省略版本归因。以原版和受管版比较授权浏览器登录、登出与失效。分别验证 Responses 直连及 Chat 转换终帧，确认源、模型、回环目的地和每轮模型锁，核对无静默回退、无 relay token 写入 argv、历史或日志。验证负向 DACL、重解析点、跨租户及并发隔离，`load` 和 `resume` 均重用原 ID，网关重启后可恢复。记录取消、超时、崩溃与 Job 中引擎和工具实际退出。
3. **MCP 与技能。** `skill_mounts/mod.rs::validate` 拒绝 Windows 技能选集；共享 `Context.coexistence` 当前提供 SSE，既有 Codex 对照证明的是 stdio 执行与 HTTP 协商。补只读原生 stdio 夹具，沿用网关策略，在已证明的传输上验证无挂载、挂载、撤除、拒绝和取消。核对官方只读资源与 MCP 两个结果按各自调用 ID 进入模型；记录同名原生配置与动态挂载的选择、拒绝零调用及恢复换选集。Windows 核实 `shiju.skillMounts` 能力、视图 DACL、路径边界和项目与全局优先级后，再接入共享技能门禁。历史 Darwin 证据中 SSE 传输未协商支持，Windows 做拒绝对照。

## 待统一执行

可用环境变量 `SHIJU_ACP_WINDOWS_CODEX_ADAPTER_ARCHIVE` 和 `SHIJU_ACP_WINDOWS_CODEX_ENGINE_ARCHIVE` 同时提供原版适配器和本架构引擎归档的绝对路径。探针只读取固定归档，检查安装、缺省命令、发现和两种模型来源的生产门禁，预期以 `codex_windows_managed_bridge_install_unavailable` 报告当前深度验收断点。接通受管制品后补双架构正向探针，并保留上述负向对照。

```powershell
py -3 scripts/verify_acp_windows.py --agent codex --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_codex_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_codex_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test codex_compat windows_codex_
```

本轮完成制品静态核对、补丁与测试编写。Cargo、单元测试、打包、Windows 原版或受管入口和供应商登录均未执行。两架构的回环模型及真实服务用例均为 0 项，模型终态、原会话 ID、退出码和回收观测待取证。

## 2026-12-03 实施接续

本轮已接通正式固定多归档安装、完整引擎身份与 Node/绝对 JS 发现，复用私有暂存和原子发布；Codex 驱动和私有租约已适配该身份及唯一固定受管后缀。双架构静态制备产物、具体摘要、生产安装探针、正向原生 Job 初始化用例和准确回归命令见模型连接记录。上文“安装断点”不再代表当前实现，旧探针断点 `codex_windows_managed_bridge_install_unavailable` 已移为 `codex_windows_model_native_acceptance_pending`。模型来源能力保持关闭，工作台和 ChatGPT 仍需独立原生证据。本轮未运行 Cargo、单元测试或原生验收。
