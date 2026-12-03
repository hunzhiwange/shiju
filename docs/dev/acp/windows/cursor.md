# Cursor Windows 回执

固定版 `2026.11.11-b912975`。双架构原版来自 Cursor 下载站。ACP 注册表记录的 Windows 入口是 `dist-package/cursor-agent.cmd acp`，归档内的启动脚本最终执行随包 `node.exe`、同目录 `index.js` 和 `acp` 参数。Cursor 在注册表中标为专有软件，制品由网关直接取供应商来源。 [ACP 注册表](https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json) · [Cursor 安装文档](https://prod.cursor.com/docs/cli/installation) · [Cursor 服务条款](https://cursor.com/terms-of-service)

| 架构 | 官方归档字节数 | 官方归档 SHA-256 | 静态 PE Machine |
| --- | ---: | --- | --- |
| [x64](https://downloads.cursor.com/lab/2026.11.11-b912975/windows/x64/agent-cli-package.zip) | 80000441 | `0ea5e57da6af09f4717397c22d1c31c3bc18e40a1453b89f643069b86d28ba59` | `0x8664` |
| [ARM64](https://downloads.cursor.com/lab/2026.11.11-b912975/windows/arm64/agent-cli-package.zip) | 77236274 | `387d718a3a732a89251b2b1e07443e06834499620dd95c7ad0901be74fb8c147` | `0xaa64` |

[独占合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/cursor.json) 记录完整归档和全部文件摘要，x64 共 352 项，ARM64 共 380 项。合约单列预期与目标同架构的 Node、原生扩展及辅助程序。两个引擎的 PE 均含证书表，Authenticode 签名链、签名时间和 Windows 信任结果待验证。辅助程序 `crepectl.exe`、`cursorsandbox.exe` 和 `rg.exe` 的 PE 证书表为空。两包内另有非当前架构的 tree-sitter 预构建扩展，实际选中的扩展须在两个原生进程中观察。

## 当前生产接线

已消费任务 53 的 `16d86e170`：双架构合约使用 `reviewed` 的独立 ZIP 安装入口，固定 `dist-package/node.exe` 和 `script: dist-package/index.js`，发现与启动身份均绑定 `[绝对脚本路径, acp]`。完整原版文件树和所有摘要不变，不调用供应商 `.cmd`/PowerShell 包装器。共享安装器负责固定 HTTPS 下载、摘要核对、私有暂存、原子发布及完整树复核；带 scope 的 npm 依赖使用共享受限路径规则。旧断点 `cursor_windows_script_entry_not_bound` 已由代码接线解除，尚无原生运行通过结论。

两种模型来源保持 `cli_local: false`、`session_model: false`。安装与发现成功不能代表供应商登录、私有历史、模型请求、技能或工具审批已经验证。新首个能力断点为 `cursor_windows_vendor_login_and_managed_model_unverified`：供应商登录与原生会话缺原生证据，受管入口还存在下述实际实现缺口。

**受管会话仍需单独审计。** Windows 两个 `index.js` 的 SHA-256 各异，现行 `apply.py` 的首个 `AgentClient.run` 替换锚点在两包中均无匹配。需重新定位对应入口与构建产物，固定每个 Windows 目标的原始与产出摘要。Rust Cursor 驱动在非 Unix 拒绝私有历史，现行模型桥使用 Unix mode、UID 和 `process.getuid()` 校验绑定文件。复用受管会话 DACL、所有者及重解析点校验，为配置和持久历史实现 Windows 同等约束。待原生工具审批、取消和历史复验后，再按实测能力调整共享技能门控。 [模型驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/cursor.rs) · [模型桥与补丁](../../../../patches/acp-model-source/cursor/) · [共享技能门控](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs)

## 原生扩展与辅助件

本轮静态读取已下载的官方双架构 ZIP，归档摘要及全体 352/380 个成员摘要均与独占合约一致，没有执行供应商程序。两包的 `node.exe`、`crepectl.exe`、`cursorsandbox.exe`、`rg.exe`、`file_service`、`merkle-tree-napi`、`node_sqlite3` 和 tree-sitter runtime 均为目标架构 PE。

Bash 加载器调用随包 `node-gyp-build`。x64 使用 `tree-sitter-bash/prebuilds/win32-x64/tree-sitter-bash.node`，本轮将它补入架构探针清单。ARM64 使用 `tree-sitter-bash/build/Release/tree_sitter_bash_binding.node`，加载器优先选择 `build/Release`，不需要借用包内 x64 预构建扩展。两个目标的 `native_pe` 各为 9 项。其他 Darwin、Linux 和 x64 预构建文件保留原摘要，不宣称它们与 ARM64 同架构。生产 Rust 入口校验 Node 的 Machine，其余文件由完整摘要固定；探针另核对九个运行所需 PE 的 Machine 和 EXE/DLL 类型，实际加载仍需原生观测。

开启供应商模型来源前，还须核查 `TREE_SITTER_PREBUILD`、`TREE_SITTER_BASH_PREBUILD`、`PREBUILDS_ONLY`、`npm_config_arch/platform` 等加载器覆盖变量。当前共享过滤只覆盖 `NODE_*` 和 `OPENSSL_*`；私有探针环境不传入这些变量，不能据此证明生产继承环境安全。没有放宽现行能力与审批门槛。

## 统一回归

在原生 Windows 11 x64、ARM64 标准用户的私有工作区各跑一次。将 `SHIJU_ACP_WINDOWS_CURSOR_ARCHIVE` 指向对应架构原版 ZIP 的绝对路径可核对完整文件集。再设置 `SHIJU_ACP_WINDOWS_CURSOR_STOCK=1`，探针会在私有目录解包，从独立工作区启动固定 Node 和绝对脚本路径，记录版本进程架构、退出码与回收，再经桌面诊断验证 ACP 握手。探针先走真实网关冷装、完整树/架构校验、默认绝对脚本身份、重复安装以及 Node/脚本/扩展三类篡改拒绝与恢复，再从独立项目工作目录执行生产入口的版本和诊断握手，私有状态写在安装树之外。两种模型来源须准确拒绝，预期最后以 `cursor_windows_vendor_login_and_managed_model_unverified` 停止。`cursor_native` 与可选原版对照 `cursor_stock` 分别保存进程及回收记录。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_cursor_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent cursor --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

原版握手后仍需按协商结果测试供应商登录、会话创建、取消后续轮、恢复及同会话 ID。安装探针通过后仍需验证安装取消和 MSI 启动时的真实路径。受管模式另测项目与全局技能优先级、同名冲突、stdio/HTTP/SSE MCP 与原生工具共存、调用 ID 和结果续传、许可拒绝、撤权、有界续轮以及无管理员权限运行。回环与真实模型各自记录有效用例、终态和子进程回收。

本轮复用原版 ZIP 生成完整摘要，核对了最新共享实现并编写原版对照及单元测试。原生用例执行数为 0，Cargo、单元测试、打包及 Windows 实机验收均未运行。

## 本轮交接

新增生产 ZIP 安装器边界测试、双架构网关安装探针测试、篡改失败时恢复与已装扩展架构/额外文件拒绝测试；更新原有门禁测试。此前的先全量核验再解包和空目标/重解析点拒绝仍保留。

只做静态归档/源码读取、Python AST 语法读取和差异检查。Cargo、单元测试、打包、发布和 Windows 实机验收均未运行，有效原生/单元测试执行数均为 0。原版安装发现已接线，受管模型及私有状态尚未实施齐备，任务卡保留 `已阻塞`。
