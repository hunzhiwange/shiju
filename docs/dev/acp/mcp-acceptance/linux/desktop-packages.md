# Linux 桌面与 DEB/RPM 验收

打包入口要求同一 Cargo 目标与配置目录中的 `shi-ju`、`vw-webview`、`shiju`、`acp` 和 `aionrs-acp`。DEB 与 RPM 将五个入口装入 `/usr/bin`，权限为 `0755`。发布工作流复用 dist 桥接制品，缺少时使用同一目标和 dist 配置补建，并检查两种包的元数据与桥接入口权限。

桌面继续读取网关的安装状态和会话模型来源。当前能力读取失败时，聊天界面清除旧的能力与版本信息，保留已选模型来源。较早的响应由会话请求代数过滤。Aionrs 桥接、原生引擎和已授权数字员工路径分别验收。桥接随包交付不构成原生引擎、模型或挂载能力的验证证据。现有生产门控继续生效。

## 待回归矩阵

| 目标 | 包 | 待取证 |
| --- | --- | --- |
| Linux GNU x86_64 | DEB amd64 | SHA-256、元数据、ELF、库依赖、权限、安装和升级、已装网关与 ACP 启动 |
| Linux GNU x86_64 | RPM x86_64 | SHA-256、元数据、ELF、库依赖、权限、安装和升级、已装网关与 ACP 启动 |
| Linux GNU aarch64 | DEB arm64 | SHA-256、元数据、ELF、库依赖、权限、安装和升级、已装网关与 ACP 启动 |
| Linux GNU aarch64 | RPM aarch64 | SHA-256、元数据、ELF、库依赖、权限、安装和升级、已装网关与 ACP 启动 |

四组均待同版本发布候选和原生宿主取证。每组用安装后的 `/usr/bin/shiju`、`/usr/bin/acp` 和 `/usr/bin/aionrs-acp` 运行 [Aionrs](aionrs.md) 和 [数字员工](employee-acp.md) 的正式入口验收，记录实际执行路径。数字员工产品流式会话另需具备权限的测试账号和员工。Aionrs 原生会话还需匹配架构的上游引擎和安全边界证据。

两个架构均需原生桌面会话。在系统设置记录安装说明、进度、取消、重装、已装发现、启用和显式禁用。用经逐适配器实测的候选经正式网关分别回读一条客户端模型与挂载路径、一条仅支持原生模型的路径，以及缺制品或禁用后的拒绝。发起流式会话后核对来源和模型锁定，并检查中文、英文、明暗主题和弹窗事件隔离。网关的非 Windows 版本元数据目前仍可能将历史证据标为 Darwin arm64，验收应按实际制品和网关能力结果记录 Linux 平台证据。

## 回归入口

单测已编写，待统一执行。DEB 测试在有 `dpkg-deb` 的环境中解包并核对内容。RPM fixture 仅核对共用暂存内容及规格文件，原生包仍需实测。当前没有单测、原生包或桌面通过记录。

```bash
python3 -m unittest discover -s scripts/tests -p test_linux_bundle.py
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-desktop --lib acp_linux_desktop_
```

在各自的原生架构环境中，用对应 dist 候选目录作为 `CARGO_TARGET_DIR`。

```bash
TARGET="$(uname -m)-unknown-linux-gnu" PROFILE=dist OUT_DIR=target/acp-linux-packages bash scripts/bundle_linux.sh
for package in target/acp-linux-packages/*.deb; do
  sha256sum "$package"
  dpkg-deb -I "$package"
  dpkg-deb -c "$package"
done
for package in target/acp-linux-packages/*.rpm; do
  sha256sum "$package"
  rpm -qip "$package"
  rpm -qplv "$package"
  rpm -qpR "$package"
done
```
