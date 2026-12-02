# Auggie 0.37.1 Windows 回执

| 原生目标 | 制品静态证据 | 正式受管状态 |
| --- | --- | --- |
| Windows x64 | 原包摘要已核对。可选 `node-pty` 包的 `win32-x64` 下两个 `.node`、`conpty.dll` 和 `OpenConsole.exe` 的 PE machine 均为 `0x8664`。 | 合约 `pending`。安装、发现、两种模型来源与受限技能均待回归。 |
| Windows ARM64 | 原包摘要已核对。相同四类文件在 `win32-arm64` 下的 PE machine 均为 `0xaa64`。 | 合约 `pending`。安装、发现、两种模型来源与受限技能均待回归。 |

供应商 npm 归档在两种架构共用，声明 Node.js `>=20.0.0`，入口为 `augment.mjs`，原始入口 SHA-256 与仓库现有 0.37.1 合约一致。独立 Windows 合约固定两份归档的大小和 SHA-256；`node-pty` 另声明 `node-addon-api@^7.1.0`，安装脚本在没有对应预构建时会调用 `node-gyp`。这些检查仅覆盖已列制品的静态身份。原包含自有许可，要求有效订阅，并限制修改、再分发和商业集成。受管补丁验证与分发须取得适用授权。 [Auggie npm 归档](https://registry.npmjs.org/@augmentcode/auggie/-/auggie-0.37.1.tgz) · [node-pty npm 归档](https://registry.npmjs.org/node-pty/-/node-pty-1.2.0-beta.14.tgz) · [双架构合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/auggie.json)

Auggie 驱动用当前用户专用 DACL 创建或核验持久历史根与每个会话目录，沿用共享实现的重解析点拒绝和私有属性检查。历史会话只接受宿主生成的 64 字符十六进制引用，历史目录与短期模型配置及认证文件分开。已有补丁安装脚本按 UTF-8 字节写入，避免 Windows 文本模式改变摘要。原包和受管版本的同版运行对照待做。现有桥的远程索引拒绝与技能行为证据来自 macOS。 [模型来源合同](../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [补丁](../../../../patches/acp-model-source/auggie/) · [macOS 共存证据](../skill-coexistence/auggie.md)

## 任务 53 共享接线

| 静态断点 | 最小改动与验证 |
| --- | --- |
| `managed_runtime/windows.rs` 的 `NativeArtifact::validate`、`verify_native` 与 `install.py::install_windows_native` 仅接受独立 ZIP 与匹配目标架构的 PE 入口。现有 JavaScript 兼容分支专属 GLM。 | 在有授权后为固定 npm 布局增加受审入口，绑定绝对 Node 路径、PE 架构、入口参数及整个包树摘要。若启用 PTY，同时固定实际依赖并校验其 PE；否则证明无 PTY 合约下的明确拒绝。生产安装和发现应拒绝 PATH 中的浮动 `npx`、错误架构及被替换制品。 |
| `model_source/profile.rs::new_for_agent` 在 Windows 只为 GLM 创建私有启动租约。Auggie 已接到驱动分发，但 `verify_session_model_config` 先检查受审构建及来源，现有合约保持关闭。 | 审过入口后，使此 key 复用现有 Windows 私有租约，仍先验证受审命令及来源，再写短期凭据。实测双架构拒绝不安全 DACL 和 junction，重启复用原会话历史，跨会话隔离，回收短期配置。 |
| `acp-client/src/client/process.rs` 仅为已验证的 GLM JavaScript 入口解析同架构 Node。Auggie 受限分支依赖 `auggie_sandbox.rs` 的 Darwin `sandbox-exec`，`request.rs` 和 `skill_mounts/mod.rs` 未提供 Windows 受限路由。历史 DACL 只保护状态目录。 | 仅为受审入口接入原生 Node 启动，并以宿主原生隔离约束文件、子进程和外部网络。将 MCP 放行绑定到真实工具调用 ID，保持官方只读工具可用及远程索引拒绝。先在网关验证挂载、撤除、拒绝和三轮同 ID 回流，再广告对应能力。 |

## 待回归

对两种原生架构分别运行网关探针。可选的 `SHIJU_ACP_WINDOWS_AUGGIE_ARCHIVE`、`SHIJU_ACP_WINDOWS_AUGGIE_PTY_ARCHIVE` 接受本地绝对归档路径，探针仅核验文件和摘要。当前合约下，探针要求网关拒绝安装与模型来源选择，且默认命令和已装状态不会暴露候选入口。通过这些拒绝断言后，深度验收仍以 `auggie_reviewed_windows_npm_runtime_unavailable` 结束。

```powershell
py -3 scripts/verify_acp_windows.py --agent auggie --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_auggie_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_auggie_
```

本轮只完成静态检查与用例编写。Cargo、单测、打包、Windows 原生运行及供应商登录均未执行，原生有效用例数为 0。安装及篡改、原版和受管登录、模型终态、恢复与取消、官方只读与 MCP/技能共存、进程及状态回收尚无本轮实测证据。
