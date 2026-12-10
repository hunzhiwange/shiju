# 原生命令产品验收

2026-12-11 在 macOS 27.0 arm64、Node.js 24.22.3 和 npm 11.19.1 上验证。测试从共用的执行宿主状态、发布查询、预览和执行入口操作独立临时前缀。版本探测调用原生入口的 `--version`，使用隔离的 HOME、PATH 和关闭的 stdin。

## 官方来源和版本

| 规范键 | 原生入口 | 固定测试版本与探测输出 | 官方发布和许可 |
| --- | --- | --- | --- |
| `dimcode` | DimCode `dim` | `dimcode 0.5.36` → `dimcode 0.5.38`。官方 `dimcode` npm 包将 `dim` 和 `dimcode` 映射到同一启动器，经可选依赖安装对应平台的二进制。受管入口为 `dim`。 | [CLI 文档](https://dimcode.dev/en/docs/cli/) · [npm 元数据](https://registry.npmjs.org/dimcode/0.5.38)。该版本的 npm 元数据未声明许可证。 |
| `autohand` | Autohand Code `autohand` | `0.9.13 (22695229)` → `0.9.14 (9516cb5f)`。安装和升级走厂商支持的 `autohand-cli` npm 发行，版本回读取开头的版本号。 | [官方安装和更新](https://docs.autohand.ai/working-with-autohand-code/release-notes) · [npm 元数据及 Apache-2.0](https://registry.npmjs.org/autohand-cli/0.9.14) |
| `auggie` | Auggie CLI `auggie` | `1.2.2` → `1.2.3`。版本输出首行为发行版本，后续为提交和构建日期。配方使用 `@augmentcode/auggie` 的 1.x 起始版本范围。 | [官方 npm 安装](https://docs.augmentcode.com/cli/overview) · [npm 元数据](https://registry.npmjs.org/@augmentcode%2fauggie/1.2.3)。归档中的 `LICENSE.md` 为专有许可。 |
| `snow` | Snow CLI `snow` | `0.9.19` → `0.9.20`。正式 `snow-ai` 包的 `snow` 指向 `bundle/cli.mjs`。两个版本均在非交互模式输出版本号。 | [官方安装手册](https://github.com/MayDay-wpf/snow-cli/blob/main/docs/usage/en/01.Installation%20Guide.md) · [npm 元数据及 MIT 许可](https://registry.npmjs.org/snow-ai/0.9.20) |
| `sigit` | siGit Code `sigit` | `sigit 1.7.10` → `sigit 1.7.11`。安装官方 arm64 发布归档中的 `sigit`，升级时替换受管前缀中的同一入口。 | [官方安装](https://sigit.si/sigit/sigit/blob/main/docs/install.md?plain=1) · [官方发布](https://github.com/getsigit/sigit/releases) · [Apache-2.0](https://github.com/getsigit/sigit#sigit-code) |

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
| macOS x86_64、Linux arm64、Linux x86_64 | 五项均配置原生入口发现，受管安装和升级待对应宿主验收。本机没有专用 Intel Mac，现有 Linux Node 镜像没有验收所需的 Rust 构建环境。 |
| Windows | 任务 14 接通 Windows 宿主后逐项复验。所列 DimCode 发行的 npm 平台包仅提供 Windows x64，Autohand CLI 文档列出 Windows x64，siGit 同版发布提供 x64、arm64。Auggie 与 Snow 的具体 Windows 版本和架构留待实机验证。 [DimCode 平台包](https://registry.npmjs.org/dimcode/0.5.38) · [Autohand 平台说明](https://docs.autohand.ai/guides/getting-started) · [siGit 平台说明](https://sigit.si/sigit/sigit/blob/main/docs/install.md?plain=1) |

## 验证命令

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_commands_ -- --skip official_native_cli_agents_commands_
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_commands_ -- --ignored
```

基线在槽位 1 实际运行 5 项，均因原生命令未登记而失败，退出 101。接线后在槽位 3 重跑同一筛选，5 项通过，退出 0。官方发行在有网络权限的同一宿主使用槽位 3，5 项通过，退出 0，耗时 210.70 秒。两组验证的 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均指向各自仓库槽位的绝对路径。

五个官方用例均发现空前缀可安装，读回表中较早版本，升级到较新版本后保留安装 ID 并重新读回。五个产品均跳过同版本请求。状态、预览和夹具执行还验证了无写授权、外部路径、跨执行主机以及 npm 跨产品安装 ID 的拒绝。siGit 额外验证版本相同的其他二进制无法取得官方归档的受管归属。
