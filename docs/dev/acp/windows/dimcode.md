# DimCode 0.5.28 Windows 回执

| 架构 | 固定发行 | 网关安装及模型来源 | 原生执行 |
| --- | --- | --- | --- |
| x64 | 官方 npm 包，入口 `package/bin/dimcode.exe`，参数 `acp` | `pending`，等待受管安装接线 | 0 项 |
| ARM64 | 同版本 npm 元数据返回 HTTP 404，固定包装器也未声明该平台包 | `pending`，等待同版本原生制品或获授权的固定源码构建 | 0 项 |

## 制品依据

- `dimcode@0.5.28` 包装器是 `bin/dim.mjs`，归档 SHA-256 为 `7e55c4a3c040f3014dae206ae21171cfc895fc8c5fb0657653d844213bedceaf`。包装器按 Node 架构选择平台包，并支持本地二进制覆写。受管候选固定直接执行 `dimcode.exe acp`，避免包装器和 Node 架构参与受管入口解析。 [固定包装器](https://registry.npmjs.org/dimcode/-/dimcode-0.5.28.tgz) · [ARM64 固定版本查询](https://registry.npmjs.org/dimcode-windows-arm64/0.5.28)
- x64 归档为 81,795,660 字节，下载后的 SHA-512 与 npm `dist.integrity` 一致。包内只有元数据与 PE32+ 单入口，机器类型为 `0x8664`，证书目录为空，导入表有 `ntdll.dll`、`KERNEL32.dll`、`api-ms-win-core-synch-l1-2-0.dll` 和 `bcryptprimitives.dll`。固定 npm 元数据未声明许可证或源码仓库，发布者签名、重分发依据及 Windows 执行策略待确认。 [固定 x64 元数据](https://registry.npmjs.org/dimcode-windows-x64/0.5.28) · [内置候选合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/dimcode.json)
- 下载固定 Darwin arm64 归档核对，归档及原版入口 SHA-256 均与仓库历史证据一致。x64 原版静态检查确认现有补丁的 Bun bundle 锚点。按字节推导的补丁后入口 SHA-256 为 `c14ab283db5758b4bf83404b02f98e2e9038be8a2b69fe4611e53154105d3622`，PE 头和映像字节数保持一致。补丁要求两个入口摘要，独占输出文件。原版和受管 Windows 入口均未执行。 [Darwin 回执](../skill-coexistence/dimcode.md) · [补丁](../../../../patches/acp-model-source/dimcode/apply.py)

## 任务 53 接线

1. x64 首个生产断点仍是 `managed_runtime/windows.rs::select` 与 `install.py::install_windows_native` 的制品格式。共享提交 `cdbd137ec0` 在独立 ZIP 基础上增加单文件 PE 下载，要求下载摘要与入口摘要相同，并明确禁用该格式的补丁。DimCode 的固定 HTTPS 下载为 TAR.GZ，且共存入口依赖 Bun 二进制补丁。最小接线是在现有下载、私有暂存和原子发布入口支持固定 TAR.GZ 成员及受审二进制补丁。只读取唯一普通成员，验证归档、原版、脚本及输出的 SHA-256 和 PE 架构。将本 key 的 `apply.py` 和合约一并暂存，以 `--windows-contract` 使用固定输入及输出摘要，避免任意脚本或 npm 回退。保留安装取消、失败清理与已装校验。ARM64 尚缺可固定的入口，继续拒绝安装和启动，x64 仿真不得计入 ARM64。
2. 受管源在 `model_source/mod.rs::verify_session_model_config` 经过注册层能力和已装身份核验，随后 `model_source/profile.rs::new_for_agent` 的 Windows 私有目录仍限 GLM。对已核验 DimCode 接入相同 DACL 临时根后，本卡驱动会要求固定 `acp` 入口，在子目录 `v2` 校验 DACL 并原子创建私有 Provider 配置，拒绝项目 Provider 与原生 MCP 覆盖。原版私有回环须核对 Bun/SQLite 实际读写位置、用户配置前后摘要、选定模型及回环路由，同时检查并发、清理、恢复及换端口。同一 provider 文件的重写应失败。进程 Job 负责回收，工作区权限与远程 MCP 审批仍需独立证明。
3. `skill_mounts/mod.rs::validate` 的 DimCode 分支目前限 Darwin arm64。待确认 Windows 视图和附件路径后，以已装身份与补丁为门槛接入原有 `shiju.dimcode` prompt 元数据。逐传输执行 HTTP、SSE 的无挂载、挂载、撤除、拒绝和取消，要求实际原生只读和获准 MCP 工具各有独立结果、原调用 ID 回到模型。另查同名冲突、恢复换选集、项目与全局技能优先级、外部附件路径拒绝、工具级名单准确报错和 stdio 明确拒绝。保留现有只读、完整访问显式批准和禁用工具边界。
4. 共享提交 `f1695da496` 已让 `controls.rs::annotate_model_source` 在 Windows 省略历史身份。探针覆盖两个字段的读回。发布 Windows 验证身份还需实际核验入口和原生模型请求。两架构复查冷装、取消重试、已装幂等、篡改拒绝、重启发现、MSI 网关 PATH 和终端 PATH，记录网关及供应商进程的原生架构、退出码和回收结果。

## 待统一回归

### 离线 x64 ZIP 候选制备

新增 `patches/acp-model-source/dimcode/prepare_windows.py`，作为不修改共享安装器的替代路径。它在新建的 owner-only DACL 目录内读取本地固定 TGZ，复用探针核验归档摘要、布局、包身份及原版入口摘要，验证补丁 LF 摘要、原版和输出 PE x64 架构，并调用现有 `apply.py --windows-contract` 对应函数核验补丁输出。输出为固定时间戳、单入口 `dimcode.exe` 的 ZIP 和包含输入、补丁、输出及 ZIP 摘要的脱敏回执。入口不会执行供应商程序、下载、安装、修改合约或提升能力；已有候选不覆盖，暂存目录在失败和成功后均清理。

```powershell
py -3 patches/acp-model-source/dimcode/prepare_windows.py "$env:SHIJU_ACP_WINDOWS_DIMCODE_ARCHIVE" "$AcpPrivate"
py -3 -m unittest discover -s scripts/tests -p test_dimcode_windows_candidate.py
```

候选制备及新增 5 个单元用例均未运行。用例覆盖可重复 ZIP、来源摘要和关闭能力、归档与补丁篡改、输出架构和摘要、失败清理及已有候选保护。该路径可将二进制补丁提前到离线制备阶段，供任务 53 使用现有 ZIP 安装边界审查；尚无实际 ZIP 摘要、获授权的不可变 HTTPS 托管地址及重分发依据，不能把合约改为 `reviewed`。若不能提供托管/许可输入，仍需任务 53 增加固定 TGZ 与受审二进制补丁路径。ARM64 不使用此入口，也不接受 x64 仿真替代。

已编写私有配置无覆盖及回收测试、固定归档篡改测试、Windows 注册表与网关拒绝探针。探针完成所有拒绝断言后，预期以 `dimcode_reviewed_tgz_install_unavailable` 或 `dimcode_arm64_native_artifact_missing` 结束。x64 可选用绝对路径变量 `SHIJU_ACP_WINDOWS_DIMCODE_ARCHIVE` 检查已下载原包，探针只读取归档。当前未运行 Cargo、单元测试、打包及 Windows 原生验收。回环模型、真实模型、ACP 终态、恢复和回收观测均待验证。

x64 设置 `SHIJU_ACP_WINDOWS_DIMCODE_STOCK=1` 后，探针将摘要匹配的原版入口写入私有目录。它核对 PE、版本进程实际架构、版本输出与 Job 回收，再用私有 HOME、`DIMCODE_HOME` 和原版 `acp` 参数调用网关诊断。记录的 `initialize` 状态仅用于原版握手对照。探针仍检查生产入口拒绝安装和两种来源，最后报告生产断点。目录内现有 Darwin 缓存包不能用于这项对照，x64 Windows 固定归档需由原生回归方提供。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_dimcode_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_dimcode_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_dimcode acp_onboarding_dimcode_
py -3 scripts/verify_acp_windows.py --agent dimcode --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```
