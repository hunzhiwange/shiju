# 识矩数字员工原生 CLI

ACP 规范键为 `employee-acp`，原生应用为 `AppId::ShiJu`，员工入口为 `shiju employee-acp`。网关使用员工 ACP 启动器选定的绝对路径。状态探测读取 ShiJu 产品版本，并通过 `employee-acp --help` 检查入口。对旧版 CLI，探测在临时目录读取 `status` 的产品版本。探测清空进程环境，无需注入员工凭据。同名 PATH 条目不参与选择。

版本查询使用 ShiJu 稳定 GitHub 发行。按执行主机选择同名同架构的 CLI 归档，核对发行下载地址及 GitHub SHA-256。支持正式更新器的独立 CLI 可用授权宿主的绝对路径执行 `update` 查询新版本。更新时先退出相关 ShiJu 进程，再显式执行该 CLI 的 `update --apply`。更新器验证下载后替换 CLI，完成后从同一安装启动。重新进入管理面板时网关会重新探测宿主版本及员工入口。

网关通用生命周期会拒绝对 ShiJu CLI 的安装、更新与卸载。标准 Homebrew 安装显示官方 tap 的升级命令。系统软件包或桌面套件按原安装渠道更新，缺少 CLI 时从正式发行页安装。桌面套件的安装确认、退出与重启由现有桌面更新器处理。员工调用继续沿用现有回环、账号凭据注入、租户和会话绑定。[ShiJu 发行说明](../../../../release/README.md)

| 执行主机 | 官方 CLI 制品 | 安装和更新入口 |
| --- | --- | --- |
| macOS Apple Silicon、Intel | `shiju-{aarch64,x86_64}-apple-darwin.tar.gz` | CLI 安装器、Homebrew 或便携归档。桌面安装使用同架构 DMG 和应用内更新 |
| Linux ARM64、x64 | `shiju-{aarch64,x86_64}-unknown-linux-gnu.tar.gz` | CLI 安装器或便携归档。使用系统包安装的宿主由相应包管理器更新 |
| Windows ARM64、x64 | `shiju-{aarch64,x86_64}-pc-windows-msvc.zip` | PowerShell 安装器、便携 ZIP 或官方套件 MSI。退出应用后用原渠道覆盖安装 |

发行标签 `v0.9.1` 的六个 CLI 归档均已列在正式清单。Windows 实际安装、替换和重启由任务 14 的实机矩阵验证。任务 4 负责桌面更新入口和跨层联调。[ShiJu v0.9.1](https://github.com/hunzhiwange/shiju/releases/tag/v0.9.1)

## 隔离验证

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_employee_ -- --skip official_native_cli_employee_
SHIJU_EMPLOYEE_TEST_HOST=/absolute/path/to/older/shiju \
  python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_employee_ -- --ignored --nocapture
```

测试只把正式制品写入私有目录里的宿主副本。运行中的生产可执行文件和指向该文件的符号链接会被拒绝。测试用例在更新后从同一路径读取版本，重新核对员工入口可用性。

2026 年 12 月 11 日用 SHA-256 校验过的 v0.8.23 正式归档建立临时安装，随后下载并校验 v0.9.1。macOS ARM64 和 Rosetta 下的 macOS x64 均读回 `0.8.23 → 0.9.1`，员工入口可用。测试拒绝外部源文件、文件符号链接和目录符号链接。Intel 归档首次经 Rosetta 启动约用 26 秒，macOS x64 宿主的版本探测时限调整为 45 秒后通过正式升级。 [ShiJu v0.8.23](https://github.com/hunzhiwange/shiju/releases/tag/v0.8.23)

Linux ARM64 使用 Docker Desktop 的原生 ARM64 Debian 12 容器，glibc 2.36。Linux x64 使用 Ubuntu 22.04 QEMU 系统客机，运行 x86_64 内核 `5.15.0-203-generic`，glibc 2.35。两个环境均以普通用户执行测试，使用私有临时安装和已校验的正式归档。两组官方升级都读回 `0.8.23 → 0.9.1`，重新探测的员工入口可用，外部源文件和符号链接仍被拒绝。 [ACP Linux 双架构验收环境](../../../dev/acp/linux-acceptance-environment.md)

| 检查 | 共享槽位（两项 Cargo 缓存目录相同） | 结果 |
| --- | --- | --- |
| `app-uninstall` 的 `native_cli_employee_` | `target/rust-slot-5` | 退出码 0，2 项通过 |
| `app-uninstall` 的 `official_native_cli_employee_` | `target/rust-slot-5` | 退出码 0，1 项通过 |
| `app-self-update` 的 `shiju_cli_` | `target/rust-slot-2` | 退出码 0，1 项通过 |
| macOS x64，两个员工筛选加 `--target x86_64-apple-darwin` | `target/rust-slot-3` | 退出码 0，定向 2 项、正式升级 1 项通过 |
| Linux ARM64，两个员工筛选加 `--locked --target aarch64-unknown-linux-gnu` | `target/rust-slot-1` | 退出码 0，定向 2 项、正式升级 1 项通过 |
| Linux x64，ARM64 构建容器用 `--locked --target x86_64-unknown-linux-gnu --no-run` 生成测试程序，转入 x64 客机执行两个筛选 | `target/rust-slot-1` | 构建与客机退出码均为 0，定向 2 项、正式升级 1 项通过 |

Linux x64 客机使用构建出的 `app_uninstall` 测试程序执行 `native_cli_employee_ --skip official_native_cli_employee_`，再从客机的私有 v0.8.23 安装设置 `SHIJU_EMPLOYEE_TEST_HOST`，执行 `official_native_cli_employee_ --ignored --nocapture`。
