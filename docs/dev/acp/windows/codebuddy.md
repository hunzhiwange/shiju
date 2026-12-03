# CodeBuddy 2.179.3 Windows 固定组件安装

| Windows 原生架构 | 生产安装配方 | 保留门禁 |
| --- | --- | --- |
| x64 | 官方 Node 22.22.3 ZIP、23 个固定 npm 包，9,366 个最终文件、25 个 PE | `cli_local` / `session_model`、技能与工具投射、受限执行均未获原生端到端证据 |
| ARM64 | 同版官方 Node ARM64 ZIP、23 个固定 npm 包，9,351 个最终文件、9 个 ARM64 PE；原生 Microsoft ripgrep 替换搜索 | 同上，且供应商未提供 ARM64 沙箱与 trash 辅助程序；不使用 x64 仿真 |

本轮解除 **生产安装入口缺失**：直接使用当前共享安装器的固定 Node ZIP + `archive_components` 合约，网关正常安装、发现与整树重验消费此配方。不需要预先上传受管 ZIP，不运行 npm、生命周期脚本或供应商代码，也不修改任务 45 正在维护的共享格式。Node 与 Gemini `9010064a0` 使用相同官方 22.22.3 可执行字节；许可证保留官方 ZIP 的 CRLF，换行归一后与 Gemini 的官方原文一致；选择共享 ZIP/成员映射分支，是因为 CodeBuddy 包含其它平台二进制及 870 个带 `%` 的 Web UI 文档路径，不能将完整上游 npm 包直接交给 Gemini 的严格整包组件分支。

## 固定来源与完整依赖

[生产合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/codebuddy.json) 固定每个官方 HTTPS URL、归档长度、SHA-256、成员映射及完整最终文件树。[源配方](../../../../patches/acp-model-source/codebuddy/windows-sources.json) 另外保存 npm SHA-512、版本、许可字段、依赖与 peer 边。声明的 `@agentclientprotocol/sdk@1.9.0`、`@openai/agents-core@0.20.0`、必要 peer `zod`、所有运行传递依赖和选定原生 PTY 均已固定；无 npm 动态解析或运行时安装。来源是 npm 官方注册表、Node 官方发行与相应许可证；运行时从官方源下载到用户私有 stage，不在仓库重分发供应商二进制。供应商许可保留 `SEE LICENSE IN README.md` 与沙箱包的 `UNLICENSED` 原始字段，不更改授权声明。

入口是固定 Node 加绝对 `node_modules/@tencent-ai/codebuddy-code/bin/codebuddy.cjs --acp`。`.cjs` 来自原版 `bin/codebuddy` 的精确成员映射，内容摘要仍为 `c8f736a33584a55d9d4c4cf5ac9785f582c5025e384034c73fb4a840901f2907`。同目录保留 bootstrap helpers，原版 Windows Job join、bundle 路由和相对加载路径完整保留，没有直接跳过 launcher 去运行 headless bundle。

按目标架构保留包内重新构建的 ConPTY、Job Object 和 `@lydell/node-pty-win32-*`。排除的 Web UI 文档与其它平台成员在 `recipe.excluded` 逐项列明，ACP 运行文件及许可证全部固定。x64 沙箱包原样保留，其中两枚 x86 DLL 是供应商用于 x86 子进程的配套成员，分别记录 `0x14c`，不冒充 x64 原生进程证据。ARM64 不带 x64 沙箱、trash 或 ripgrep.node。

## ARM64 搜索替换

消费 Qwen `6c1abf325` 已审的 `@vscode/ripgrep-win32-arm64@1.18.0`：归档 SHA-256 `d234572a1a7f2e76ab9ee4ad0dc707ed0506d5673e9cefc084bbcff3485295ea`，`rg.exe` SHA-256 `0015ba7dfb2d8b62c39332d64e50c6e85f75230125e10c50a950ed14995c79bf`，PE Machine `0xaa64`，保留 MIT 许可证。

固定 CodeBuddy headless 源码 `RipGrepUtils.getDefaultBuiltinRipgrepConfig()` 对所有 Windows 返回 `vendor/ripgrep/x64-win32/rg.exe`。因此将 Microsoft 原生 ARM64 的 `package/bin/rg.exe` 映射到这个既有路径，不改 bundle、不改变工具协议、不搜索 PATH。该路径的目录名是供应商兼容约定；真实文件架构和摘要明确为 ARM64。独立测试覆盖该精确映射、摘要、全树架构、无 x64 回退及篡改拒绝。工具输出和实际搜索行为的原生运行证据仍待回归。

## 实施与验证边界

本轮仅下载并读取固定源归档，以 Node 官方 `SHASUMS256.txt`、既有固定摘要与 npm SHA-512 核对身份；在私有临时目录组装两套源文件树并按生产合约逐项核对。未执行 Node、CodeBuddy、安装器、Cargo、单元测试、打包或实机验收；有效运行用例数为 0。静态组装不替代原生安装或工具回执。

新增 `codebuddy_recipe.py` 可从本地固定归档重建合约并选择性组装源树：

```powershell
py -3 scripts/acp_windows/codebuddy_recipe.py --archives <固定归档目录> --output <合约输出路径> --assembly-directory <私有源树目录>
```

新增独立测试通过下载夹具调用共享生产安装器，覆盖两个 PE 架构、stock launcher 映射、精确文件并集、ARM64 原生搜索、错误归档拒绝及无供应商子进程执行。网关探针已切换到实际安装流程，要求冷装、重装幂等、发现的绝对 Node/JS/argv、完整树摘要、各 PE 架构及 launcher/search 篡改拒绝。保持两种模型来源广告和选择拒绝，终止原因更新为 `codebuddy_windows_model_and_restricted_execution_unverified`。

统一回归命令：

```powershell
py -3 -m unittest discover -s scripts/tests -p test_codebuddy_windows_components.py
py -3 -m unittest discover -s scripts/tests -p test_codebuddy_windows_probe.py
py -3 -m unittest discover -s scripts/tests -p test_codebuddy_patch.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_codebuddy_
py -3 scripts/verify_acp_windows.py --agent codebuddy --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

## 剩余实施与原生证据

模型来源继续关闭，不能以可安装推导为可启动受管模型。本卡保留 `已阻塞`，首个剩余断点是固定 Node/JS 启动与私有模型/状态、审批语义尚无完整 CodeBuddy Windows 合约。旧 macOS/Linux 技能补丁未应用于 Windows：其 Shell 回调固定 `/bin/sh -c`，必须先确认原版 Windows 请求，再接入受审 Git Bash 与宿主审批及 Job Object 清理。ARM64 还缺受限执行、trash 的等效原生能力证据。

后续分别验证登录、同 ID 续轮、load/resume、取消、重启恢复、ToolSearch/DeferExecuteTool 的完整服务名/来源与原调用 ID、选集撤除、显式拒绝零调用、中文目录及进程回收。已有生产安装不再依赖任务 53 新增 Node/npm 格式；剩余共享状态/工具语义按公共归属协调。原版诊断辅助函数仅保留为历史对照，其旧环境变量不再触发当前生产安装探针的旁路。
