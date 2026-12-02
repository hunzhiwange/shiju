# Qoder CLI 1.1.88 Windows 回执

任务 49 已接入双架构官方 ZIP 的受管安装和发现。合约只广告安装能力，`cli_local` 与 `session_model` 均关闭。探针通过生产网关检查冷装、安装幂等、绝对命令加 `--acp`、文件篡改、恢复后发现以及两种选模的精确拒绝。上述网关检查待统一运行。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/qoder.json) · [验收探针](../../../../scripts/acp_windows/qoder.py)

## 固定制品

| Windows 11 原生架构 | 官方标准 ZIP 字节数 | 唯一文件 `qodercli.exe` 字节数 | PE Machine |
| --- | ---: | ---: | --- |
| x64 | 98813185 | 219873776 | `0x8664` |
| ARM64 | 79320111 | 185977328 | `0xaa64` |

- 静态下载两个标准 ZIP 并复算 SHA-256，结果均与供应商固定清单匹配。归档的唯一文件是内嵌 Bun 的 `qodercli.exe`，成员摘要已写入合约，两种 PE 都含证书表。签署人、时间戳及 Authenticode 信任结果留待 Windows 检查。选择标准变体与 Windows 11 目标一致。安装文档目前仍称 Windows ARM64 不受支持，因此 ARM64 归档按固定版本记录，启动及功能仍待原生核验。网关向官方源下载，二进制再分发许可未确认。 [固定版发行清单](https://qoder-ide.oss-accelerate.aliyuncs.com/qodercli/channels/1.1.88/manifest.json) · [官方安装说明](https://docs.qoder.com/cli/installation)
- 独立的 npm 兼容路径使用 Node.js 20 或以上。固定 `@qoder-ai/qodercli@1.1.88` 的 tgz SHA-256 为 `b7c042bdc5d0655048012c835462323810b2378182502a4ba6b1c54d49bb9a27`，`bundle/qodercli.js` 为 `1858e47ccf930ea91f30cfb9d2889e3cfb55c34beb1cf7b66a9a5e1a18efacb3`，与 Darwin 补丁的原始输入一致。npm 归档含 Apache-2.0 文本。固定版本元数据的 `qodercli-win32-x64` 和 `qodercli-win32-arm64` 均返回 404。架构专用的 npm 包是 ripgrep helper。两个 helper 和主 npm 归档的下载内容均与 npm 发布元数据的 SHA-512 完整性值一致。npm 的 Windows postinstall 尝试更改用户 PATH 并执行 `configure-path`，受管 Node 候选应采用静态提取且跳过安装脚本。主包还声明 `sharp`、`@crosscopy/clipboard` 与 `@silvia-odwyer/photon-node`，运行所需闭包须按架构核对。 [主包元数据](https://registry.npmjs.org/@qoder-ai%2fqodercli/1.1.88) · [x64 helper 元数据](https://registry.npmjs.org/@qoder-ai%2fqodercli-ripgrep-win32-x64/1.1.88) · [ARM64 helper 元数据](https://registry.npmjs.org/@qoder-ai%2fqodercli-ripgrep-win32-arm64/1.1.88) · [Darwin 基线](../skill-coexistence/qoder.md)

| npm helper | tgz SHA-256 | `package/bin/rg.exe` SHA-256 | PE Machine |
| --- | --- | --- | --- |
| x64 | `7bbef64b94e7114f276242e7d2f393e0679c7854e646e7264a95d9f27076fc00` | `c80fd5351953a2c9ce96baf599b23dd03aab03e71c4c642525472c27366cd05e` | `0x8664` |
| ARM64 | `766acefa919a015b64df614707872ec47e52e20d383444c33b4d3e90a29d7b70` | `6b458e58177917a2c0d962c408c6a89af0954f000016d9a3898d78441f63b3dd` | `0xaa64` |

## 任务 53 共享接线与复验

1. **原版 `cli_local`。** 安装后的第一个产品断点是 Windows 合约的模型来源门禁。用固定 EXE 在两种原生标准用户私有环境直接发 ACP v1 `initialize`，记录版本、运行进程架构、实际引擎、鉴权及 MCP 协商。核对上游账号登录、未登录和失效、退出重登，以及无绑定时继续使用供应商选择的账号。用独立私有配置关闭自动更新，复验网关重启后发现、取消与重试，并防止 PATH 里的 `npx` 或同名 EXE 替代已核对入口。供应商账号用例需要授权。待核对会话与权限边界后，再启用固定 EXE 的 `cli_local`。 [Windows 发现与选模合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [Qoder ACP 文档](https://docs.qoder.com/cli/acp)
2. **私有 `session_model`。** 原版 Bun EXE 和 Node bundle 各有执行入口。当前 `NativeArtifact` 只接受单个固定 ZIP 及一组 EXE 参数，`AcpLaunchProfile::new_for_agent` 的 Windows DACL 分支只接入 GLM。Qoder 驱动在注入模型配置前验证受管命令，现有 JS 绑定模块再校验 Darwin/Unix 私有状态，Linux overlay 也只审查 GNU 目标。共享接线需单独校验原版和受管命令，固定 Windows 原生 Node、bundle、`rg.exe` 及所需依赖的完整身份与参数。复用 Windows 私有目录、所有者、DACL、重解析点及凭据文件校验，再适配绑定模块。绑定存在时保留受管的严格回环、模型一致、配置撤销、目录隔离与禁用自动更新，清理子进程继承的绑定引用和令牌，核验 Windows 环境键大小写及终端、MCP 进程边界。绑定缺失时延续上游分支。 [Windows 合约分发](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [Qoder 驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qoder.rs) · [绑定模块](../../../../patches/acp-model-source/qoder/session-model.mjs)
3. **工具、技能和恢复。** 共享技能门禁及 Qoder 的 `publish` 只接受 Darwin arm64，后者依赖 Unix symlink。Windows 接线应基于已经验证的请求私有技能视图，保留原生技能的优先级并限制挂载技能的执行声明。共享 Windows MCP 夹具当前固定 SSE，Qoder 历史审计有 stdio 真实证据，应加入基于当前握手的 stdio 对照。分别验证原版默认延迟目录下的 `mcp_list`、`mcp_get`、`mcp_call`，以及私有模型的 `mcp.lazyLoad=false` 直接声明。复用现有 `mode` 同步，检查拒绝和撤权后零下游执行，逐次批准只适用当前调用。批准轮要求官方 `Read` 和 MCP 各自的返回值与调用 ID 一并进入模型续轮，并核对调用来源。无挂载、撤除、同名选择与更新选集分别验证。按握手验证 load/resume、同会话 ID、网关重启与 SSE 重连，覆盖超时、崩溃、取消及 Job 回收。 [技能门禁](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [Qoder 技能发布](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/qoder.rs) · [权限同步](../../../../crates/libs/acp-client/src/client/qoder_access.rs) · [Windows 共享探针](../../../../scripts/verify_acp_windows.py) · [Darwin MCP 对照](../mcp-acceptance/qoder.md)

## 统一回归

两种架构各从当前提交的网关制品运行下列命令。当前深度探针在检查安装和模型来源后应以 `qoder_windows_reviewed_acp_launch_unavailable` 结束。缺安装接线的旧网关应在 `qoder_managed_install_not_advertised` 提前失败。状态 `reviewed` 表示安装器接受已固定的归档和 PE。Qoder Windows 支持矩阵升档须等待原生结论。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_qoder_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_qoder windows_qoder_
py -3 scripts/verify_acp_windows.py --agent qoder --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

本轮完成静态制品核对、合约、探针和测试编写。Cargo、单元测试、打包和 Windows 实机均未运行。x64 与 ARM64 的原生回环和真实服务用例各为 0，网关终态、退出码、实际 ACP 引擎身份和进程回收均待取证。回归时分别记录两架构的 Windows 构建号、ShiJu 提交与哈希、ACP 及引擎身份、脱敏调用 ID、有效用例数、流终态、退出码和剩余进程数。
