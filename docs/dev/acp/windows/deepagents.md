# DeepAgents 0.1.42 Windows 受管制品

前序任务 39 已补齐双架构实际文件树与本地审计 ZIP，并接入正式受管安装合同。安装支持与模型支持分开：两架构为 `reviewed`、`standalone` 安装，`cli_local=false`、`session_model=false`；没有原生会话成功回执。本轮未运行 Cargo、单测、Windows 安装、ACP 会话或真实账户验收。

## 固定输入与实际产物

Node 22.22.3 使用官方 win-x64/win-arm64 ZIP；适配器固定 `deepagents-acp@0.1.42`，引擎固定 `deepagents@1.16.5`。完整依赖由 `deepagents-lock.json` 的 56 个 npm 归档提供，已逐一下载并核对锁定来源、SHA-512 SRI、归档 SHA-256 和大小。没有 npm 生命周期脚本执行，没有安装 PATH shim。全部实际 JS/CJS/MJS、运行期 JSON 与许可文件逐成员固定；不安装类型声明、源码映射或 Python 传输。两个架构仅 Node PE 和对应许可路径不同，没有额外原生辅助件。

| 原生目标 | 文件数 | 审计 ZIP SHA-256 |
| --- | --- | --- |
| x86_64-pc-windows-msvc | 4856 | `c8f4532abe3cdba14eb7293e415a9d1c732436fd05a8912e4dd95ac1f66a7362` |
| aarch64-pc-windows-msvc | 4856 | `7059710aca98869916889cb8dde93c1762f9d8ef857b11fee1b759e95cb7c1dc` |

制品版本为 `0.1.42-win-5f9b601ab785`。输出 ZIP 是本地可复核审计产物，未发布；正式安装从合同中的官方归档组装，不依赖本地 ZIP URL。机器可读记录见 [制品记录](../../../../patches/acp-model-source/deepagents/windows-artifacts.json)。[正式合同](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/deepagents.json) 固定 56 个成员映射和每个安装文件的摘要；[补丁](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/deepagents.patch) 同时固定原版 CLI 输入及 Windows 输出。Node PE 机器类型已按架构读取核对，此结论不证明 Windows 可启动或签名链。

复用 Codex 的 `windows_archive_components.py`、私有暂存和原子发布。LangGraph 包自带 `.pnpm/package@version` 子目录，路径校验只为该层保留字面量 `@`，继续拒绝越界、设备名、替换和非固定成员。所有归档先校验大小/摘要，再提取普通文件，应用精确补丁前后核对文件摘要；网关发现和启动再次核验完整安装树、Node PE 和绝对 JS argv。

```powershell
py -3 scripts/prepare_deepagents_windows.py --download --inputs C:\Private\deepagents-inputs --output C:\Private\deepagents-x64 --arch x86_64
py -3 scripts/prepare_deepagents_windows.py --download --inputs C:\Private\deepagents-inputs --output C:\Private\deepagents-arm64 --arch aarch64
```

准备命令不运行供应商 JS、Windows PE、npm、Cargo 或测试。已在本轮实际组装两架构并写入 `review.json` 与确定性 ZIP；每次输出目录须不存在。正式 Windows 安装入口是 `POST /desktop/acp-install/deepagents?report=true`；探针已编写安装、完整树、冷装后发现和幂等断言，待原生运行。

## 私有模型与权限边界

Windows CLI 把现有 v5 文件回调失败关闭、逐调用工具守卫与 Windows 投影适配折入单一受审入口。[生成器](../../../../patches/acp-model-source/deepagents/bundle-windows.py) 只运行仓库补丁，不执行 npm 包代码。Windows 启动只接受固定 Node/JS 参数；额外 CLI 参数立即拒绝。宿主在私有 DACL 临时目录原子写入 `deepagents.json`，只含已绑定模型、工作区和会话引用；中继凭据仍使用已有会话私有环境。固定 CLI 核对当前引用、工作区、回环端点和令牌形状，再在进程内设置原生参数，并将状态目录指向私有目录。销毁 profile 沿用中继撤权和私有文件清理。该接线不广告生产模型能力，也不允许 CLI-local 或供应商账户回退。

现有 `process_sandbox::windows::spawn_with_scratch` 是无网络、无子进程授权的 LPAC：只接收 EXE/argv，环境由沙箱固定，不接收宿主私有模型配置；宿主 DACL 安装树也不能当作已经授权给 LPAC 的文件树。其 session-pipe 接线当前为 Stakpak 合同，不能把它或普通 Job 直接声称为 DeepAgents 隔离。后续须实现 DeepAgents 的只读运行树/私有状态投影与受控模型通道，并在两架构原生证明零直接工作区访问、无外网、取消及 Job 清空。保持网络、子进程、模型、MCP 与技能门禁，未增加 AppContainer 网络 capability 或回环豁免。

## 统一回归

```powershell
py -3 -m unittest discover -s scripts/tests -p test_deepagents_windows_components.py
py -3 -m unittest discover -s scripts/tests -p test_deepagents_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_deepagents_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_deepagents_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_deepagents
py -3 scripts/verify_acp_windows.py --agent deepagents --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

探针先真实安装两次，核对发现、固定入口、完整摘要与幂等，再验证两个模型来源拒绝，最后保持 `deepagents_windows_model_native_acceptance_pending` 非零终态。原生 Chat 两轮、工具调用 ID/结果回放、取消、撤权、技能视图和宿主 MCP 仍须在隔离接线后验收。ChatGPT 另依赖本机授权，Chat → Responses 仍按协议合同拒绝。本轮仅做制品准备及静态语法/差异检查，实际运行测试数为 0。
