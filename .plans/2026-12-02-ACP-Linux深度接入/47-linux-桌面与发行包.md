# 任务 47｜验收 Linux 桌面和 DEB/RPM

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 3】　依赖：批次 2

状态：未开始

目的：确保发布候选具备 ACP 可执行文件，桌面设置与会话反映正式网关能力。

来源：`.github/workflows/build-platform.yml`、`scripts/bundle_linux.sh`、`scripts/package-release.sh` 和设置页

会话范围：打包入口、桌面 API 消费及已授权实机体验验收。

## 文件

- 独占 `scripts/bundle_linux.sh`、`scripts/tests/test_linux_bundle.py` 和必要的 `.github/workflows/build-platform.yml` Linux 资产接线。
- 桌面修改限定于 `crates/vw-desktop/src/app/message/settings/acp.rs`、`crates/vw-desktop/src/app/components/system_settings_acp.rs`、ACP 模型来源 UI 调用处和相邻测试。网关安装根因归任务 2。
- 新建 `docs/dev/acp/mcp-acceptance/linux/desktop-packages.md`。

## 步骤

1. 先复现打包脚本的 Linux 负例。当前 DEB/RPM 根安装了 `shi-ju`、`vw-webview`、`shiju` 和 `acp`，没有写入配套 `aionrs-acp`。核对构建输出和 RPM 文件清单，沿发行脚本补齐两架构资产与可执行权限。只用当前授权可取得的候选制品，保留真实依赖与升级行为。
2. 在两种架构的 DEB、RPM 原生环境内分别检查包元数据、ELF、依赖和权限。从已安装路径启动网关与 ACP，验证 Aionrs 发现和数字员工的同一安装路径。记录每个组合。
3. 用桌面系统设置依次验收安装说明、安装进度、取消与重装、已装发现与启用，随后发起流式会话。经正式网关回读客户端/原生模型、缺失制品和明确禁用态，验证首次发起后会话模型锁定。用已通过逐适配器实测的候选验证至少一条模型/挂载路径、一条仅支持原生的路径，以及一个拒绝路径。检查中文和英文、明暗主题及弹窗事件。保留网关负责能力探测的现有分层。

## 测试计划

- 先让现有打包用例要求配套入口，失败应来自包内文件缺失；前后运行 `python3 -m unittest discover -s scripts/tests -p test_linux_bundle.py`。若改 UI 行为，在相邻测试先复现并用 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-desktop --lib acp_linux_desktop_` 只测变更入口，桌面编译需符合授权。
- 导入现有发行流程 dist 候选后，从仓库根目录用其 `CARGO_TARGET_DIR` 执行 `for arch in x86_64 aarch64; do TARGET="${arch}-unknown-linux-gnu" PROFILE=dist OUT_DIR=target/acp-linux-packages bash scripts/bundle_linux.sh || exit; done`。包内容检查用 `for package in target/acp-linux-packages/*.deb; do dpkg-deb -c "$package" || exit; done` 和 `for package in target/acp-linux-packages/*.rpm; do rpm -qpl "$package" || exit; done`。
- 实机保留两架构四包的 SHA-256、安装和启动记录、Aionrs/数字员工证据，以及原生桌面回读。打包 fixture 只证明结构。缺候选包、实际桌面或授权时在本任务记录具体待验收组合。
