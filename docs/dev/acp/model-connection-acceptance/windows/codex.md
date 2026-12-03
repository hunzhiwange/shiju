# Codex CLI Windows 模型连接记录

## 当前实施边界（2026-12-03）

双架构固定 Node、ACP 与完整引擎树已接入生产 Windows 安装器，安装合约为 `reviewed`；这只开放安装与静态发现，`cli_local=false`、`session_model=false` 继续保留原生验收门槛。此前“只有候选摘要、不能正式安装”的实施阻塞已消除。工作台 Windows 受管入口尚未开放，ChatGPT 本机授权仍由任务 6 独立验收。

| Rust host | Node ZIP SHA-256 | 引擎归档 SHA-256 | 固定文件／PE 映像 |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | `6c8d54f635feff4df76c2ca80f45332eb2ff57d25226edce36592e51a177ee33` | `53ebec84d5a380bbb654a796e695576a4dbd2c228ec9bc02982f2013f261969d` | 53／33 |
| `aarch64-pc-windows-msvc` | `00be129a09e8872cd52d3bb8bba12412c5733d2224123a482a2dca4a6fbf2586` | `1552083d87ed064880f652cadcdf472e1f3acfde2f6f2c73965a9d591c3b3217` | 53／33 |

适配器固定 `@agentclientprotocol/codex-acp@2.5.0`，引擎固定 `@openai/codex@0.165.0-win32-<arch>`，Node 固定 `22.22.3`。适配器归档 SHA-256 为 `9206b1543a9e997e7ffcf1be3d5dab60dc3d43b672f1de6dd30ff2a7ca1c280e`；npm 两类归档同时核对既有 SHA-512 integrity，Node ZIP 与官方 SHASUMS256 表逐项匹配。保留 Node LICENSE、适配器 LICENSE/README/package.json、整棵引擎和语音依赖的许可证与 NOTICE。Node 许可证允许依其条件再分发，完整许可证随运行时保留。[Node 校验表](https://nodejs.org/dist/v22.22.3/SHASUMS256.txt) · [Node LICENSE](https://raw.githubusercontent.com/nodejs/node/v22.22.3/LICENSE)

生产版本目录身份分别为 `2.5.0-win-6e915031be70`（x64）与 `2.5.0-win-c9ae2bb5550c`（ARM64），由固定文件闭包与补丁摘要派生，缩短 Windows 深目录中的路径。组合补丁 SHA-256 为 `991b5d7e137f1c0d12e5ffcd13ce20b92a41faebbcb585ddc5247c75a1036970`，最终 ACP 脚本 SHA-256 为 `b8de51f4fa1cfd9f23a921754cb79776f75c7c4c8ba8ad1d13b618c044d899ff`。补丁精确组合原 model-source 和 Windows-engine 补丁，并在修改后的脚本添加修改声明。

## 安装与启动

- 生产 `install.py` 从固定 HTTPS Node ZIP 提取 node.exe 与 LICENSE，再从两个固定 npm tgz 按 `archive_components.members` 提取精确文件；每份下载校验大小、归档 SHA-256，每个输入与补丁输出校验编入网关的逐文件 SHA-256。不开 shell、不运行 npm 或生命周期脚本、不从 PATH 查找 Node/npx。
- 补充归档入口拒绝重复选中成员、链接、缺文件、重复目标和路径穿越；Rust 合约同时拒绝目标别名与大小写目录冲突。正式发布前复用既有完整树、Node/引擎 PE 架构校验、私有暂存和原子 rename；重启发现重新校验相同身份。
- 正式发现返回固定 Node 的绝对路径和唯一绝对 JS 参数。Codex 模型驱动不再要求 Windows 空参数，而是校验该安装身份；只允许追加固定 `cli --shiju-model-source`，解释器注入和其他后缀仍拒绝。私有租约仅在安装身份正确且原始环境为空时复用现有 DACL `PrivateTempDir`，历史目录沿用既有 DACL/重解析点检查。
- 实际启动沿用 `acp-client` 的固定 Windows 入口、Node loader 环境清理和挂起后加入 Job 再恢复的链路。未新增退出后遗留进程的豁免，也未放宽模型来源或原生工具权限。
- 公共无制品拒绝解析阻塞已由 `20f8c0ed88` 消除。现有双架构 API key 选模拒绝和 ChatGPT 连接拒绝夹具仍适用，预期上游零推理请求。Windows ChatGPT 的 `cfg(test)` OAuth 例外不等于集成入口授权。

## 可复用本机制品

根目录：`/Users/xiangmin/Library/Caches/shiju/codex-windows-2.5.0/`。

- `inputs/`：两架构适配器 tgz、引擎 tgz、Node ZIP 和官方 `SHASUMS256.txt`。
- `runtime-x86_64/runtime/`、`runtime-aarch64/runtime/`：各 53 个固定文件，均已应用正式组合补丁、核对全部摘要及 33 个 PE 映像的目标架构。各自同级 `review.json` 保存版本、文件摘要、原生映像名单及 `native_execution=false`。
- `scripts/prepare_codex_windows.py --inputs <inputs绝对目录> --output <全新输出目录> --arch x86_64` 可重复制备；ARM64 使用 `--arch aarch64`。这是跨平台离线组装，不等于 Windows 安装或运行回执。制品没有加入 Git，也不含账号或凭据。

## 留待统一回归

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p "test_codex_windows_*.py"
py -3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib windows_codex_
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_codex_
py -3 scripts/verify_acp_windows.py --agent codex --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep --keep-private
# 在独立 PowerShell 中，将上一条 stderr 的本地证据目录填入下方变量
$codexEvidenceRoot = "<Private evidence directory>"
$env:VIBEWINDOW_CONFIG_DIR = Join-Path $codexEvidenceRoot "home/local/shiju"
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_codex_installed_profile_binds_private_history_and_exact_managed_suffix -- --ignored --exact --nocapture
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-acp --test codex_windows_runtime windows_codex_reviewed_bridge_initialize -- --ignored --exact --nocapture
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_codex -- --ignored --exact --nocapture
```

静态预期：Python 9 项；注册层过滤 4 项，模型驱动普通过滤预期执行 5 项、另有 1 项 ignored；原生私有租约、ACP 初始化和端到端过滤每架构各 1 项。原生私有租约用例验证真实安装身份、DACL 历史、固定后缀及令牌不落盘／argv；该测试不启动进程。原生初始化要求通过正式网关安装并处于同一独立运行时根，调用 `verify_windows_acp_installation` 后使用现有私有 DACL 目录与 Windows Job，断言 ACP initialize、版本及 Job 清空；不发送 prompt。安装探针现检查正式安装、完整树、Node/JS 精确发现和二次幂等，随后以 `codex_windows_model_native_acceptance_pending` 明确停在原生模型验收门槛，不声称 deep 成功。

本轮只执行可信下载、摘要校验、源码补丁应用、双架构离线制备、Python AST/JSON 语法和差异检查。未运行 Cargo、单元测试、Windows 原生进程、供应商账户或实机验收，实际测试数 0。

原生统一回归须分别留存冷装/重启发现/幂等/篡改拒绝、中文与空格 argv、DACL/重解析点、Job 后代退出；随后在获授权环境验证 Responses 两轮、工具 namespace 与同一调用 ID、终帧、续轮/恢复、取消和撤权。两种来源、ChatGPT、工作台各自取证，只有与原生证据一致的来源才能修改能力开关。当前主机没有 Windows 原生执行环境，且本轮授权明确将这些运行验证留待统一回归。
