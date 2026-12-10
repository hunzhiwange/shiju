# 原生命令产品验收

2026-12-11 在 macOS 27.0 arm64、Node.js 24.22.3 和 npm 11.19.1 上验证。测试从共用的执行宿主状态、发布查询、预览和执行入口操作独立临时前缀。版本探测调用原生入口的 `--version`，使用隔离的 HOME、PATH 和关闭的 stdin。

## 官方来源和版本

| 规范键 | 原生入口 | 固定测试版本与探测输出 | 官方发布和许可 |
| --- | --- | --- | --- |
| `dimcode` | DimCode `dim` | `dimcode 0.5.36` → `dimcode 0.5.38`。官方 `dimcode` npm 包将 `dim` 和 `dimcode` 映射到同一启动器，经可选依赖安装对应平台的二进制。受管入口为 `dim`。 | [CLI 文档](https://dimcode.dev/en/docs/cli/) · [npm 元数据](https://registry.npmjs.org/dimcode/0.5.38)。该版本的 npm 元数据未声明许可证。 |
| `autohand` | Autohand Code `autohand` | `0.9.13 (22695229)` → `0.9.14 (9516cb5f)`。安装和升级走厂商支持的 `autohand-cli` npm 发行，版本回读取开头的版本号。 | [官方安装和更新](https://docs.autohand.ai/working-with-autohand-code/release-notes) · [npm 元数据及 Apache-2.0](https://registry.npmjs.org/autohand-cli/0.9.14) |
| `auggie` | Auggie CLI `auggie` | `1.2.2` → `1.2.3`。版本输出首行为发行版本，后续为提交和构建日期。配方使用 `@augmentcode/auggie` 的 1.x 起始版本范围。 | [官方 npm 安装](https://docs.augmentcode.com/cli/overview) · [npm 元数据](https://registry.npmjs.org/@augmentcode%2fauggie/1.2.3)。归档中的 `LICENSE.md` 为专有许可。 |
| `snow` | Snow CLI `snow` | `0.9.19` → `0.9.20`。正式 `snow-ai` 包的 `snow` 指向 `bundle/cli.mjs`。两个版本均在非交互模式输出版本号。 | [官方安装手册](https://github.com/MayDay-wpf/snow-cli/blob/main/docs/usage/en/01.Installation%20Guide.md) · [npm 元数据及 MIT 许可](https://registry.npmjs.org/snow-ai/0.9.20) |
| `sigit` | siGit Code `sigit` | `sigit 1.7.10` → `sigit 1.7.11`。macOS arm64 选用官方发布归档，Linux 使用官方 `@getsigit/sigit`。npm 启动器从对应架构的可选依赖解析 `bin/sigit`。 | [官方安装](https://sigit.si/sigit/sigit/blob/main/docs/install.md?plain=1) · [官方发布](https://github.com/getsigit/sigit/releases) · [Linux npm 元数据](https://registry.npmjs.org/@getsigit%2fsigit/1.7.11) · [Apache-2.0](https://github.com/getsigit/sigit#sigit-code) |

npm 配方限定为上述包和官方 registry，按稳定版本查询，安装时校验 Node 版本要求、包含可选依赖并禁用 npm 生命周期脚本。升级以同一个 npm 包的更高版本暂存、核验并替换受管入口。受管入口的包名、`bin` 映射、真实路径、清单版本和实际探测结果参与归属或版本校验。

siGit 对正式 GitHub 归档和归档内可执行文件分别校验 SHA-256。归档摘要已与 GitHub Releases API 的 asset 摘要核对。Snow 和 siGit 的原版安装从各自官方发布源获取，原生受管入口的路径和归属校验独立于仓库维护的 ACP 补丁运行时。

| siGit 发行 | `sigit-macos-arm64.tar.gz` SHA-256 | 归档内 `sigit` SHA-256 |
| --- | --- | --- |
| [v1.7.10](https://github.com/getsigit/sigit/releases/tag/v1.7.10) | `2802e3a5a430e72b3c448e83e68509ad5668e4a19873b0ff0c917575400036f1` | `c4437467162a5a37b12f0e826412a5f410c7d9872214b503b211a2d43fd91dca` |
| [v1.7.11](https://github.com/getsigit/sigit/releases/tag/v1.7.11) | `e6f11f8231087301396f3e69fa88973cba75823e72e12196221c334e6c014156` | `933779ec84b78bf5e064614766980ef4af3dd8665f4ff3fc8b7799f93e33d93d` |

## 平台

| 执行宿主 | 受管能力与证据 |
| --- | --- |
| macOS arm64 | 五项均接入发布查询、发现、安装和升级。 |
| macOS x86_64 | Rosetta 中通过 Autohand、Auggie、Snow 的受管安装与升级。DimCode 和 siGit 的冷启动超出公共探测时限，保持只读发现。 |
| Linux arm64 | 原生 Debian 12 容器中五项受管安装与升级均通过。 |
| Linux x86_64 | siGit 在 Ubuntu 22.04 QEMU 系统客机通过。Autohand、Auggie 和 Snow 在 Ubuntu 22.04 amd64 用户态容器通过。DimCode 保持只读发现。 [Linux 验收环境](../../../dev/acp/linux-acceptance-environment.md) |
| Windows | 任务 14 接通 Windows 宿主后逐项复验。所列 DimCode 发行的 npm 平台包仅提供 Windows x64，Autohand CLI 文档列出 Windows x64，siGit 同版发布提供 x64、arm64。Auggie 与 Snow 的具体 Windows 版本和架构留待实机验证。 [DimCode 平台包](https://registry.npmjs.org/dimcode/0.5.38) · [Autohand 平台说明](https://docs.autohand.ai/guides/getting-started) · [siGit 平台说明](https://sigit.si/sigit/sigit/blob/main/docs/install.md?plain=1) |

## 验证命令

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_commands_ -- --skip official_native_cli_agents_commands_
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_commands_ -- --ignored
```

基线在槽位 1 实际运行 5 项，均因原生命令未登记而失败，退出 101。接线后在槽位 3 重跑同一筛选，5 项通过，退出 0。官方发行在有网络权限的同一宿主使用槽位 3，5 项通过，退出 0，耗时 210.70 秒。两组验证的 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均指向各自仓库槽位的绝对路径。

macOS arm64 的五个官方用例均发现空前缀可安装，读回表中较早版本，升级到较新版本后保留安装 ID 并重新读回。五个产品均跳过同版本请求。状态、预览和夹具执行还验证了无写授权、外部路径、跨执行主机以及 npm 跨产品安装 ID 的拒绝。siGit 额外验证同版本的其他二进制无法取得官方归档的受管归属。

### Intel macOS

Rosetta 宿主使用官方 x64 Node.js 24.22.3 和 npm 11.19.1。上述命令加 `--target x86_64-apple-darwin`，两项 Cargo 缓存环境变量均指向仓库的 `target/rust-slot-3`。隔离用例 5 项通过。首轮官方用例退出 101，Autohand、Auggie 和 Snow 完成表中的安装和升级，DimCode 首装版本校验失败，siGit 首装完成后状态未返回版本。

另在独立前缀上核对两个 Intel 制品的真实版本耗时。DimCode npm 0.5.36 首次探测 19.18 秒，再次探测 0.77 秒。siGit 1.7.10 官方 Intel 归档的两次探测分别为 7.02 秒和 0.02 秒。此结果说明共同的 npm 写后探测 5 秒和普通状态探测 2 秒无法覆盖实测冷启动。

这两项保持只读发现。在上述 Intel 隔离命令中额外跳过 `native_cli_agents_commands_autohand`、`native_cli_agents_commands_auggie` 和 `native_cli_agents_commands_snow` 后复跑，槽位 3 退出 0，两个定向用例均通过。它们验证外部命令可探测、发行不可选以及写入预览拒绝。

| Intel siGit 发行 | `sigit-macos-amd64.tar.gz` SHA-256 | 归档内 `sigit` SHA-256 |
| --- | --- | --- |
| [v1.7.10](https://github.com/getsigit/sigit/releases/tag/v1.7.10) | `ab11cb079bb1a90e3534d3efe6ffd80cb98d4ca4ea43b378f25882acbf671bf5` | `d9cc6c1638192c83d321262986f7fac635e535e3118e823db8aad6817489fd9e` |
| [v1.7.11](https://github.com/getsigit/sigit/releases/tag/v1.7.11) | `03ad90b24eef45ff9670eb78b186b9aedcfe91a9478c4a02dfba03949f68ea99` | `dd4946144477b76fef8d1c4636a84f65daf6e24a16bc71fc7420402249d38af1` |

### Linux GNU

ARM64 使用原生 Debian 12 容器，glibc 2.36、Node.js 22.23.4、npm 10.9.9。在公共槽位入口内执行上面的两个 Cargo 命令，并加入 `--locked --target aarch64-unknown-linux-gnu`。两项退出码均为 0，各通过 5 项，官方用例运行用时 148.32 秒。五项均从 npm 官方发行包安装并读回表中旧版，升级后再次读回新版，同版本请求及外部入口的更新请求被拒绝。两个 Cargo 缓存变量使用同一绝对槽位路径 `target/rust-slot-1`。

x64 使用 Ubuntu 22.04 QEMU 系统客机，内核 `5.15.0-203-generic`、glibc 2.35、x64 Node.js 24.22.3 和 npm 11.19.1。先在同一 ARM64 构建容器和槽位 1 执行 `cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-unknown-linux-gnu --no-run`，再以客机普通用户运行生成的测试程序。聚焦筛选 `native_cli_agents_commands_ --skip official_native_cli_agents_commands_` 实际 5 项通过，退出 0。首次启动因 Docker 内存不足退出 137，换用经过校验的同一 Ubuntu 基础镜像、独立新 overlay 和 1536 MiB 内存后进入 x64 客机。

系统客机的官方筛选为 `official_native_cli_agents_commands_ --ignored --test-threads=1`，运行 568.70 秒，退出 101。siGit 实际安装 `1.7.10`、拒绝同版更新并升级到 `1.7.11`。DimCode、Autohand、Auggie 和 Snow 的 npm 首装已到达共享执行器的版本校验，均报 `requested native CLI version was not installed`。同一客机的独立前缀安装 DimCode 0.5.36 后，`dim --version` 用时 9.31 秒，退出 0 并输出 `dimcode 0.5.36`。这次探测超过公共写后校验的 5 秒时限。

Ubuntu 22.04 amd64 用户态容器使用相同的 glibc 2.35 和 x64 Node、npm 版本。槽位 1 重新编译测试程序，先用 `--list` 核对有效用例，再执行 `official_native_cli_agents_commands_ --ignored --skip official_native_cli_agents_commands_sigit --test-threads=2`。4 项实际执行，退出 101。Auggie 和 Snow 均完成表中的旧版安装及新版升级，确认同版本和外部入口拒绝。DimCode 首装执行成功，状态读回未返回版本。Autohand 首轮读回旧版，但新版 npm 子进程退出 1。单独以 `official_native_cli_agents_commands_autohand --ignored` 复跑时，旧版 npm 子进程退出 1，未取得可重复的升级证据。

Autohand 0.9.14 的独立 npm 诊断退出 0，读回 `0.9.14 (9516cb5f)`。改用镜像自带的 x64 Node.js 22.23.2 和 npm 10.9.8，槽位 1 再运行唯一的 `official_native_cli_agents_commands_autohand --ignored`。正常完成安装 `0.9.13`、同版拒绝、外部入口拒绝以及升级并读回 `0.9.14`，退出 0，1 项通过，耗时 171.47 秒。

DimCode 也以相同的 Node.js 22、npm 10 组合单独运行 `official_native_cli_agents_commands_dimcode --ignored`。首装后的状态仍未读到版本，1 项实际执行，退出 101，耗时 24.50 秒。在只读配方验证阶段，同一容器运行 `native_cli_agents_commands_dimcode` 和 `native_cli_agents_commands_autohand` 两个完整测试名并加 `--exact`，实际通过 2 项，退出 0。DimCode 保留只读配方，Autohand 根据 Node.js 22 的官方验收启用 Linux x64 管理。
