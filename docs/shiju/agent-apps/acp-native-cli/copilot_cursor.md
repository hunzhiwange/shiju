# Copilot、Cursor、Droid、Kiro 原生 CLI 验收

2026-12-11 完成四款产品在 macOS 和 Linux 的 ARM64、x64 宿主上的官方发行验收。受管前缀与子进程 HOME 均在临时目录。原生入口仅以 `--version` 探测，使用网关复用的本机状态、预览和执行入口。ACP 启动追加参数来自现有注册。

| 产品 | 首装 → 升级回读 | macOS ARM64 | macOS x64 | Linux ARM64 | Linux x64 |
| --- | --- | --- | --- | --- | --- |
| Copilot | `1.0.123 → 1.0.124` | 原生通过 | Rosetta 通过 | 原生容器通过 | Ubuntu 用户态容器通过 |
| Cursor | `2026.12.10-878bda3 → 2026.12.10-bbb5732` | 原生通过 | Rosetta 通过 | 原生容器通过 | Ubuntu 系统客机通过 |
| Droid | `1.30.0 → 1.31.0` | 原生通过 | Rosetta 通过 | 原生容器通过 | Ubuntu 用户态容器通过 |
| Kiro | `3.10.0 → 3.10.1` | 原生通过 | Rosetta 通过 | 原生容器通过 | Ubuntu 系统客机通过 |

## Copilot · `copilot`

