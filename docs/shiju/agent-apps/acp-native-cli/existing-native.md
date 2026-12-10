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
| macOS x64（Rosetta） | 受管聚焦 3 项通过。Antigravity 1.5.2 → 1.5.28、Oh My Pi 19.4.10 → 19.4.11、Hermes 0.23.6 → 1.0.0 均通过正式隔离首装、升级和回读。 |
| Linux ARM64（Debian 容器） | 受管聚焦 3 项通过，三个产品均通过正式隔离首装、升级和回读。 |
| Linux x64（Ubuntu 22.04） | QEMU 客机的受管聚焦 3 项和 Oh My Pi 官方用例通过。Antigravity 和 Hermes 在 amd64 用户态容器通过正式首装、升级及受管回读。 |

Rosetta 和 Linux ARM64 的供应商首装命令均为 `bash agy.sh --dir "$HOME/bin"`、`PI_INSTALL_DIR="$HOME/bin" sh omp.sh --binary --ref v19.4.11`，随后执行各自的 `--version`。Antigravity 公开清单的 darwin/arm64、darwin/amd64、linux/arm64、linux/amd64 均为 1.5.28。Oh My Pi 的相应构建服务稳定清单均为 19.4.11。

Linux x64 的容器预验分别按公开 SHA-512 清单与 `SHA256SUMS.txt` 校验官方制品，真实入口回读 Antigravity 1.5.28 和 Oh My Pi 19.4.11。

## Rosetta 验收

```sh
python3 scripts/cargo_slot.py cargo test -j 1 --target x86_64-apple-darwin -p app-uninstall --lib native_cli_existing_native_ -- --skip official_native_cli_existing_native_
python3 scripts/cargo_slot.py cargo test -j 1 --target x86_64-apple-darwin -p app-uninstall --lib official_native_cli_existing_native_ -- --ignored --nocapture --skip official_native_cli_existing_native_hermes
```

槽位 3，两个 Cargo 缓存变量均指向该槽位的绝对路径。Antigravity 与 Oh My Pi 复用仓库的 Intel 版本探测时限后，官方组合计 2 项通过，退出 0。

补验使用同一槽位，执行 `cargo test --offline --locked -j 1 --target x86_64-apple-darwin -p app-uninstall --lib --no-run`。随后的 Mach-O x86_64 测试程序在 Rosetta 下运行两个筛选。

```sh
"$test_bin" native_cli_existing_native_ --skip official_native_cli_existing_native_
"$test_bin" official_native_cli_existing_native_hermes --ignored --nocapture
```

聚焦 3 项、Hermes 官方 1 项通过，两条均退出 0。Rosetta 下由本机 ARM64 Command Line Tools 生成 x86_64 C 夹具。Hermes 启用同一系统 Git 的 ARM64 入口核验远端地址，并在专用工具目录提供该 Git 给官方安装脚本。CLI 安装器与 Python 运行时仍按 Intel 目标执行。测试程序 SHA-256 为 `8b32f89f5ed761e5769007921bedf3fd9709a33c6b2b461abc05cc18c166ab2d`。

## Linux 受管验收

