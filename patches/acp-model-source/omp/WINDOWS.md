# OMP Windows 私有模型管道

`windows-source.json` 固定 MIT 18.22.0 源码提交、完整源码归档、锁文件、Bun 1.4.4、同架构原生插件和新增入口摘要。原版源码不改写；受管编译入口先安装私有状态和 `fetch`，再动态加载原版 CLI。原版 CLI 的名称、版本和注册 key 保持不变。

`prepare_windows.py` 在 Windows 11 标准用户环境创建私有目录，只下载和校验来源、应用新增文件并输出来源回执，不执行依赖脚本、不构建、不安装、不修改内置合约。x64 原生插件只有官方 baseline 变体；ARM64 使用官方 ARM64 插件。原生插件另按 PE32+ DLL 核对机器类型，不能用 EXE 校验器代替。

入口只接受 `acp` 和宿主继承的 `SHIJU_ACP_SESSION_PIPE` 句柄，启动时用 `_shiju/omp/model` 的一次 `configure` 获取模型别名及限额。模型 URL 是代码内固定的虚拟域名，不进行 DNS 或网络连接；仅 Chat POST 被转成独立管道上的 open/read/close。供应商令牌、真实 URL、宿主工作区路径不会进入子进程。模型流逐块回读；宿主撤权、ACP 取消或提示终态关闭管道、上游流与 Job。

所有状态位于 LPAC 的本次空白工作目录内。入口强制禁用工具、扩展、LSP、技能、规则、上下文文件和会话持久化。宿主清空 ACP 客户端能力、拒绝子进程回调及非空 MCP，并移除恢复和 MCP 能力广告。这里只交付模型消费者；真实项目文件、MCP、技能与历史恢复没有伪支持。

在获得原生构建与回归授权后，可在私有环境运行 `py -3 patches/acp-model-source/omp/prepare_windows.py <私有父目录>`。制备目录内的固定 `bun.exe` 用于 `bun install --frozen-lockfile --ignore-scripts`，随后按固定上游流程生成 stats 与 export-viewer 资源，再执行 `bun.exe run build-shiju-windows.ts <私有输出EXE>`。构建期间使用私有 HOME、TEMP 和 Bun 缓存，清除继承的加载器与代理配置；不要在用户的常用源码目录制备。

这些命令本轮没有运行。制备回执的 `built: false` 不代表已经获得候选 EXE；未来构建应另保存 EXE 摘要、字节数、原生架构、签名状态和构建命令。当前内置合约仍只信任官方原版 EXE，`session_model` 与 `cli_local` 保持关闭。必须独立审核并固定补丁 EXE 后才能进入生产 LPAC，不可把来源回执当作可执行制品身份，也不可只改能力布尔值启用。
