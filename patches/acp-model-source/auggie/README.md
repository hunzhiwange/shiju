# Auggie 0.37.1 会话模型绑定

补丁在固定版本原生 CLI 的 `chatStream` 与模型目录入口接入本机会话中继，保留其 ACP 协议、原生工具、权限和会话历史。不会替换为其它代理引擎。全局 npm 安装不变，安装器在独立受校验目录应用补丁。

`SHIJU_AUGGIE_MODEL_CONFIG` 仅传入私有配置文件路径；实际模型、回环端点与短期令牌由 Rust 会话拥有者写入，原始上游密钥不交给 CLI。模型目录只公布当前选定模型；请求不匹配时拒绝，不回退官方模型。该模式关闭远程代码索引，官方远程检索和服务接口没有被模拟为可用。原生文件工具可能在客户端回调外执行，因此桌面使用必须有当前完全访问授权。

支持文本、工作目录元数据、原生工具调用与结果、并行工具参数流、中文流和 OpenAI `reasoning_content` 的历史往返。图片、未知内容类型、未完成工具结果和不支持的终态明确拒绝；截断或错误流不会产生成功终态。当前证据范围为 macOS arm64。

验证：

```sh
node --test patches/acp-model-source/auggie/session-model.test.mjs
python3 scripts/acp_model_source_auggie_tests.py /absolute/path/to/reviewed/augment.mjs
```

安装输入归档完整性、原 bundle SHA-256 和补丁后文件 SHA-256 均由受管安装器检查；`patch.json` 是原 bundle 的证据边界，`contracts.json` 是发布产物的证据边界。

Linux 候选 `apply-linux.py` 只接受固定 v2 的入口/桥摘要及唯一补丁锚点，添加 linux-launch.mjs、linux-http.mjs、linux-mcp.mjs。模型桥与 MCP transport 均使用私有 Unix socket，不回退 TCP/DNS；MCP 只接受只读 model.json 中的当前宿主 HTTP 投影及独立 bearer，保留原调用 ID 到 `_meta.shijuCallId`。原生和 Darwin MCP 分支保留原实现。

通用启动器以已审 Ubuntu loader 和私有库加载 Node，再调用 `/app/package/linux-launch.mjs --acp`，模型/会话文件位于 `/run/shiju/config`，工作区 `/tmp/work`，技能 `/run/shiju/skills`，历史 `/tmp/home/history`，模型与 MCP 共用 `/run/shiju/relay.sock`。launcher 从当前宿主 tools/list 读取批准目录，按共享 `<tool>_<service>`/64 ASCII 字符规则生成唯一别名，仅为这些别名添加 ask-user 规则；不会将 bearer 放入参数。缺目录、撤权、冲突、其他源或格式错误均拒绝。

`linux-runtime.json` 固定 Node 24.22.3、Auggie 0.37.1 与上游 node-pty 1.2.0-beta.14 的双架构归档和入口/预编译摘要。`prepare-linux.py` 可从三个固定归档原子装配私有候选，校验唯一常规成员和 ELF 架构，不运行 Node/npm/vendor 安装脚本。示例：

```sh
python3 patches/acp-model-source/auggie/prepare-linux.py --arch x64 --auggie-archive auggie-0.37.1.tgz --node-archive node-v24.22.3-linux-x64.tar.xz --pty-archive node-pty-1.2.0-beta.14.tgz --output candidate-auggie-linux-x64
```

正式 Linux 合同已固定 Ubuntu 签名索引、递归 ABI 库闭包、N-API 全线程执行锁与双架构全部 37 个成员；安装与 Derived 会话工厂逐文件复核并绑定当前授权工作区。离线双架构装配已完成，真实 Linux 运行仍待统一回归。不能把静态摘要当作运行已通过。[当前缺口与统一回归命令](../../../docs/dev/acp/mcp-acceptance/linux/auggie.md)。本轮未运行任何测试或供应商进程。

## 历史审查记录

此前对 0.36.0 与 `1.2.0-prerelease.202611031510` 的调查未制作可应用补丁：0.36.0 没有 `--extension` 参数；1.x 的公开扩展工厂虽被调用，`registerProvider` 仍抛出 `Extension provider registration is not supported`。这些旧版本的探测证据保留在仓库 `docs/shiju/acp-model-source/evidence/auggie/`，不作为当前 0.37.1 补丁的支持证据。

旧版发行包的 `LICENSE.md` 对 CLI 自有代码包含 `The CLI must not be reverse-engineered, decompiled, or modified.` 条款；1.x 的第三方许可不能自动推定适用于 Auggie 自有实现。此处分发条件记录继续保留，不代表本项目授予上游许可。本轮实现依据用户明确提出的驱动修复请求，固定为独立安装产物；发布前仍需维护者核实对应版本的许可与分发条件。
