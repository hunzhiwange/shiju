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

- 当前启用 macOS arm64。厂商也提供 macOS x64、Linux x64/arm64 和 Windows 发行，受管生命周期仍待在相应宿主分别验收。本机通过 Rosetta 可运行 x64 进程，尚无 macOS x64 测试宿主。已检查本机 Linux arm64 和 amd64 验收镜像，默认非 root 环境可用 Node.js 和 npm，缺少可直接使用的 Cargo/Rust 工具链。该预检未验证 Linux 生命周期。Windows 原生入口与写入由任务 14 补平台矩阵。
