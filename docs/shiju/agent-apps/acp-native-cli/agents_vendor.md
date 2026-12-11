# 工具链与桥接产品的原生 CLI 验收

2026-12-11 使用网关共用的发现、预览和执行入口，以普通用户在独立 HOME、配置和安装前缀内验收。每个单元格记录旧版首次安装和升级后的实际版本回读。Vibe 另做冷安装，再在第二个前缀准备官方旧版并原位更新。Windows 由任务 14 验收。

| ACP 键与普通终端命令 | macOS ARM64 | macOS x64（Rosetta） | Debian 12 ARM64 | Ubuntu 22.04 x64 用户态 |
| --- | --- | --- | --- | --- |
| `mimo-code` · `mimo` | 0.1.17 → 0.1.18 | 0.1.17 → 0.1.18 | 0.1.17 → 0.1.18 | 0.1.17 → 0.1.18 |
| `cortex-code` · `cortex` | 1.2.46 → 1.2.64 | 1.2.46 → 1.2.64 | 1.2.46 → 1.2.64 | 1.2.46 → 1.2.64 |
| `kilocode` · `kilo` | 7.8.38 → 7.8.40 | 7.8.38 → 7.8.40 | 7.8.38 → 7.8.40 | 7.8.38 → 7.8.40 |
| `vibe` · `vibe` | 3.2.1 → 3.2.2 | 2.23.0 → 2.24.0 | 3.2.1 → 3.2.2 | 3.2.1 → 3.2.2 |
| `amp-acp` · `amp` | A → B | A → B | A → B | A → B |

Amp 的 A 为 `0.0.1796904055-gcbf9ab`，B 为 `0.0.1796918443-g16645f`。所有产品均通过普通命令的 `--version` 回读。网关根据执行主机、应用和真实入口识别实例。升级后原实例 ID 保持有效，撤销写授权后写操作关闭。外部实例不能作为受管升级目标，外部入口内容保留。受审归档拒绝同版、降级及未登记版本，升至最新受审版后 `can_update` 为假。

## 发行与归属

### MiMo Code