- 官方 npm 发行 `@github/copilot` 的命令为 `copilot`，同版 `@github/copilot-darwin-arm64` 提供原生程序。ACP 另加 `--acp --stdio`。官方 npm 路径要求 Node 22 以上，包的许可证指向 `LICENSE.md`。本组选择 1.x 起的稳定版本。[安装与升级](https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli) · [旧版包元数据](https://registry.npmjs.org/@github%2fcopilot/1.0.123) · [新版包元数据](https://registry.npmjs.org/@github%2fcopilot/1.0.124)
- 验收版本为 `1.0.123 → 1.0.124`。registry 提供两版主包和 Darwin arm64 原生依赖的 SHA-512 完整性字段。共用 npm 执行器启用可选依赖，关闭生命周期脚本，检查包名、入口链接和实际运行版本。[旧版原生包](https://registry.npmjs.org/@github%2fcopilot-darwin-arm64/1.0.123) · [新版原生包](https://registry.npmjs.org/@github%2fcopilot-darwin-arm64/1.0.124)

## Cursor · `cursor`

- 官方 CLI 叫 Agent。Unix 安装器把 `agent` 和 `cursor-agent` 链接到同一个发行目录内的 `cursor-agent`。发现使用供应商专用入口 `cursor-agent`，与 Cursor 编辑器及其他程序的通用 `agent` 命令区分。[安装器](https://cursor.com/install) · [发行说明](https://prod.cursor.com/docs/release-notes) · [许可条款](https://cursor.com/terms-of-service)
- 两个 macOS arm64 官网归档在临时目录解包后用无凭据环境运行，输出分别为 `2026.11.11-b912975` 和 `2026.12.10-878bda3`。旧版 SHA-256 `2c60b58fb7d9a54c7cb9460f0cbb10d451d4af025d4451f252e5f1d956f8c66f` 与仓库已有发行审查记录一致。新版 SHA-256 `e0adaaa0b6b3779036f1350f0de76e4944fe7297b809581df3779ac418476bc9` 与供应商发布摘要一致。[旧版归档](https://downloads.cursor.com/lab/2026.11.11-b912975/darwin/arm64/agent-cli-package.tar.gz) · [新版摘要](https://downloads.cursor.com/lab/2026.12.10-878bda3/darwin/arm64/agent-cli-package.tar.gz.sha256)
- 官方入口依赖同目录的 Node、JavaScript 与工作进程。首轮的独立版本探针用于验证制品。后续整包首装、升级和权限验收见文末。定向用例覆盖 `cursor` 和 `agent` 两种同名干扰。

## Droid · `droid`

- 官方 npm 包 `@factory/cli` 提供 `droid`，随架构解析 `@factory/cli-darwin-arm64`。原生执行入口是 `droid`，ACP 使用 `droid exec --output-format acp`。npm 发行默认关闭进程内自动更新，支持用 npm 固定或更新到指定版本。本组选择 1.x 起的稳定版本，使用供应商测试过的关闭 postinstall、保留可选依赖的 launcher 路径。npm 标记为 `UNLICENSED`。[Factory 固定版本安装说明](https://docs.factory.com/droid-exec/ci-and-locked-down-environments) · [参数参考](https://docs.factory.com/droid-cli/cli-reference) · [Factory 条款](https://factory.com/terms-of-service)
- 验收版本为 `1.30.0 → 1.31.0`。registry 提供两版主包及相应 Darwin arm64 制品的 SHA-512 完整性字段。[旧版包](https://registry.npmjs.org/@factory%2fcli/1.30.0) · [新版包](https://registry.npmjs.org/@factory%2fcli/1.31.0) · [旧版原生包](https://registry.npmjs.org/@factory%2fcli-darwin-arm64/1.30.0) · [新版原生包](https://registry.npmjs.org/@factory%2fcli-darwin-arm64/1.31.0)

## Kiro · `kiro`

- 官方 standalone universal macOS 归档仅有一个可执行成员 `kirocli/bin/kiro-cli`。两版直接运行分别输出 `kiro-cli 3.10.0` 和 `kiro-cli 3.10.1`，两版 `acp --help` 均识别随包的 ACP 子命令。固定发行来自官方 stable 索引，安装复用按摘要校验的共用归档执行器。Kiro CLI 按 AWS Content 授权。[官方版本索引](https://prod.download.cli.kiro.dev/stable/index.json) · [ACP 命令](https://kiro.dev/docs/cli/acp/) · [许可证](https://kiro.dev/license/)
- 归档通过官方索引的 SHA-256 校验。配方也固定解包后成员的 SHA-256，用于校验已安装文件。两份原始文件的 arm64 严格 `codesign --verify` 返回签名无效，两份文件均可直接运行并读回版本。验收以官方归档 SHA-256 为完整性依据。

| 版本 | 归档 SHA-256 | 可执行文件 SHA-256 |
| --- | --- | --- |
| 3.10.0 | `b9eec052964bbbf82b386430e92e7a69267d19c2c0f3d5bce23c1ac28a10e72e` | `ed20903fac200001e35c84e8f0e9785c9f03cc496adc2dd192688559a7e2a52f` |
| 3.10.1 | `58e4f194afdd7e372c559a50b44e3bdfb2a0191ffef9dd3d171c8fb6f7c8fa3f` | `9709814221032e62fbf28bc62a85d1fcd63b06ac6bcfcb11363912b9e6ad8bcf` |

## 首轮平台验收范围

| 产品 | 官方发行 | 本任务执行宿主 |
| --- | --- | --- |
| Copilot | macOS、Linux、Windows 的 npm 包含 arm64/x64 依赖 | Darwin arm64 |
| Cursor | macOS、Linux、Windows 有独立安装入口 | 首轮 Darwin ARM64 校验制品及版本 |
| Droid | macOS、Linux、Windows 的 npm 包含 arm64/x64 依赖及 x64 baseline | Darwin arm64 |
| Kiro | macOS universal、Linux arm64/x64、Windows x64 从官方索引确认 | Darwin arm64 |

本轮使用 Darwin ARM64 和 Node.js 24.22.3。后续 Unix 结果见下文，Windows 执行矩阵由任务 14 验收。

## 本地定向验证

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_copilot_cursor_ -- --skip official_native_cli_copilot_cursor_
```

槽位 2 的 `CARGO_TARGET_DIR` 与 `CARGO_BUILD_BUILD_DIR` 均为 `/Users/xiangmin/worker/code/shiju/target/rust-slot-2`。基线 0 通过、4 失败，退出码 1。最终 4 通过、0 失败，退出码 0。Copilot 与 Droid 的夹具走共用包安装、升级与回读。Kiro 本地用例覆盖预览和拒绝外部链接。Cursor 本地用例覆盖别名判断。

## 官方发行验证

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_copilot_cursor_ -- --ignored
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_copilot_cursor_kiro -- --ignored
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_copilot_cursor_copilot -- --ignored
```

全部使用槽位 2。首轮 1 通过、3 失败，退出码 101。Kiro 和 Copilot 分别单项复验，均为 1 通过、0 失败，退出码 0。Copilot 复验使用临时 npm 缓存预取的同版官方包，实际 npm 仍执行隔离安装。测试未访问现有用户安装或模型账号。

| 产品 | 首装与升级后回读 | 权限与同版本结果 |
| --- | --- | --- |
| Copilot | 首轮 npm 安装后，探针拒绝了 `GitHub Copilot CLI 1.0.123.` 末尾的句号。修复共用探针后，复验通过 `1.0.123 → 1.0.124` | 拒绝同版升级、外部入口 ID 和缺少写授权的升级 |
| Cursor | 首轮发行查询返回 `Unsupported`，隔离归档直接读回两版 | 后续四个 Unix 目标的完整验收见文末 |
| Droid | 首轮通过 `1.30.0 → 1.31.0` | 拒绝同版升级、外部入口 ID 和缺少写授权的升级 |
| Kiro | 首轮首装回读 `3.10.0`，升级下载中断。单项复验通过 `3.10.0 → 3.10.1` | 保留外部符号链接目标，拒绝外部、其他产品及其他宿主 ID，拒绝无写授权和同版升级 |

Kiro 单项复验前，两次构建遇到其他任务进行中的共用 bundle 代码错误。相关改动稳定后实际运行并通过该用例。

## Unix 补验的 Kiro 制品

Darwin x64 使用首轮已校验的 universal 归档。GNU/Linux 按宿主架构选择官方 headless 归档，两个架构均提取同名成员 `kirocli/bin/kiro-cli`。已校验官方归档摘要与对应 ELF 成员摘要。两版 ARM64 成员实际依赖的最高 GLIBC 符号版本为 2.30，x64 为 2.34。[Kiro 官方发行索引](https://prod.download.cli.kiro.dev/stable/index.json)

| GNU/Linux 架构 | 版本 | 归档 SHA-256 | 成员 SHA-256 |
| --- | --- | --- | --- |
| ARM64 | 3.10.0 | `79881854417bf62a4641f0f30ac963beff3fe3b385a40105e81f15766c4fd9c9` | `e811dad459d1ea1d70b05c6f5c03599ef9242c826f6d9e940d6ffa30049eb43b` |
| ARM64 | 3.10.1 | `f936caa683160a894a7761297583a472bb905afacfd64796e7689d403d08ffee` | `7fc24b3886979717a44e7999035d682307abbc16b19112eb2a4da84de800a0ee` |
| x64 | 3.10.0 | `ab6a9c4deeff63c4f1c6a22ae57adc14fdceb6de0b36d5f868c7a31279354116` | `bdda7a9eedaf02bd618fdfc7d4c7a55d57224e46475a299f51adfac4b7b02528` |
| x64 | 3.10.1 | `697d949ddb516efdcfe16113f5b6d02a706d8ebb1141d4274c7b5676b979fc9b` | `a6ec9d859e035fab6b4fc52b663290519ffffc0e16fda676d903f352c4949fd5` |

## macOS x64 首轮补验

macOS 27.0 Apple Silicon 宿主使用 Rosetta 执行 Mach-O x86_64 测试程序。Node.js 24.22.3 x64 归档通过供应商 SHA-256 校验，npm 11.19.1，`process.arch` 报告 `x64`。下列两个过滤条件复用槽位 1，`CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均为 `/Users/xiangmin/worker/code/shiju/target/rust-slot-1`。

```sh
cargo test -j 1 -p app-uninstall --lib --target x86_64-apple-darwin native_cli_copilot_cursor_ -- --skip official_native_cli_copilot_cursor_
cargo test -j 1 -p app-uninstall --lib --target x86_64-apple-darwin official_native_cli_copilot_cursor_ -- --ignored --skip official_native_cli_copilot_cursor_cursor --test-threads=1
```

- 本地首轮退出 0，4 项通过。官方首轮退出 101，Droid 1 项通过，Copilot 和 Kiro 共 2 项失败。
- Droid 通过共用生命周期读取官方发行、首装 `1.30.0`、升级并读回 `1.31.0`。拒绝同版本、外部安装 ID 和无写授权请求。[x64 旧版原生依赖](https://registry.npmjs.org/@factory%2fcli-darwin-x64/1.30.0) · [x64 新版原生依赖](https://registry.npmjs.org/@factory%2fcli-darwin-x64/1.31.0)
- Copilot 在安装后验返回 `requested native CLI version was not installed`。另在临时目录使用相同的官方 `@github/copilot@1.0.123` 实装，确认 Mach-O x86_64，直接首轮版本回读耗时 17.56 秒，第二次为 0.32 秒。首轮共用 npm 后验时限为 5 秒。[x64 原生依赖](https://registry.npmjs.org/@github%2fcopilot-darwin-x64/1.0.123)
- Kiro 完成 `3.10.0` 写入后，共用状态探测未读到版本。单独执行已校验的 universal 制品 x64 切片，`3.10.0` 和 `3.10.1` 分别耗时 12.83 秒和 12.45 秒，均回读正确，超过首轮 2 秒状态探测时限。

切换到只读配方后复用槽位 1 重跑本地组，退出 0，4 项通过。两个只读用例确认实际发现入口，拒绝以官方版本发起安装或升级，并保留既有文件。

## Linux ARM64 补验

使用 Debian 12 原生 ARM64 容器，LinuxKit 7.0.14、glibc 2.36、Node.js 24.22.3 ARM64 与 npm 11.19.1，以普通用户和临时前缀运行。复用共享槽位 3，两个 Cargo 缓存变量均为 `/Users/xiangmin/worker/code/shiju/target/rust-slot-3`。构建使用已跟踪源码快照和本组配方，验收容器只读挂载测试程序。[Linux 双架构验收环境](../../../dev/acp/linux-acceptance-environment.md)

```sh
cargo test -j 1 -p app-uninstall --lib --locked --target aarch64-unknown-linux-gnu --no-run --message-format=json-render-diagnostics
"$test_bin" native_cli_copilot_cursor_ --skip official_native_cli_copilot_cursor_
"$test_bin" official_native_cli_copilot_cursor_ --ignored --skip official_native_cli_copilot_cursor_cursor --test-threads=1
```

构建退出 0，测试程序 SHA-256 为 `44c6204a98b2fe7dde873a2d82833e98d17ee74d1bd7f33a5ae033395ac19cda`。本地组 4 项通过，官方组 3 项通过，两组退出码均为 0。官方组用时 71.54 秒。Copilot `1.0.123 → 1.0.124`，Droid `1.30.0 → 1.31.0`，Kiro `3.10.0 → 3.10.1` 均完成隔离首装、升级、同一安装 ID 回读和拒绝同版更新。该轮跳过 Cursor 正式用例，整包复验见文末。[Copilot ARM64 发行](https://registry.npmjs.org/@github%2fcopilot-linux-arm64/1.0.124) · [Droid ARM64 发行](https://registry.npmjs.org/@factory%2fcli-linux-arm64/1.31.0)

## Linux x64 首轮补验

在 Ubuntu 22.04 x64 编译容器中使用 Rust 1.100.0 和共享槽位 1。两个 Cargo 缓存变量均为 `/Users/xiangmin/worker/code/shiju/target/rust-slot-1`。以普通用户在独立 Ubuntu 22.04 QEMU 系统客机执行，内核为 `5.15.0-203-generic`，glibc 2.35，Node.js 24.22.3 x64 与 npm 11.19.1。客机最初在 4 GiB 配置下被 Docker OOM 回收。结束编译后用原隔离磁盘和 1536 MiB 内存复起，客机成功跑完两组用例。[Linux 双架构验收环境](../../../dev/acp/linux-acceptance-environment.md)

```sh
cargo test -j 1 -p app-uninstall --lib --locked --target x86_64-unknown-linux-gnu --no-run --message-format=json-render-diagnostics
./app_uninstall native_cli_copilot_cursor_ --skip official_native_cli_copilot_cursor_ --test-threads=1
./app_uninstall official_native_cli_copilot_cursor_ --ignored --skip official_native_cli_copilot_cursor_cursor --test-threads=1
```

构建退出 0，主机与客机的测试程序 SHA-256 均为 `01e2f491bd31e605aafa64d69d5255f37fda10ab887bf06d080f63543ac13f06`。本地组退出 0，4 项通过。系统客机的正式组退出 101，Kiro 通过 `3.10.0 → 3.10.1` 的隔离首装、升级、版本回读与同版拒绝。Copilot 与 Droid 均在首次安装后验返回 `requested native CLI version was not installed`。

在 Ubuntu 22.04 x64 用户态容器中用只读挂载复用同一 ELF。容器报告 `x86_64`、LinuxKit `7.0.14-linuxkit`、glibc 2.35，Node 报告 `x64`。用普通用户在临时前缀执行，保持默认权限限制。复验使用槽位 2，两个 Cargo 缓存变量均为 `/Users/xiangmin/worker/code/shiju/target/rust-slot-2`。

```sh
"$test_bin" official_native_cli_copilot_cursor_ --ignored --skip official_native_cli_copilot_cursor_cursor --skip official_native_cli_copilot_cursor_kiro --test-threads=1
"$test_bin" official_native_cli_copilot_cursor_copilot --ignored --test-threads=1
```

- 两项用户态复验退出 101，1 项通过、1 项失败。Droid 完成 `1.30.0 → 1.31.0`，同版和外部 ID 请求均被拒绝。该 x64 受管证据来自用户态容器，系统客机的首装后验仍未通过。[x64 发行](https://registry.npmjs.org/@factory%2fcli-linux-x64/1.31.0)
- Copilot 在用户态容器首装 `1.0.123` 后已读回受管入口的版本，但外部符号链接入口的状态回读版本为空。单项复验再次失败，退出 101，0 项通过、1 项失败。独立诊断使用同版官方包，首次直接入口耗时 2.45 秒，随后两个外部入口探测耗时 0.97 秒和 0.98 秒，均退出 0。首轮状态探测时限为 2 秒。调整后的正式验收见文末。[x64 发行](https://registry.npmjs.org/@github%2fcopilot-linux-x64/1.0.123)

启用只读配方后，复用槽位 1 重新构建并在同一 x64 用户态容器运行本地组。新 ELF 的 SHA-256 为 `fa3fee400b78d6a25d82b9921b0148039a45126e0a0bdd0a697887739c20485e`。构建和本地组均退出 0，4 项通过。Copilot 用例验证发现、拒绝安装与升级以及保留既有入口。Droid 与 Kiro 的成功正式验收沿用上面的结果。


## Cursor 整包首装与升级

官方 Unix 安装器确认 `2026.12.10-bbb5732` 为新构建，选择此前已审的 `2026.12.10-878bda3` 作首装。同一天的两个构建按已审核的发行顺序比较。网关逐个平台使用固定归档地址，校验供应商公布的 SHA-256、启动文件 SHA-256 与完整文件树摘要。[Cursor 官方 Unix 安装脚本](https://cursor.com/install)

归档解包只允许发行目录内的普通文件和目录，拒绝绝对路径、父路径、重复条目、所有归档链接与设备文件。只保留普通文件的读取和执行需要，文件与目录均限制为所有者访问。在私有目录完成整树校验、原生版本探测及探测后复验，才原子切换受管入口。新入口复验失败会恢复旧链接。旧目录保留给已经启动、仍需要同版本组件的进程。

| 目标 | `878bda3` 官方归档 SHA-256 | `bbb5732` 官方归档 SHA-256 |
| --- | --- | --- |
| macOS ARM64 | `e0adaaa0b6b3779036f1350f0de76e4944fe7297b809581df3779ac418476bc9` | `cf50ffd75dd14682be97ccb03c7482c683afeab02b482fb9cee70cfb5602637f` |
| macOS x64 | `1c2b3f8b08ab66bc141a13cc4625592b20010f611ca7a0f6520e1d3f227da7f9` | `3a872d61bac269dac38c68c37ab735d2a496ceced73423b6407f690b3a6af95d` |
| Linux ARM64 | `7bbcc2c2a3841e71bcab95ea8f209a9ab2b6fd3d6058ec108205b2266eac4e21` | `867102a8c063f1dff9333c443eb7f04a4c3a446bae9a4f03227d63afa70395cc` |
| Linux x64 | `e825944a69de0fdc769255a6eecd45c59f803b079019113eb8c2384b9ea2fa5b` | `05cc4609d415b89d2ef087739d98c08c1cef8e01f96ffaf8ead766bab7794df5` |

### macOS ARM64

2026-12-11 的首轮基线使用 `native_cli_copilot_cursor_cursor` 筛选，退出 101，1 项失败，未注册 `cursor-agent`。实现后本地组退出 0，6 项通过，覆盖拒绝恶意路径和链接、坏制品留下旧入口、同日构建的升级顺序。官方用例退出 0，1 项通过，用时 50.93 秒。实际首装回读 `2026.12.10-878bda3`，升级同一安装 ID 后回读 `2026.12.10-bbb5732`。拒绝同版请求、无写授权、其他宿主或产品的安装 ID，以及外部入口覆盖。复用槽位 2，两个 Cargo 缓存变量均指向 `target/rust-slot-2` 的绝对路径。

```sh
cargo test --locked -j 1 -p app-uninstall --lib native_cli_copilot_cursor_ -- --skip official_native_cli_copilot_cursor_ --test-threads=1
cargo test --locked -j 1 -p app-uninstall --lib official_native_cli_copilot_cursor_cursor -- --ignored --nocapture --test-threads=1
```

同一槽位的 ARM64 测试程序另以 `native_cli_agents_binary_ --skip official_native_cli_agents_binary_ --test-threads=1` 回归既有归档等通道，5 项通过，退出 0。随后补充同一宿主、同一实际入口分别生成 Cursor 与 Droid 安装 ID 的断言，以正确的新版 Cursor 请求携带 Droid 安装 ID，预览拒绝。重跑本地组 6 项通过，退出 0。

### macOS x64

在 Apple Silicon 上通过 Rosetta 执行。两版官方归档先校验 SHA-256，再从隔离目录用 x64 入口运行 `--version`。旧版回读耗时 30.99 秒，新版耗时 15.52 秒。Cursor 在 x64 macOS 的状态探测和安装后验均使用 45 秒上限。[macOS x64 官方新版摘要](https://downloads.cursor.com/lab/2026.12.10-bbb5732/darwin/x64/agent-cli-package.tar.gz.sha256)

macOS 27.0，Node.js 24.22.3 报告 `x64`。槽位 3 的两个 Cargo 缓存变量均指向 `target/rust-slot-3` 的绝对路径。定向 6 项通过，退出 0。官方 1 项通过，退出 0，用时 78.06 秒。受管首装回读 `2026.12.10-878bda3`，同一安装 ID 升级后回读 `2026.12.10-bbb5732`。同版升级、跨宿主或跨产品 ID 和外部入口覆盖均被拒绝，撤去宿主写授权后安装及更新均不可用。

```sh
cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-apple-darwin native_cli_copilot_cursor_ -- --skip official_native_cli_copilot_cursor_ --test-threads=1
cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-apple-darwin official_native_cli_copilot_cursor_cursor -- --ignored --nocapture --test-threads=1
```

### Linux ARM64

复用 Debian 12 原生 ARM64 容器，以普通用户在临时前缀执行。LinuxKit 7.0.14、glibc 2.36，Node.js 24.22.3 报告 `arm64`。构建复用槽位 3，两个 Cargo 缓存变量均指向 `target/rust-slot-3` 的绝对路径。构建退出 0，测试程序 SHA-256 为 `868e3bfbd09a0b21d68b7f36ff0bd33dc45eb8466cc0b612ceaaaecd283b95ed`。本地 6 项与官方 1 项均通过，退出码均为 0。官方用例用时 24.39 秒，首装和升级回读 `2026.12.10-878bda3 → 2026.12.10-bbb5732`，安装 ID 不变，拒绝同版与越权请求并保留外部入口。[Linux ARM64 官方新版摘要](https://downloads.cursor.com/lab/2026.12.10-bbb5732/linux/arm64/agent-cli-package.tar.gz.sha256)

```sh
cargo test --locked -j 1 -p app-uninstall --lib --target aarch64-unknown-linux-gnu --no-run --message-format=json-render-diagnostics
"$test_bin" native_cli_copilot_cursor_ --skip official_native_cli_copilot_cursor_ --test-threads=1
"$test_bin" official_native_cli_copilot_cursor_cursor --ignored --nocapture --test-threads=1
```

### Linux x64

复用 Ubuntu 22.04 x64 编译容器和槽位 1，两个 Cargo 缓存变量均指向 `target/rust-slot-1` 的绝对路径。客机内核 `5.15.0-203-generic`、glibc 2.35，以普通用户在临时前缀运行，Node.js 24.22.3 报告 `x64`。首轮构建退出 0，主机和 Ubuntu 22.04 系统客机的测试程序 SHA-256 均为 `fc0580f05af691a12a9ba1538fcbc5c5910798da3ae400886cf24017b66f35ab`。本地 6 项通过，退出 0。正式首轮退出 101，1 项失败，首装版本探测返回 `ProbeFailed { reason: TimedOut }`。在同一客机独立核验两版归档摘要后，旧版、新版分别用 9.09 秒和 9.30 秒读回版本。Cursor 在 Linux x64 的状态探测和安装后验使用 20 秒上限。[Linux x64 官方新版摘要](https://downloads.cursor.com/lab/2026.12.10-bbb5732/linux/x64/agent-cli-package.tar.gz.sha256)

```sh
cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-unknown-linux-gnu --no-run --message-format=json-render-diagnostics
./app_uninstall native_cli_copilot_cursor_ --skip official_native_cli_copilot_cursor_ --test-threads=1
./app_uninstall official_native_cli_copilot_cursor_cursor --ignored --nocapture --test-threads=1
```

复验构建退出 0，主机与客机的 ELF SHA-256 均为 `1f36960f7628dc6a1ba7ec94fdebe4e2c951ae851df9ca2ac084924dd0897f2b`。定向 6 项和官方 1 项均通过，退出码均为 0。官方用例用时 228.06 秒，首装回读 `2026.12.10-878bda3`，同一安装 ID 升级后回读 `2026.12.10-bbb5732`，拒绝同版和跨宿主、跨产品的请求，保留外部入口。无写授权时安装及更新均不可用。

## Copilot 和 Kiro 的 x64 复验

两项 macOS x64 定向用例先在只读配方上复现 `can_install` 为假，0 项通过、2 项失败，退出 101。恢复 Copilot 官方 npm 配方和 Kiro 官方 universal 归档配方后，使用同一筛选，2 项通过，退出 0。Copilot 的状态探测、暂存后验和激活后验共用 x64 时限，macOS 为 30 秒，Linux 为 10 秒。Kiro 的 macOS x64 状态探测采用与安装后验一致的 20 秒上限。首次启动耗时见上文各平台首轮补验。

复核了 `@github/copilot` 的两版 x64 原生依赖。四份 npm 元数据均匹配目标 OS、CPU 和版本，`dist.integrity` 均为 SHA-512。安装使用官方 registry，启用可选依赖、关闭安装脚本。Kiro 使用上文记录的两版 macOS 归档及可执行成员摘要。[macOS 1.0.123](https://registry.npmjs.org/@github%2fcopilot-darwin-x64/1.0.123) · [macOS 1.0.124](https://registry.npmjs.org/@github%2fcopilot-darwin-x64/1.0.124) · [Linux 1.0.123](https://registry.npmjs.org/@github%2fcopilot-linux-x64/1.0.123) · [Linux 1.0.124](https://registry.npmjs.org/@github%2fcopilot-linux-x64/1.0.124)

### macOS x64

macOS 27.0 上通过 Rosetta 运行 x86_64 测试程序，Node.js 24.22.3 报告 `x64`。槽位 3 的 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均指向 `/Users/xiangmin/worker/code/shiju/target/rust-slot-3`。

```sh
cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-apple-darwin -- native_cli_copilot_cursor_copilot native_cli_copilot_cursor_kiro --skip official_native_cli_ --test-threads=1
cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-apple-darwin -- official_native_cli_copilot_cursor_copilot official_native_cli_copilot_cursor_kiro --ignored --nocapture --test-threads=1
```

官方组 2 项通过，退出 0，用时 201.84 秒。Copilot 从 `1.0.123` 升级至 `1.0.124`，外部符号链接读回旧版，外部安装 ID 被拒绝。Kiro 从 `3.10.0` 升级至 `3.10.1`，外部入口保持原样，其他宿主或产品的安装 ID 被拒绝。两款均完成首次安装与同一安装 ID 的升级回读，同版预览被拒绝，撤去写授权后更新不可用。

### Linux x64

复用 Ubuntu 22.04 x64 编译与运行容器，LinuxKit 7.0.14、glibc 2.35、Node.js 24.22.3 x64。以普通用户执行，使用只读 ELF、隔离 HOME 与临时前缀。槽位 1 的两个缓存变量均指向 `/Users/xiangmin/worker/code/shiju/target/rust-slot-1`。构建退出 0，ELF SHA-256 为 `627d515e2c868f32f4547791d804ee6cdbe7e3dca1d52ee9989da00ca1ed8506`。Copilot 定向 1 项通过，退出 0。

```sh
cargo test -j 1 -p app-uninstall --lib --locked --target x86_64-unknown-linux-gnu --no-run --message-format=json-render-diagnostics
/app_uninstall native_cli_copilot_cursor_copilot --skip official_native_cli_ --test-threads=1
/app_uninstall official_native_cli_copilot_cursor_copilot --ignored --nocapture --test-threads=1
```

官方用例用时 48.22 秒，1 项通过，退出 0。首装回读 `1.0.123`，外部符号链接也读到该版本。外部 ID 与受管 ID 不同，外部 ID 无权覆盖受管入口。使用原受管 ID 升级后读回 `1.0.124`。同版预览被拒绝，撤去写授权后更新不可用。此次通过的环境为 Ubuntu x64 用户态容器，系统客机沿用首轮失败记录。
