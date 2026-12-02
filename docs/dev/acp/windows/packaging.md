# Windows ACP 安装包回归

第 53 卡已接入共享修复和验收准备。x64、ARM64 的 ZIP 与 MSI 均待原生回归。本轮未运行 Cargo、单元测试、打包、安装、实机探针或发布。

## 制品与回归步骤

CI 从同一份 cargo-dist 预构建目录生成每个目标的 `ShiJu-<target>-dist.zip` 和 `ShiJu-<target>-dist.msi`。脚本在写入制品前检查桌面、WebView、网关和 ACP 的 PE 架构。MSI 保留现有安装位置、快捷方式和系统 PATH 约定。两种格式都提供 `Start ShiJu Service.cmd`。

在有 WiX 5.0.2 及对应 UI 扩展的 Git Bash 中，从仓库根执行。令 `CARGO_TARGET_DIR` 指向解包后的预构建产物根目录，其中包含目标的 `dist` 子目录。

```bash
for target in x86_64-pc-windows-msvc aarch64-pc-windows-msvc; do
  TARGET="$target" PROFILE=dist SKIP_BUILD=1 CREATE_MSI=1 CREATE_ZIP=1 \
    OUT_DIR="dist/windows/$target" bash scripts/bundle_windows.sh || exit $?
done
```

每种格式和架构使用独立的 Windows 11 原生快照。ZIP 用 `Expand-Archive` 解包，MSI 用既有权限安装。把实际文件绝对路径赋给 `$AcpMsi`，再执行以下命令并保存退出码及重启需求。

```powershell
$Install = Start-Process msiexec.exe -ArgumentList @('/i', ('"' + $AcpMsi + '"'), '/qb', '/norestart') -Wait -PassThru
$Install.ExitCode
Get-FileHash -Algorithm SHA256 $AcpMsi
```

- 在含空格与中文的目录验证冷装、新终端 PATH、快捷方式与独立服务入口。以标准用户验证运行期，记录真正启动的网关、ACP 与供应商进程路径、架构及 SHA-256。
- 用旧版本升级对照安装位置、产品预设、受管状态与服务账户。在 MSI 修复、取消、卸载后检查安装器管理项，以及外部用户文件的保留。ZIP 使用该轮实际解包目录中的服务启动器，核对旧安装服务引用和新网关进程路径。
- 对实际安装目录中的 `shiju.exe` 运行[逐 key 探针](README.md)。覆盖本机桌面和远端网关，核对 UI 选模及读回、重启会话、取消、终端和文件回调、挂载与撤除。按架构和格式保存提交、制品摘要、安装退出码和脱敏回执。回环、真实服务、仿真和交叉构建分别记录。

## 共享接线与证据缺口

| 范围 | 静态接线与待回归证据 |
| --- | --- |
| 模型来源 | Windows 暂省略验证版本与平台字段，发布这两个字段需要按架构的真实模型请求证据。双架构用 VT Code 拒绝对照、GLM 与可用的 `cli_local` 制品核对网关读回。 |
| 传输 | 公共四轮验收可使用 SSE、原生 Python stdio 或 Streamable HTTP 下游夹具。逐 key 探针仍须走实际挂载或宿主审批桥，证明原调用 ID、单次审批、实际下游读取及撤除和拒绝零调用。HTTP 夹具只记录抵达下游的证据。Codex、Dirac、Kilo Code、DeepAgents 等的受管入口和桥接按各自回执补齐。 |
| 数字员工 | 专用回执已接入打包子命令、认证拒绝及通用模型来源拒绝的诊断。深度完成需观测认证聊天、原网关及 ACP 会话 ID、重连、停止、原生子进程身份和 Job 清空。当前 Windows 探针仍缺认证会话观测，诊断完成后保持非零。 |
| 技能 | 网关私有视图能创建 Windows 选集，供应商挂载需另有逐 key 的受审入口、视图身份和撤除证据。GLM 当前发布代码读取 symlink 目标，Windows 视图复制内容，仍需验证扫描器契约及路径身份。请求、供应商准备和原生扫描器分派继续拒绝未受审选集。 |
| 运行时 | 当前 Windows 安装路径支持固定 ZIP 及 GLM 兼容入口。需要单文件 PE、npm/Node 固定依赖树、私有历史、补丁或跨架构搜索依赖的候选仍按逐 key 回执的合约门禁处理。MiMo Windows 桌面原生工具增加当前完全访问授权检查，其模型来源仍由合约决定。 |
| 生命周期 | 普通 ACP/终端沿用先挂起、再分配 Job 的入口。异常退出正好落在创建与分配之间仍可能留下挂起进程。现有 AppContainer 路径提供创建时入 Job，其受限标准流形状不能直接替换稳定 Rust/Tokio 的普通子进程。分离的队列 owner 另有启动窗口。详见[生命周期回执](process-lifecycle.md)。 |
| 原生隔离 | 低权限 AppContainer 需在两种架构实证零网络能力、工作区拒绝、授权回调、取消与回收。离线标准流入口只适用于满足其文件和子进程约束的进程，涉及直接工作区、原生子进程、网络或代理投影的 key 继续依赖各自授权与隔离证据。详见[原生隔离回执](../mcp-acceptance/windows/native-isolation.md)。 |

```powershell
py -3 -m unittest discover -s scripts/tests -p test_verify_acp_windows.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_acp_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-client --lib windows_acp_process_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-host-io --lib windows_acp_isolated_
```

打包夹具回归使用 `python3 -m unittest discover -s scripts/tests -p test_windows_bundle.py`。原生回归记录实际有效用例数。macOS 运行本卡指定的 `vw-acp` 别名用例及已授权的 GLM 挂载烟测。
