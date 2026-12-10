# Antigravity、Oh My Pi、Hermes 原生 CLI 验收

日期为 2026-12-11（Asia/Shanghai）。主验收环境为 macOS 27.0 arm64。测试使用临时 HOME、私有安装前缀和独立子进程，运行真实 `--version`。以下入口对应各产品的独立终端 CLI。

## 官方发行与受管入口

| 规范键及产品 | 官方来源与分发 | 受管路径和版本 |
| --- | --- | --- |
| `antigravity` · Google Antigravity CLI | [POSIX 安装器](https://antigravity.google/cli/install.sh)、[CLI 文档](https://antigravity.google/docs/cli/reference/)、[Google Antigravity 条款](https://antigravity.google/terms/) | `bin/agy`，现有私有目录和 SHA-256 收据。官方安装器的 `--dir` 只取当前平台清单公布的版本，并核对 SHA-512。首装和升级先在暂存区运行同一个安装器。 |
| `omp` · Oh My Pi | [官方安装器](https://omp.sh/install)、[19.4.10 发行](https://github.com/can1357/oh-my-pi/releases/tag/v19.4.10)、[19.4.11 发行](https://github.com/can1357/oh-my-pi/releases/tag/v19.4.11)、[MIT 许可](https://github.com/can1357/oh-my-pi/blob/main/LICENSE) | `bin/omp`，安装器接收私有 `PI_INSTALL_DIR` 和固定 `--binary --ref v19.4.11`，官方安装器核对签名清单和 SHA-256。保留现有私有目录及收据。 |
| `hermes` · Nous Research Hermes Agent | [官方安装器](https://raw.githubusercontent.com/NousResearch/hermes-agent/main/scripts/install.sh)、[0.23.6 发行](https://github.com/NousResearch/hermes-agent/releases/tag/v0.23.6)、[1.0.0 发行](https://github.com/NousResearch/hermes-agent/releases/tag/v1.0.0)、[MIT 许可](https://github.com/NousResearch/hermes-agent/blob/main/LICENSE) | `bin/hermes` 指向私有发行目录下的官方 `.hermes/bin/hermes`。源码检出和安装器数据分别保存在同一个私有发行目录内的 `checkout` 和 `data`。核对 Git 源、实际入口和版本后才切换链接，并通过最终入口再次探测。不启动后台服务。 |

Antigravity 和 Hermes 跟随官方稳定发行。候选版本与当前一致时保留原入口。Oh My Pi 的固定发行列表只提供使用当前官方安装器能通过新签名清单验证的版本。外部安装通过其原始入口发现，预览拒绝替换外部实例。定向测试检查书面授权所选主机和应用、无写环境时的只读状态，以及模拟下载失败后仍可运行的旧版本；旧入口和收据在候选验证失败时保留。

## 定向验收

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_existing_native_ -- --skip official_native_cli_existing_native_
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib cc_apps_agy_managed_ -- --test-threads=1
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib cc_apps_omp_managed_ -- --test-threads=1
python3 scripts/cargo_slot.py cargo test -j 1 -p app-lifecycle --lib cc_apps_kimi_omp_
python3 scripts/cargo_slot.py cargo test -j 1 -p app-lifecycle --lib cc_apps_hermes_agy_
```

槽位 4，`CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均为仓库内 `target/rust-slot-4` 的绝对路径。上述命令均退出 0，有效测试分别通过 3、6、6、3、2 项。基线三项因共用状态报告不可用而失败。

## 官方发行验收

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_existing_native_ -- --ignored --nocapture
```

最终 macOS ARM64 官方组在槽位 1 退出 0，3 项通过、0 项失败。两个 Cargo 缓存变量都指向该槽位的绝对路径。

| 产品 | 安装与升级后的实际回读 |
| --- | --- |
| Antigravity | 首装 1.5.28，读回经校验的 1.5.2 后升级至 1.5.28。入口来源为 `system`。 |
| Oh My Pi | 首装 19.4.11，读回经校验的 19.4.10 后升级至 19.4.11。入口来源为 `system`。 |
| Hermes | 首装 0.23.6，再升级至 1.0.0。入口来源为 `native`。 |

三个产品均通过了升级前后的稳定安装 ID、实际可运行入口、版本与来源回读。

- Antigravity 使用当前清单执行独立首装，正式升级前用官方 1.5.2 附件种入旧版并通过实际入口读回版本。预验使用 [原 macOS 发行清单](../macos/agy-manifest.json) 的 SHA-512。跨平台用例使用 [官方 1.5.2 发行](https://github.com/google-antigravity/antigravity-cli/releases/tag/1.5.2) 附件的 SHA-256。
- Oh My Pi 的 19.4.10 安装曾被当前安装器拒绝。该版本的新版签名清单返回 404，19.4.11 的清单和签名可验证。旧版种子使用发布方 [19.4.10 SHA256SUMS.txt](https://github.com/can1357/oh-my-pi/releases/download/v19.4.10/SHA256SUMS.txt) 验证，GitHub 发行附件摘要也吻合。首装和升级使用正式 19.4.11 安装器。
- Hermes 使用官方安装器的 `--commit` 首装固定的 0.23.6 发行提交，再由同一受管入口请求稳定版。两次回读校验安装 ID、源码入口、来源和实际版本。

## 平台矩阵

Unix 配方覆盖 macOS arm64、macOS x64、Linux arm64 和 Linux x64。Windows 由后续平台任务处理。

| 环境 | 证据 |
| --- | --- |
| macOS ARM64 | 见上述定向和官方发行验收。 |
| macOS x64（Rosetta） | Antigravity 1.5.2 → 1.5.28、Oh My Pi 19.4.10 → 19.4.11 均通过正式隔离首装、升级和回读。 |
| Linux ARM64（Debian 容器） | 使用已有 `node:22-bookworm` 镜像，以非 root、只读根和私有临时 HOME 运行两个官方安装脚本。Antigravity 1.5.28 与 Oh My Pi 19.4.11 首装和真实 `--version` 通过。 |
| Linux x64（Ubuntu 容器） | 已有镜像缺少 `curl`。在非 root 只读容器中用 Python 下载官方发布附件，分别按公开 SHA-512 清单与 `SHA256SUMS.txt` 校验。真实入口回读 Antigravity 1.5.28、Oh My Pi 19.4.11。 |

Rosetta 和 Linux ARM64 的供应商首装命令均为 `bash agy.sh --dir "$HOME/bin"`、`PI_INSTALL_DIR="$HOME/bin" sh omp.sh --binary --ref v19.4.11`，随后执行各自的 `--version`。Antigravity 公开清单的 darwin/arm64、darwin/amd64、linux/arm64、linux/amd64 均为 1.5.28。Oh My Pi 的相应构建服务稳定清单均为 19.4.11。

## Rosetta 验收

```sh
python3 scripts/cargo_slot.py cargo test -j 1 --target x86_64-apple-darwin -p app-uninstall --lib native_cli_existing_native_ -- --skip official_native_cli_existing_native_
python3 scripts/cargo_slot.py cargo test -j 1 --target x86_64-apple-darwin -p app-uninstall --lib official_native_cli_existing_native_ -- --ignored --nocapture --skip official_native_cli_existing_native_hermes
```

槽位 3，两个 Cargo 缓存变量均指向该槽位的绝对路径。第一条退出 101，0 项通过、3 项失败。当前机器的 Command Line Tools 仅有 ARM 架构的 `libxcrun`，Rosetta 进程无法调用 `/usr/bin/cc` 编译这些 C 夹具。第二条最终退出 0，2 项通过、0 项失败。Antigravity 与 Oh My Pi 复用仓库的 Intel 版本探测时限后，通过了此前失败的官方回读。

Hermes 尚需可运行 Intel Git 工具的主机完成官方验收。Linux 容器证据覆盖供应商制品及入口，Linux 的受管首装与升级套件仍待执行。