原生 ARM64 使用任务 12 的 Debian 12 构建镜像与原生容器。Linux x64 使用同一 ARM64 编译容器交叉构建，再把测试程序传入独立 Ubuntu 22.04 QEMU 系统客机。Linux 以普通用户执行测试，源码快照只读，安装写入各自的私有临时目录。`CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均指向共享槽位 1 的仓库内 `target/rust-slot-1` 绝对路径，两个目标依次编译。 [ACP Linux 双架构验收环境](../../../dev/acp/linux-acceptance-environment.md)

```sh
cargo test --offline --locked -j 1 -p app-uninstall --lib --target aarch64-unknown-linux-gnu --no-run
cargo test --offline --locked -j 1 -p app-uninstall --lib --target x86_64-unknown-linux-gnu --no-run
```

两条构建命令均退出 0。构建输入为提交 `218f654ad8` 与本次三个任务专属 Rust 文件的 Rosetta 适配。ARM64 测试程序 SHA-256 为 `b88d063f481d7cfaea5dfe6181e452f52876b2cfc2b097d61e6a00e16f2b10fc`，x64 为 `eb465a8de02fa696aec7cbf6ba0ae89971f26cf48686687fffaa8b0a54f2b972`。

```sh
"$test_bin" native_cli_existing_native_ --skip official_native_cli_existing_native_
"$test_bin" official_native_cli_existing_native_ --ignored --nocapture --test-threads=1 --skip official_native_cli_existing_native_hermes
"$test_bin" official_native_cli_existing_native_hermes --ignored --nocapture
```

在 x64 客机上，聚焦命令另加 `--test-threads=1`。

ARM64 容器报告 `aarch64`、内核 `7.0.14-linuxkit`、glibc 2.36。三个聚焦用例和三个官方用例均通过，三组均退出 0。Antigravity、Oh My Pi 和 Hermes 分别回读 `1.5.2 → 1.5.28`、`19.4.10 → 19.4.11` 和 `0.23.6 → 1.0.0`。

x64 客机运行 `x86_64`、内核 `5.15.0-203-generic`、glibc 2.35。客机镜像通过 Ubuntu 官方 SHA-256 校验。客机内测试程序的 SHA-256 与编译产物一致，三个聚焦用例通过，退出 0。Oh My Pi 官方用例通过并回读 `19.4.10 → 19.4.11`。

x64 首轮 Antigravity 与 Oh My Pi 官方组合为 1 项通过、1 项失败，退出 101。Antigravity 首装返回成功，随后受管状态的 2 秒版本探测返回 `TimedOut`。首轮 Hermes 的 SSH 会话退出 255，Docker 记录客机容器 `OOMKilled=true`、退出 137，当时另一台验收客机也在运行。前序客机释放后，在 1152 MiB 客机内存和 1850 MiB 容器上限下重新运行 Hermes，Docker 再次记录 `OOMKilled=true`、退出 137，测试未返回首装或升级结果。

Antigravity 单独重试时，1850 MiB 上限下的容器同样被 Docker 因内存压力终止，退出 137。清空 QEMU 队列并把本任务容器上限提高到 3500 MiB 后，以下命令可运行至首装后的状态检查，仍复现 `TimedOut`，0 项通过、1 项失败，退出 101。

```sh
"$test_bin" --ignored --nocapture --exact local::native_cli_tests::existing_native::official_native_cli_existing_native_antigravity
```

Hermes 随后在同一客机单独复验。Docker 未报告 OOM。运行约 27 分钟后，诊断 SSH 多次在握手阶段超时，测试进程未输出验收结果。停止本任务客机后，SSH 退出 255。后续使用 Ubuntu amd64 用户态容器复验这两项。

### Linux x64 用户态容器复验

从现有 Ubuntu 22.04 amd64 验收镜像 `shiju-acp-linux-env:ubuntu22-amd64` 派生临时镜像，使用 Ubuntu 仓库的 `curl`、`openssl`、`xz-utils` 和 `unzip`。两个用例分别在 Docker Desktop ARM64 后端的 `--platform linux/amd64` 用户态容器运行。容器报告 `x86_64`、LinuxKit `7.0.14-linuxkit` 和 glibc 2.35，用户 UID 为 10001。测试 ELF 只读挂载。每个容器独立创建 `HOME` 与 `TMPDIR`，移除所有容器 capabilities 并启用 `no-new-privileges`。

从共享槽位 1 复用保留的 `app-uninstall` x64 测试产物，主机和容器的 SHA-256 均为 `fb640f182d6d13e2f49d9677b6f4b74b7282511ccad30763f7c3d6c33aa27484`。这份缓存产物的摘要与此前 QEMU 客机使用的产物不同。运行前以 `--list official_native_cli_existing_native_` 核对两个官方用例名称。用例沿用内置的正式安装器及旧发行校验，状态回读时限保持 2 秒。

```sh
"$test_bin" --ignored --nocapture --test-threads=1 --exact local::native_cli_tests::existing_native::official_native_cli_existing_native_antigravity
"$test_bin" --ignored --nocapture --test-threads=1 --exact local::native_cli_tests::existing_native::official_native_cli_existing_native_hermes
```

Antigravity 用例退出 0，1 项通过、0 项失败。官方首装后校验种入的 `1.5.2`，经受管入口升级并回读 `1.5.28`，保持安装 ID 与入口来源。

Hermes 首轮用例退出 101，0 项通过、1 项失败，固定提交首装时上游安装器退出 1。独立运行同一官方安装器和固定提交复现退出 1。检出和 Python 安装成功后，官方工具安装器下载的 Node 在 `--version` 阶段因缺少 `libatomic.so.1` 退出 127。临时镜像补装 Ubuntu `libatomic1` `12.3.0-1ubuntu1~22.04.3` 后，原用例完成 `0.23.6` 首装及受管回读。其后的官方升级中安装器退出 1，用例退出 101，Docker 记录 `OOMKilled=true`。当时其他回归容器也在共用 Docker Desktop 的约 5 GiB 内存。

前序回归容器退出后，在新建容器用同一带 `libatomic1` 的镜像和同一测试程序复跑 Hermes。用例退出 0，1 项通过、0 项失败，Docker 记录 `OOMKilled=false`。正式首装回读 `0.23.6`，再通过同一受管入口升级并回读 `1.0.0`，升级前后的安装 ID、实际入口和来源检查均通过。
