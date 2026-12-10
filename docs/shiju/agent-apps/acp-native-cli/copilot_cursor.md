# Copilot、Cursor、Droid、Kiro 原生 CLI 验收

2026-12-11 在 Darwin arm64 上使用 Node 24.22.3 验证。受管前缀与子进程 HOME 均在临时目录。原生入口仅以 `--version` 探测，使用网关复用的本机状态、预览和执行入口。ACP 启动追加参数来自现有注册。

## Copilot · `copilot`

- 官方 npm 发行 `@github/copilot` 的命令为 `copilot`，同版 `@github/copilot-darwin-arm64` 提供原生程序。ACP 另加 `--acp --stdio`。官方 npm 路径要求 Node 22 以上，包的许可证指向 `LICENSE.md`。本组选择 1.x 起的稳定版本。[安装与升级](https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli) · [旧版包元数据](https://registry.npmjs.org/@github%2fcopilot/1.0.123) · [新版包元数据](https://registry.npmjs.org/@github%2fcopilot/1.0.124)
- 验收版本为 `1.0.123 → 1.0.124`。registry 提供两版主包和 Darwin arm64 原生依赖的 SHA-512 完整性字段。共用 npm 执行器启用可选依赖，关闭生命周期脚本，检查包名、入口链接和实际运行版本。[旧版原生包](https://registry.npmjs.org/@github%2fcopilot-darwin-arm64/1.0.123) · [新版原生包](https://registry.npmjs.org/@github%2fcopilot-darwin-arm64/1.0.124)

## Cursor · `cursor`

- 官方 CLI 叫 Agent。Unix 安装器把 `agent` 和 `cursor-agent` 链接到同一个发行目录内的 `cursor-agent`。产品发现需要使用供应商专用入口 `cursor-agent`，以避开 Cursor 编辑器及其他程序的通用 `agent` 命令。[安装器](https://cursor.com/install) · [发行说明](https://prod.cursor.com/docs/release-notes) · [许可条款](https://cursor.com/terms-of-service)
- 两个 macOS arm64 官网归档在临时目录解包后用无凭据环境运行，输出分别为 `2026.11.11-b912975` 和 `2026.12.10-878bda3`。旧版 SHA-256 `2c60b58fb7d9a54c7cb9460f0cbb10d451d4af025d4451f252e5f1d956f8c66f` 与仓库已有发行审查记录一致。新版 SHA-256 `e0adaaa0b6b3779036f1350f0de76e4944fe7297b809581df3779ac418476bc9` 与供应商发布摘要一致。[旧版归档](https://downloads.cursor.com/lab/2026.11.11-b912975/darwin/arm64/agent-cli-package.tar.gz) · [新版摘要](https://downloads.cursor.com/lab/2026.12.10-878bda3/darwin/arm64/agent-cli-package.tar.gz.sha256)
- 官方入口依赖同目录的 Node、JavaScript 与工作进程。共用归档执行器当前提取单个文件，升级判断只接受稳定 SemVer。两次独立版本探针属于制品验证。共用入口的首装、升级、归属和权限验收仍待实现。定向用例覆盖 `cursor` 和 `agent` 不被归为该产品。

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

## 平台

| 产品 | 官方发行 | 本任务执行宿主 |
| --- | --- | --- |
| Copilot | macOS、Linux、Windows 的 npm 包含 arm64/x64 依赖 | Darwin arm64 |
| Cursor | macOS、Linux、Windows 有独立安装入口 | Darwin arm64 仅校验制品及版本 |
| Droid | macOS、Linux、Windows 的 npm 包含 arm64/x64 依赖及 x64 baseline | Darwin arm64 |
| Kiro | macOS universal、Linux arm64/x64、Windows x64 从官方索引确认 | Darwin arm64 |

Darwin x64、Linux 和 Windows 未执行宿主验收。本组只为经过独立验证的宿主声明配方。Windows 执行矩阵由任务 14 验收。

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
| Cursor | 共用发行查询返回 `Unsupported`，隔离归档直接读回两版 | 共用生命周期首装、升级与同版结果均未验收 |
| Droid | 首轮通过 `1.30.0 → 1.31.0` | 拒绝同版升级、外部入口 ID 和缺少写授权的升级 |
| Kiro | 首轮首装回读 `3.10.0`，升级下载中断。单项复验通过 `3.10.0 → 3.10.1` | 保留外部符号链接目标，拒绝外部、其他产品及其他宿主 ID，拒绝无写授权和同版升级 |

Kiro 单项复验前，两次构建遇到其他任务进行中的共用 bundle 代码错误。相关改动稳定后实际运行并通过该用例。