使用小米官方 MIT 许可的独立发行。macOS 使用两种架构各自的 ZIP，Linux ARM64 使用 GNU tar.gz，Linux x64 使用 GNU baseline tar.gz。逐一对照 GitHub Release 的 SHA-256，并固定成员 `mimo` 的 SHA-256。普通 npm 启动器和 ACP 专用构建各有独立来源。拒绝仅有相同文件名、版本号的伪造入口。 [官方发行 0.1.17](https://github.com/XiaomiMiMo/MiMo-Code/releases/tag/v0.1.17) · [0.1.18](https://github.com/XiaomiMiMo/MiMo-Code/releases/tag/v0.1.18) · [许可](https://github.com/XiaomiMiMo/MiMo-Code/blob/main/LICENSE)

Ubuntu x64 系统客机未暴露 AVX2，常规发行退出 132。基线包两版 SHA-256 分别为 `92b0d0e5e7cc93691a072aa34a6496d01799e84ae0f13f369cdc14a07a35d66a` 和 `ffbf03d12028d3989a6b61ad74e0f5751e85b114cf70c2a16a5712c298d1bb7d`。Intel macOS 和 Ubuntu x64 用户态各三次直接探测均超过原 2 秒上限，分别用时 2.45–2.62 秒和 2.209–2.361 秒。MiMo、Cortex、Amp 在发现、暂存及激活后使用相同的有界探测，x64 上限 20 秒，ARM64 上限 5 秒。

### Cortex Code

Snowflake 提供 macOS、Linux 的 ARM64 和 amd64 发行，使用适用的 Snowflake 产品条款。逐平台核对官方清单中 `1.2.46+175654.6f8561fd271f`、`1.2.64+221048.986e7698b1a7` 的文件名及 SHA-256。未打 ACP 补丁的入口输出 `Cortex Code v1.2.46` 和 `Cortex Code v1.2.64`。macOS ARM64 另在隔离供应商目录运行 `cortex update`，原入口升至 1.2.64。 [安装](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-cli) · [更新参考](https://docs.snowflake.com/en/user-guide/cortex-code/cli-reference) · [旧版清单](https://sfc-repo.snowflakecomputing.com/cortex-code-cli/a4643c4278/1.2.46%2B175654.6f8561fd271f/manifest.json) · [新版清单](https://sfc-repo.snowflakecomputing.com/cortex-code-cli/a4643c4278/1.2.64%2B221048.986e7698b1a7/manifest.json)

单独提取 `cortex` 会缺少 `fs-native-extensions`。网关在私有目录保留完整发行树，分别校验归档、启动文件和整树摘要，再原子切换入口。最大实测发行树为 20,573 项、769,945,250 字节。仅 Cortex 允许最多 24,576 项，解包仍限制为 1 GiB、32 层。仅在普通成员写完后创建两处已审查的 Playwright 相对链接。目标须为同一模块内的 `../playwright-core/cli.js` 单链接普通文件，链接位置、类型及文本计入树摘要。其他产品维持 4,096 项限制并拒绝 tar 链接。

Intel 启动器用 `sysctl` 检查 Rosetta。精简 PATH 首次触发 `spawnSync sysctl ENOENT`，将系统目录 `/usr/sbin` 仅加入 macOS x64 Cortex 版本探测子进程后，两版入口独立回读用时 2.04 和 1.84 秒。CLI 搜索目录仍由宿主提供。

### Kilo

使用 MIT 许可的 `@kilocode/cli` 7.x。核对 npm 清单中 `kilo`、`kilocode` 指向同一启动器，并按平台选择 `@kilocode/cli-{darwin,linux}-{arm64,x64}` 可选依赖。macOS ARM64 独立前缀执行 `npm install --global @kilocode/cli@7.8.38 --registry=https://registry.npmjs.org --engine-strict --include=optional --ignore-scripts=true` 后两个别名均输出 7.8.38。网关只激活 `kilo`。用例核对包身份、同版拒绝、跨应用及跨主机 ID 拒绝和外部入口保留。 [安装](https://kilo.ai/install) · [npm 7.8.38](https://registry.npmjs.org/@kilocode%2Fcli/7.8.38) · [npm 7.8.40](https://registry.npmjs.org/@kilocode%2Fcli/7.8.40)

### Mistral Vibe

使用 Apache-2.0 许可的 PyPI 包 `mistral-vibe`。网关需要可执行的 uv，单独设置工具目录、入口目录、缓存、Python 目录与 HOME。更新前验证 `vibe` 的实际路径和 `uv-receipt.toml`，外部 `vibe-acp` 或 `vibe-app-server` 冲突会禁止写入。网关提供原位更新，同版返回无新版。 [安装](https://docs.mistral.ai/vibe/code/cli/) · [许可](https://github.com/mistralai/mistral-vibe/blob/main/LICENSE) · [3.2.1](https://pypi.org/project/mistral-vibe/3.2.1/#files) · [3.2.2](https://pypi.org/project/mistral-vibe/3.2.2/#files)

macOS ARM64 和 Linux 采用 `uv tool install --no-config --python 3.14 --managed-python --default-index https://pypi.org/simple mistral-vibe`，升级时包参数为 `mistral-vibe@latest`。旧版准备使用 `mistral-vibe==3.2.1`。普通 `uv tool upgrade` 会保留精确 pin。Linux wheel 标记为 `manylinux_2_28`。

Intel macOS 的 3.2.2 固定依赖 `cryptography==51.0.0`，缺少该平台 wheel，回退源码构建失败。使用 Intel uv 0.13.7 的 `uv tool install --no-config --python 3.13 --managed-python --default-index https://pypi.org/simple --no-build --upgrade 'mistral-vibe>=2.24.0'`，让 uv 选择依赖齐全的正式版。冷安装回读 2.24.0，另以 `mistral-vibe==2.23.0` 准备旧环境后按相同命令升级，原入口回读 2.24.0。 [3.2.2 元数据](https://pypi.org/pypi/mistral-vibe/3.2.2/json) · [cryptography 51.0.0](https://pypi.org/project/cryptography/51.0.0/#files) · [2.23.0](https://pypi.org/project/mistral-vibe/2.23.0/#files) · [2.24.0](https://pypi.org/project/mistral-vibe/2.24.0/#files)

### Amp

管理 Amp CLI 当前官方 `@ampcode/cli` 的单平台包 `@ampcode/cli-{darwin,linux}-{arm64,x64}`。逐份核对 npm 包名、OS、CPU、版本和 `dist.integrity` 的 SHA-512，固化归档、`package/amp` 和完整目录的 SHA-256，随包保留 `LICENSE.md`。两版的提交后缀参与精确身份匹配，升级顺序取自已审查的从新到旧列表。仓库 `amp-acp` 桥和旧 `@sourcegraph/amp` 本地引擎由各自生命周期管理。 [官方安装](https://ampcode.com/docs/cli) · [包名迁移](https://ampcode.com/news/npm-package-changes) · [旧版平台包](https://registry.npmjs.org/@ampcode%2Fcli-darwin-arm64/0.0.1796904055-gcbf9ab) · [新版平台包](https://registry.npmjs.org/@ampcode%2Fcli-darwin-arm64/0.0.1796918443-g16645f)

另行校验 macOS ARM64 的两份 CDN 二进制及供应商 SHA-256。在临时 HOME 执行 `amp update` 后，`.amp/bin/amp` 输出新版，原 `.local/bin/amp` 仍输出旧版。网关使用受审整包激活，并从原受管入口回读实际版本。

## 验收命令与结果

Rust 验证均经 `scripts/cargo_slot.py` 串行执行。下表槽位 N 的 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均为 `<仓库绝对路径>/target/rust-slot-N`。本地用例走隔离子进程和真实文件系统，联网用例显式使用 `--ignored` 下载官方发行。安装过程中未传入用户的配置和登录凭据。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_vendor_ -- --skip official_native_cli_agents_vendor_ --test-threads=1
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_vendor_ -- --ignored
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib -- native_cli_copilot_cursor_bundle_ native_cli_reviewed_archive_ --test-threads=1
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib -- official_native_cli_agents_vendor_cortex official_native_cli_agents_vendor_amp --ignored --test-threads=1 --nocapture
```

- macOS 27.0（26A428）ARM64 首次定向验证在槽位 4，0 通过、5 失败，Cargo 退出 101，受限环境拒绝清理时的进程查询，入口退出 1。首次接入后槽位 3 定向 3 通过、2 忽略，退出 0。联网 3 通过、2 失败，退出 101。MiMo、Kilo、Vibe 完成表中升级，Cortex 和 Amp 当时缺少配方。
- 恢复 Cortex 和 Amp 断言后，槽位 1 定向 3 通过、2 失败，退出 101。接入后 7 通过，补齐归档夹具后 10 通过、0 失败、0 忽略。Cursor 和单文件归档回归 3 通过。官方 Cortex、Amp 单独串行运行 70.98 秒，2 通过。三组最终命令均退出 0。
- Intel macOS 在 `--lib` 后追加 `--target x86_64-apple-darwin`。槽位 1 首轮本地 3 通过、2 忽略，退出 0。联网退出 101，Kilo 升级成功，MiMo 在状态探测超时，Vibe 在依赖构建失败。使用 Node.js 24.22.3、npm 11.19.1，初验 uv 0.11.33，兼容安装复验 uv 0.13.7。
- Intel macOS 槽位 3 执行 `official_native_cli_agents_vendor_ -- --ignored --skip official_native_cli_agents_vendor_kilo --test-threads=1 --nocapture`，耗时 206.60 秒，3 通过、1 失败，退出 101。Amp、MiMo、Vibe 均完成表中升级，Cortex 首次探测缺少系统命令。
- 修复 Intel Cortex 探测后，槽位 3 串行运行以下命令。定向 10 通过、0 失败、0 忽略，官方 Cortex 1 通过、0 失败，耗时 106.43 秒，两次均退出 0。

```sh
cargo test -j 1 -p app-uninstall --lib --target x86_64-apple-darwin native_cli_agents_vendor_ -- --skip official_native_cli_agents_vendor_ --test-threads=1
cargo test -j 1 -p app-uninstall --lib --target x86_64-apple-darwin official_native_cli_agents_vendor_cortex -- --ignored --nocapture --test-threads=1
```

### Linux 执行环境

原生 Debian 12 ARM64 容器使用 glibc 2.36，Ubuntu 22.04 x64 用户态容器使用 glibc 2.35。补验使用 LinuxKit 7.0.14、Node.js 24.22.3，按目标架构只读挂载测试程序和 Node，丢弃容器能力并禁止提权。源码以 `b34b86bd6f` 和本次变更准备，随后加入的 Intel macOS 专用探测路径只在该平台生效。 [双架构环境](../../../dev/acp/linux-acceptance-environment.md)

初验复用 `a838f8848e` 的结果。两种架构均使用槽位 1、uv 0.11.33。Debian ARM64 使用 Node.js 22.23.4、npm 10.9.9，本地 3 通过、2 忽略，退出 0。联网首轮退出 101，Vibe 通过，Kilo、MiMo 探测失败，编译结束后串行重跑两项，耗时 58.06 秒，均通过，退出 0。Ubuntu x64 本地 3 通过、2 忽略，退出 0。首轮 Node.js 24.22.3、npm 11.19.1 下 Vibe 通过，Kilo、MiMo 探测失败，退出 101。改用镜像自带 Node.js 22.23.2、npm 10.9.8，Kilo 通过，MiMo 探测超时，退出 101。

另一次 Ubuntu x64 QEMU 系统客机运行内核 `5.15.0-203-generic`。相同摘要的初验程序在客机本地 3 通过、2 忽略，退出 0。联网执行 Kilo 期间，宿主内存限制终止容器，SSH 退出 255、容器退出 137。上表的 Linux x64 正式安装升级证据来自 Ubuntu 用户态容器。

槽位 1 的构建脚本在 ARM64 环境顺序执行以下两条命令，分别提取 Cargo 输出的测试程序。第二条使用 `x86_64-linux-gnu-gcc` 交叉链接。

```sh
cargo test --locked -j 1 -p app-uninstall --lib --target aarch64-unknown-linux-gnu --no-run --message-format=json-render-diagnostics
cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-unknown-linux-gnu --no-run --message-format=json-render-diagnostics
/app_uninstall native_cli_agents_vendor_ --skip official_native_cli_agents_vendor_ --test-threads=1
# ARM64
/app_uninstall official_native_cli_agents_vendor_ --ignored --skip official_native_cli_agents_vendor_kilo --skip official_native_cli_agents_vendor_vibe --skip official_native_cli_agents_vendor_mimo --test-threads=1 --nocapture
# x64
/app_uninstall official_native_cli_agents_vendor_ --ignored --skip official_native_cli_agents_vendor_kilo --skip official_native_cli_agents_vendor_vibe --test-threads=1 --nocapture
```

- ARM64 构建退出 0，测试程序 SHA-256 为 `e289121cc6262a66f9876d2ef442db9758f913578fc033abe6aab3e9e2374df9`。本地 10 通过、0 失败、0 忽略，官方 Amp 和 Cortex 2 通过、0 失败，耗时 73.92 秒，两次均退出 0。
- x64 构建退出 0，测试程序 SHA-256 为 `d04a893ebfba80cc9a5df6c754b3c779ec66590001155f9d04fb0cf800e34026`。本地 10 通过、0 失败、0 忽略，官方 Amp、Cortex 和 MiMo 3 通过、0 失败，耗时 242.71 秒，两次均退出 0。
