# 本地引擎终端验收

验证日期为 2026-12-11。物理宿主为 macOS 27.0 (26A428) arm64，Intel 目标通过 Rosetta 执行。测试使用管理员授权的临时前缀，调用共用宿主生命周期的发现、发行查询、预览和执行入口。Nova 验收使用对应架构的 Node.js 24.22.3 和 npm 11.19.1。

## Harn

- 规范键和终端入口均为 `harn`。配方固定到 GitHub 正式发行 0.10.202 和 0.10.204，分别校验归档和原生可执行文件的 SHA-256。发现从已授权 PATH 读取实际 `harn` 文件并调用 `--version`。ACP 启动器、其补丁 worker 和同名套接字均在版本探测前排除。 [旧版](https://github.com/burin-labs/harn/releases/tag/v0.10.202) · [新版](https://github.com/burin-labs/harn/releases/tag/v0.10.204) · [ACP 证据](../../../dev/acp/mcp-acceptance/harn.md)
- 官方支持用户级发行安装、固定发行以及升级。发行按 MIT 或 Apache 2.0 提供。每个受管发行目录保留归档内的两份许可证和第三方声明。升级预检实际入口、私有发行目录、版本和二进制摘要，原子切换 `bin/harn` 后重新探测。 [安装说明](https://harnlang.com/getting-started.html) · [平台说明](https://harnlang.com/platform-support.html) · [仓库许可](https://github.com/burin-labs/harn#license)
- Apple Silicon 和 Rosetta 正式发行验收均通过。首装回读 `0.10.202`，升级同一宿主安装 ID 后回读 `0.10.204`。同版请求在执行前拒绝，最新受审发行关闭升级动作。隔离用例验证了错误归档、错误宿主与外部入口 ID 的拒绝行为。受管升级后外部副本仍回读旧版。

## Compass Nova

- 规范键为 `nova`，官方 npm 包为 `@compass-ai/nova`，原生入口为 `scripts/bin-wrapper.mjs`，Node.js 最低版本为 22.13.0。npm 使用正式 registry 和固定版本，启用引擎约束、包含可选依赖并禁用安装脚本。npm 发行附供应商专有许可。 [Nova 官方安装](https://www.compassap.ai/nova) · [npm 说明与许可](https://www.npmjs.com/package/@compass-ai/nova)
- 发现先将 `nova` 解析到对应 npm 包，再核对 manifest 的包名和 bin 映射。OpenStack 等同名命令以及含 ShiJu 会话桥文件的 ACP 快照在版本探测前排除。更新同时核对当前宿主的安装 ID、受管前缀和包内实际路径。 [ACP 证据](../../../dev/acp/mcp-acceptance/nova.md)
- 版本 `1.1.66` 和 `1.1.70` 的官方归档分别通过 npm 元数据的 SHA-512 完整性校验。Apple Silicon 和 Rosetta 正式发行验收从查询中取得两版，首装回读 `1.1.66`，同一安装 ID 升级到 `1.1.70`，激活后保留实际启动器和包内 `semver` 依赖。同版更新、失去写授权和外部入口 ID 均拒绝，隔离用例确认同名系统入口内容不变。 [1.1.66 发行](https://www.npmjs.com/package/@compass-ai/nova/v/1.1.66) · [1.1.70 发行](https://www.npmjs.com/package/@compass-ai/nova/v/1.1.70)

## 平台

| 宿主 | Harn | Compass Nova |
| --- | --- | --- |
| macOS arm64 | 固定发行，首装、升级和版本回读通过 | npm 选版，首装、升级和版本回读通过 |
| macOS x86_64 | 固定发行，首装、升级和版本回读通过 | npm 选版，首装、升级和版本回读通过 |
| Linux x86_64 | 两个官方 glibc 归档与发布摘要一致。临时目录执行官方终端，分别读回 `harn 0.10.202` 和 `harn 0.10.204`。共用生命周期目前开放只读发现 | 使用 Node 22.23.2、npm 10.9.8 和临时 npm 前缀按官方方式安装及升级，依次回读 `1.1.66` 和 `1.1.70`。共用生命周期目前开放只读发现 |
| Linux arm64 | 官方提供 glibc 发行，共用生命周期目前开放只读发现 | 官方终端支持此架构，共用生命周期目前开放只读发现 |
| Windows x86_64 / arm64 | 官方预构建包为 x86_64，厂商说明 ARM 可源码构建或使用仿真 | 所列官方版本的 Windows 平台包为 x86_64 |

Linux x86_64 验收容器缺少 `cargo` 和 `rustc`，Linux arm64 未找到可用的验收宿主。两种架构均待补共用生命周期验证。Windows 执行和实机矩阵由任务 14 处理。

## 定向验证

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_experimental_ -- --skip official_native_cli_agents_experimental_
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_experimental_ -- --ignored
```

- 基线槽位 4，两个本地用例均因缺少原生入口失败。Cargo 退出 101，沙箱阻止槽位脚本的进程退出检查，脚本退出 1。
- Apple Silicon 槽位 2，本地和正式发行两组分别退出 0，均为 2 通过、0 失败。官方 GitHub 和 npm 网络访问成功。
- Intel 槽位 3，在相同测试目标加 `--target x86_64-apple-darwin`。本地组退出 0，2 通过、0 失败。首次官方组退出 101，Nova 通过，Harn 新版首次启动超过 5 秒时限。用 20 秒时限单独重跑 Harn 仍超时。单独运行同一官方二进制时，Rosetta 冷启动为 20.08 秒，随后启动为 0.04 秒，均回读 `harn 0.10.204`。
- Harn 的 Intel 发现和写后探测改用 45 秒时限。在槽位 3 按 `native_cli_agents_experimental_harn` 和 `official_native_cli_agents_experimental_harn` 分别重跑本地和官方用例，两组均退出 0，各 1 通过、0 失败。
- 所有测试的 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 指向工作区对应槽位的绝对路径。
