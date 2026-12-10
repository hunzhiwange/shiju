# 编辑器厂商原生 CLI 验收

2026-12-11，Darwin arm64，macOS 27.0，Node.js 24.22.3，npm 11.19.1。生命周期读取和写入使用独立夹具目录，版本查询和下载访问厂商公开发行端点。验收只执行 `--version`，未使用厂商账号或模型。

| 规范键 | 原生入口 | 官方验收版本 | 渠道与许可依据 |
| --- | --- | --- | --- |
| `qoder` | `qoder` | `1.1.88` → `1.1.110` | npm `@qoder-ai/qodercli`。两个包同时声明 `qoder` 和 `qodercli`，当前安装指南使用 `qoder`。npm 制品包含 Apache-2.0 `LICENSE`。 [Qoder 安装及升级](https://docs.qoder.com/cli/installation) · [发行元数据](https://registry.npmjs.org/@qoder-ai%2fqodercli) |
| `qwen` | `qwen` | `0.26.7` → `0.29.8` | npm `@qwen-code/qwen-code`。两个 npm 发行及官方独立包均安装 `qwen`，`qwen-code` 是仓库 ACP 的兼容候选和独立包目录名。 [官方安装指南](https://github.com/QwenLM/qwen-code/blob/main/scripts/installation/INSTALLATION_GUIDE.md) · [Apache-2.0 许可](https://github.com/QwenLM/qwen-code/blob/main/LICENSE) · [发行元数据](https://registry.npmjs.org/@qwen-code%2fqwen-code) |
| `trae` | `traecli` | `0.220.0` → `0.221.0` | TRAE CLI 2.0 公共稳定频道。启动链接解析到同一发行目录下的 `traex`，该目录包含官方 `traex-code-mode-host`。服务使用受官方条款约束。 [官方快速入门](https://docs.trae.cn/cli_get-started-with-trae-cli-2) · [稳定频道清单](https://lf-cdn.trae.com.cn/obj/trae-com-cn/trae-cli/v2/public/stable/latest.json) · [用户协议](https://docs.trae.cn/ide_terms-of-service) |
| `codebuddy` | `codebuddy` | `2.179.3` → `2.191.0` | npm `@tencent-ai/codebuddy-code`。国内和国际使用同一包，登录方式决定区域。npm 元数据指向随包 README 的许可。 [官方安装](https://www.codebuddy.ai/docs/cli/quickstart) · [腾讯区域说明](https://developer.cloud.tencent.com/article/2566270) · [服务协议](https://www.codebuddy.ai/document/term) · [发行元数据](https://registry.npmjs.org/@tencent-ai%2fcodebuddy-code) |
| `iflow` | `iflow` | `0.5.18` → `0.5.19` | npm `@iflow-ai/iflow-cli`。npm 制品包含 Apache-2.0 `LICENSE`。原生配方直接声明入口，ACP 启动候选维持现有配置。 [iFlow 官方快速入门](https://platform.iflow.cn/cli/quickstart) · [发行元数据](https://registry.npmjs.org/@iflow-ai%2fiflow-cli) |

## 执行和归属

- 受管 npm 入口要求指定包名、版本、`bin` 声明、真实路径和探测回读一致。npm 生命周期钩子关闭，保留适用的可选依赖。Qoder 与 iFlow 的原始安装包包含 `postinstall`，本机两者的正式命令可以在关闭钩子的前缀回读版本。
- TRAE 使用固定 SHA-256 审查的 [官方 2.0 安装器](https://trae.cn/trae-cli/install_v2.sh)。新旧版本的 [固定旧版清单](https://lf-cdn.trae.com.cn/obj/trae-com-cn/trae-cli/v2/releases/0.220.0/manifest.json) 与 [固定新版清单](https://lf-cdn.trae.com.cn/obj/trae-com-cn/trae-cli/v2/releases/0.221.0/manifest.json) 均含 CLI 和助手制品摘要。每次先从公共稳定频道取得可用版本，在前缀内新建独立安装目录并核对版本，最后更新 `bin/traecli`。关闭供应商自动更新和 Homebrew 迁移。相同或更低版本在安装器下载前停止。当前生命周期按原位升级呈现该渠道，npm 配方通过发行接口提供选版。安装器摘要为 `8cfaa9f0ef2a04d0304d57d168f5a00c08e6066432e02a354e5db93f55c9edaf`。
- 测试通过原生状态、预览及执行入口核对受管 ID。外部同名入口走只读发现，跨产品或执行主机的 ID 无法取得写计划。TRAE 额外核对宿主环境、安装标记和 `traex` 的最终解析路径。
- 既有 ACP 验收另有固定及补丁制品。TRAE ACP 记录使用旧 1.0 `0.121.3`。Qoder、Qwen、CodeBuddy 和 iFlow 的 ACP 即使与旧版 npm 版本相同，也走各自的受管适配器入口。 [Qoder](../../../dev/acp/mcp-acceptance/qoder.md) · [Qwen](../../../dev/acp/mcp-acceptance/qwen.md) · [TRAE](../../../dev/acp/mcp-acceptance/trae.md) · [CodeBuddy](../../../dev/acp/mcp-acceptance/codebuddy.md) · [iFlow](../../../dev/acp/mcp-acceptance/iflow.md)

## 平台与测试证据

- 本地定向命令为 `python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_editor_ -- --skip official_native_cli_agents_editor_`。槽位 3 的 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 同为 `<仓库>/target/rust-slot-3`。基线退出 1，五项均因入口未登记失败。基线的槽位收尾另遇到沙箱禁止 `ps`，复跑使用获授权的进程核对。实现后的定向复跑退出 0，5 通过，0 失败。
- 正式发行命令为 `python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_editor_ -- --ignored`。槽位 4 的两个缓存路径均为 `<仓库>/target/rust-slot-4`。退出 0，5 通过，0 失败，耗时 211.81 秒。

| 规范键 | 首次安装及读回 | 升级及读回 | 同版本请求 |
| --- | --- | --- | --- |
| `qoder` | `1.1.88` | `1.1.110` | 拒绝 |
| `qwen` | `0.26.7` | `0.29.8` | 拒绝 |
| `trae` | `0.221.0` | 在另一空前缀先安装 `0.220.0`，升级至 `0.221.0` | 拒绝且入口链接未改变 |
| `codebuddy` | `2.179.3` | `2.191.0` | 拒绝 |
| `iflow` | `0.5.18` | `0.5.19` | 拒绝 |

## macOS x64 补验

Apple Silicon 主机通过 Rosetta 执行 `x86_64-apple-darwin` 测试二进制，使用校验过的官方 Node.js v24.22.3 x64 和 npm 11.19.1。槽位 3 的 `CARGO_TARGET_DIR` 与 `CARGO_BUILD_BUILD_DIR` 均为 `<仓库>/target/rust-slot-3`。

- 定向命令在原筛选上加 `--locked --target x86_64-apple-darwin`，退出 0，5 项通过。收窄 Qoder 宿主后，仅复跑 `native_cli_agents_editor_qoder`，确认仍拒绝安装，退出 0，1 项通过。
- 官方命令在原筛选上加 `--locked --target x86_64-apple-darwin` 及 `--nocapture`。首轮退出 101，Qwen `0.26.7 → 0.29.8`、CodeBuddy `2.179.3 → 2.191.0` 和 iFlow `0.5.18 → 0.5.19` 通过。Qoder 和 TRAE 首装失败。
- 已修复 TRAE。官方安装器在 Rosetta 下选择 Apple Silicon 制品，其 Python 子进程原先误走了不兼容的 Intel 路径。配方让安装器及系统辅助进程以供应商选择的主机架构运行。仅复跑 `official_native_cli_agents_editor_trae -- --ignored --nocapture`，退出 0，1 项通过，首次安装回读 `0.221.0`，旧版 `0.220.0` 升至 `0.221.0`，同版本请求被拒且入口保持原样。物理 Intel 上的 TRAE 制品仍待验证。
- Qoder npm 的两个入口在受管探测 PATH 下报 `spawnSync sysctl ENOENT`。在同一隔离副本临时提供 `/usr/sbin` 后，两个入口均回读 `1.1.88`。另校验并检查官方 x64 独立归档 `1.1.88` 和 `1.1.110`，两版都同样需要 PATH 中的 `sysctl`。共享执行器维持现有配置，macOS x64 当前未开放 Qoder 受管安装。 [Qoder 安装及升级](https://docs.qoder.com/cli/installation) · [1.1.88 固定清单](https://qoder-ide.oss-accelerate.aliyuncs.com/qodercli/channels/1.1.88/manifest.json) · [1.1.110 固定清单](https://qoder-ide.oss-accelerate.aliyuncs.com/qodercli/channels/1.1.110/manifest.json)

## Linux ARM64 补验

复用任务 12 的原生 Debian 12 构建及验收容器，LinuxKit `7.0.14-linuxkit`，GNU libc 2.36。以普通用户执行，Node.js 24.22.3，npm 11.19.1。聚焦筛选退出 0，5 项通过。官方筛选已观察到 CodeBuddy、iFlow、Qoder 和 Qwen 通过。运行句柄失效后，仅重跑未取回最终输出的 TRAE 用例。复跑退出 0，1 项通过，首次安装回读 `0.221.0`，旧版 `0.220.0` 升至 `0.221.0`，同版本请求被拒。五项官方用例的逐产品版本见上表。[ACP Linux 双架构验收环境](../../../dev/acp/linux-acceptance-environment.md)

## Linux x64 补验

Ubuntu 22.04.5 QEMU 客机验证了 x86_64 内核 `5.15.0-203-generic`、GNU libc 2.35 和普通用户 Node.js 24.22.3、npm 11.19.1。客机数次因 Docker OOM 以 137 退出，最近一次在下载 TRAE `0.221.0` 时退出。随后在 Ubuntu 22.04 x64 用户态容器执行真实 x86_64 ELF，LinuxKit `7.0.14-linuxkit`，GNU libc 2.35，普通用户和相同 Node.js/npm。QEMU 客机的完整验证仍待补。

- 用户态容器的聚焦筛选退出 0，5 项通过。首轮官方筛选退出 101，3 项通过，2 项失败。Qwen `0.26.7 → 0.29.8`、CodeBuddy `2.179.3 → 2.191.0`、TRAE `0.220.0 → 0.221.0` 均通过。TRAE 首装读回 `0.221.0`，同版本请求被拒且入口未改变。
- Qoder `1.1.88` 首装后验报版本未安装。相同 npm 包在私有前缀直接探测能读回 `1.1.88`，两次耗时 4.40、4.43 秒，超过共享状态探测的 2 秒。核对 SHA-256 后，独立发行 `1.1.109`、`1.1.110` 可在 1.79、1.56 秒读回，GNU tar 要求精确成员名 `./qodercli`。该路径不符合现有共享制品提取器允许的成员格式。 [1.1.109 固定清单](https://qoder-ide.oss-accelerate.aliyuncs.com/qodercli/channels/1.1.109/manifest.json) · [1.1.110 固定清单](https://qoder-ide.oss-accelerate.aliyuncs.com/qodercli/channels/1.1.110/manifest.json)
- iFlow `0.5.18` 首装后状态无法读回版本。相同 npm 包直接探测读回 `0.5.18`，两次耗时 2.89、2.97 秒。Linux x64 暂不开放 Qoder 和 iFlow 的受管安装升级。共享探测与归档提取维持现有行为。关闭这两款产品的 x64 写入后，在同一容器只复跑对应聚焦用例，退出 0，2 项通过。

两套 Linux 测试程序使用 `cargo test --locked -j 1 -p app-uninstall --lib --target <aarch64-unknown-linux-gnu|x86_64-unknown-linux-gnu> --no-run` 串行构建。槽位 1 当时用于前序客机验收，两次编译使用槽位 2，`CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均为 `<仓库>/target/rust-slot-2`。执行 ELF 时使用 `native_cli_agents_editor_ --skip official_native_cli_agents_editor_` 和 `official_native_cli_agents_editor_ --ignored --test-threads=1 --nocapture`。

Windows 原生入口与写入由任务 14 补平台矩阵。
