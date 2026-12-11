# Windows 网关的原生 CLI 管理

网关以认证后的本机身份解析程序、版本和安装位置。客户端只能指定产品、目标宿主、版本和已有安装 ID。Windows 网关不接受客户端指定的 PATH、注册表、目录或 WSL 发行版。当前宿主策略只有本地与远程绑定，没有可用于此接口的受信 WSL 目标。Linux 上的实例由对应 Linux 网关管理。

## 安装和更新

- 本机默认前缀为配置目录下的 `apps/native-cli`。显式策略使用管理员配置的私有前缀。网关核对本地卷、重解析点、文件所有者和访问控制，拒绝写入外部实例或 ACP 运行时目录。
- [npm 配方](../../../../crates/libs/app-lifecycle/src/native_cli.rs)限定包名、版本和生命周期脚本。网关通过配套的 Node 执行 npm 入口，检查包清单、命令映射和安装后的实际版本。Vibe 使用私有 Python 环境及 [mistral-vibe](https://pypi.org/project/mistral-vibe/) 的固定发行。
- [Windows 发行清单](../../../../crates/libs/app-uninstall/src/native_cli_windows_releases.rs)记录了 15 个产品的 41 条固定发行，包含架构、版本、官方 URL、归档摘要、可执行成员和 PE 摘要。38 条来自本次读取的上游制品，Kiro 与 TRAE 的 3 条沿用仓库已有的发行信息。Kiro 只提取已核对签名和身份的 MSI 成员。网关仅向当前架构提供清单内的发行，只有存在更高受审版本时才开放固定发行升级。
- 确认时和排队后重新检查授权。网关在私有暂存目录安装并探测版本，发布前再次核对宿主、前缀及原安装身份。版本变化不改变同一受管目录的安装 ID。进程由 Windows Job 管理。发布后探测失败或收到取消请求时尝试恢复原版，遗留备份会阻止下一次写入。

## 需用户操作的产品

- [ShiJu](https://github.com/hunzhiwange/shiju/releases/latest) 的 Windows 更新器禁止覆盖运行中的程序。确认目标版本后退出应用，按原渠道安装并重新启动。
- [Poolside](https://github.com/poolsideai/pool#install) 要求用户明确接受当前制品的 [许可条款](https://poolside.ai/eula)。普通操作确认不具备该含义，也不能复用 [ACP 安装授权](../../../dev/acp/windows/poolside.md)。
- [Hermes](https://hermes-agent.nousresearch.com/docs/getting-started/installation) 的官方 Windows 安装流程涉及受管前缀外的变更。网关提供官方入口，不代为运行远程 PowerShell 脚本。

## 记录范围

2026-12-11 用户免除 Windows 验收。以下仅保留调整范围前的记录，未取得 Windows 构建、测试或实机通过结论。两次命令在 macOS ARM64 上使用槽位 1，`CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 都指向 `<repo>/target/rust-slot-1`。

- 实现前执行 `python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_windows_`，0 通过、1 失败。Windows npm 配方当时不可用，槽位脚本清理时查询进程受限，入口退出 1。实现后未重跑。
- `python3 scripts/cargo_slot.py cargo xwin check -j 1 --target x86_64-pc-windows-msvc -p gateway-agent-apps -p app-uninstall --tests` 在依赖编译阶段按要求停止，退出 130，已释放槽位。
