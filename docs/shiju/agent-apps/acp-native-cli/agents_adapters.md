# 独立适配器的原生 CLI 验收

执行主机为 macOS arm64，Node.js 24.22.3，npm 11.19.1。安装及升级验收使用网关共用的 `app-uninstall` 本地生命周期入口和临时前缀。版本查询访问供应商的 GitHub 发行或 npm 公共注册表。npm 包由固定包名与选定版本安装，启用 `--engine-strict`，禁用生命周期脚本。验收无需模型凭据。

| ACP 键 | 面板入口和发行 | 许可证 | 源 |
| --- | --- | --- | --- |
| `aionrs` | `aionrs`，GitHub 发行的预编译归档 | Apache-2.0 | [源码和 CLI 用法](https://github.com/iOfficeAI/aionrs/tree/v0.2.11) · [0.2.0](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.0) · [0.2.10](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.10) |
| `corust-agent` | `corust-agent-acp`，Corust 随发行提供的 ACP 可执行文件 | GPL-3.0-or-later | [发行仓库](https://github.com/rustingai/corust-agent-release) · [0.5.1](https://github.com/rustingai/corust-agent-release/releases/tag/v0.5.1) · [0.6.0](https://github.com/rustingai/corust-agent-release/releases/tag/v0.6.0) |
| `glm-acp-agent` | `glm-acp-agent`，上游维护者发布的独立 ACP CLI | Apache-2.0 | [上游项目](https://github.com/stefandevo/glm-acp-agent) · [npm 发行](https://www.npmjs.com/package/glm-acp-agent?activeTab=versions) |
| `deepagents` | `deepagents-acp`，LangChain 的 JavaScript ACP CLI | MIT | [LangChain ACP 文档](https://docs.langchain.com/oss/javascript/deepagents/acp) · [npm 发行](https://www.npmjs.com/package/deepagents-acp?activeTab=versions) |
| `dirac` | `dirac`，`dirac-cli` 提供普通命令及 `--acp` 模式 | Apache-2.0 | [Dirac CLI 文档](https://github.com/dirac-run/dirac/blob/master/cli/README.md) · [npm 发行](https://www.npmjs.com/package/dirac-cli?activeTab=versions) |

## 产品证据

- **AionRS**。官方 0.2.0 和 0.2.10 各含一个 `aionrs`，分别回读 `aionrs 0.2.0` 和 `aionrs 0.2.10`。核对了发行归档 SHA-256 和解包成员 SHA-256。该程序提供普通 CLI 和面向宿主的 `--json-stream`。ShiJu 使用独立的 `aionrs-acp` 将 JSON 流桥接为 ACP。上游 [0.2.11](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.11) 只有源码归档，当前制品配方的最高版本为 0.2.10。
- **Corust**。分别下载并校验 0.5.1 和 0.6.0 的 `agent-darwin-arm64.tar.gz`。两个原始文件名都是 `corust-agent-acp`，但其成员 SHA-256 分别以 `2ba88430` 和 `a2a644a8` 开头。无凭据的 `--version` 和 `--help` 均退出 0、stdout 为空。通过 stdin 发送单个 ACP `initialize` 时两版均报告 `corust-acp 0.1.0`。发行版本可以从已审查的二进制摘要区分。ShiJu 的 ACP 受管启动器会调用独立的原版二进制。当前面板仅发现实际入口，版本未解析。
- **GLM ACP Agent**。校验 1.18.0 和 1.19.0 npm 归档后分别用官方 npm 安装到独立临时前缀。两版原始入口执行 `--version` 均退出 0、stdout 为空，ACP `initialize` 分别回读 1.18.0 和 1.19.0。公开 CLI 是 ACP stdio 入口，Node.js 要求为 `^20.19.0 || ^22.13.0 || >=24`。当前面板仅发现实际入口，版本未解析。
- **DeepAgents ACP**。0.1.46 和 0.1.47 的 npm 归档均提供 `deepagents-acp` 入口，指向 `dist/cli.js`，原版实现支持 `--version`。两版依赖 JavaScript `deepagents` 1.17.2 和 1.17.3。Python 的终端产品属于独立发行。
- **Dirac**。0.6.5 和 0.6.6 的 npm 归档都将 `dirac` 指向 `dist/cli.mjs`，支持 Darwin、Linux 和 Windows 的 x64 与 arm64。两个发行的 Node.js 约束均为 `>=22.13.0 <25.0.0`。配方只使用原版 npm 入口，ACP 会话仍可使用仓库另行维护的补丁入口。

## 平台矩阵

| 产品 | macOS arm64 | macOS x64 | Linux x64 | Linux arm64 | Windows |
| --- | --- | --- | --- | --- | --- |
| AionRS | 已核对两个官方预编译版本 | 有官方预编译归档，当前只读 | 有官方预编译归档，当前只读 | 有官方预编译归档，当前只读 | 两个架构有官方归档，交任务 14 |
| Corust | 已探测两个原版二进制，当前只读 | 有官方归档，当前只读 | 有官方归档，当前只读 | 0.6.0 无官方归档，发现限已有本机入口 | x64 有官方归档，交任务 14 |
| GLM ACP Agent | 已隔离验证原版 ACP 握手，当前只读 | 依赖兼容 Node，当前只读 | 依赖兼容 Node，当前只读 | 依赖兼容 Node，当前只读 | 依赖兼容 Node，交任务 14 |
| DeepAgents ACP | npm 管理 | 当前只读 | 当前只读 | 当前只读 | 交任务 14 |
| Dirac | npm 管理 | 有正式 npm 支持，当前只读 | 有正式 npm 支持，当前只读 | 有正式 npm 支持，当前只读 | 两个架构有正式 npm 支持，交任务 14 |

macOS x64 与 Linux 两种架构缺少本任务的实机验收，因此未开放自动写入。

## 生命周期结果

| 产品 | 首次安装回读 | 升级回读 | 同版本请求 | 授权和外部路径 |
| --- | --- | --- | --- | --- |
| AionRS | 0.2.0 | 0.2.10，安装 ID 保持 | 拒绝 | 无写授权时关闭升级，隔离夹具验证外部路径保留及归档摘要不符时拒绝写入 |
| Corust | 未执行写入，预览拒绝缺少可验证回读的发行 | 无 | 未到达 | 只读入口夹具验证外部路径保留；两个官方归档已单独鉴别 |
| GLM ACP Agent | 官方 npm 独立安装及 ACP 握手读到 1.18.0，共用安装入口未到达 | 共用升级未到达，独立 1.19.0 安装及握手已验证 | 未到达 | 只读入口夹具验证外部路径保留 |
| DeepAgents ACP | 0.1.46 | 0.1.47，安装 ID 保持 | 拒绝 | 无写授权时关闭升级，外部入口可发现且其安装 ID 无法用于托管升级 |
| Dirac | 0.6.5 | 0.6.6，安装 ID 保持 | 拒绝 | 无写授权时关闭升级，外部入口可发现且其安装 ID 无法用于托管升级 |

使用槽位 4，`CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均为仓库根目录下的 `target/rust-slot-4`。基线测试有 5 项失败，均因规范键未投影入口。实现后 5 项通过，其中 Corust 和 GLM 用例只覆盖只读行为。npm 夹具另验证跨应用与执行主机 ID 拒绝、外部入口保留和包清单身份失配拒绝。真实联网组退出 101，共 3 项通过、2 项失败。Corust 在预览报 `requested release has no reviewed archive`，GLM 在查询报 `NoSuitableRelease`。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_adapters_ -- --skip official_native_cli_agents_adapters_
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_adapters_ -- --ignored --nocapture --test-threads=1
```

现有共用执行器要求安装前后的 `--version` 与发行版本一致。Corust 需从固定归档的可执行摘要确定发行版本，GLM 需以有界 ACP 握手验证发布版本。两者的共享探测接线完成后才能执行对应官方升级用例。
