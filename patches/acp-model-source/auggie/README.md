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

Linux 候选另在私有包中执行 `apply-linux.py`：先核验 v2 的入口和桥摘要及唯一锚点，再将 MCP 原调用 ID 写到共享审批字段 `_meta.shijuCallId`，并将模型请求转入 `linux-http.mjs`。该传输只接受受限 Linux 启动和 `SHIJU_AUGGIE_RELAY_SOCKET` 指定的同用户私有 Unix socket，只请求 `/v1/chat/completions`，不使用 TCP、DNS 或跟随重定向，并传递取消信号及流式响应。共享桥和 Darwin 合同不变。该候选不进入正式安装：仍缺双架构完整制品、共享沙箱和严格审批接线。宿主须将 socket 挂载到隔离环境并提供环境白名单与生命周期管理；仅复制候选文件不能启用生产能力。

候选包还包含 `linux-launch.mjs`：通用受限启动器以受审 Node ELF 为入口，参数固定为 `/app/package/linux-launch.mjs --acp`。调用方必须提供互不重叠的 staged workspace、state、config、package 和 skills（空选集也提供空目录），以及 Node 所需已审 libraries 与 model_socket；目录对应公共 `RestrictedStdioPaths` 固定路径。启动器从 `/run/shiju/config/model.json` 读模型绑定，供应商会话文件为同目录 `session.json`，历史保存在私有 `/tmp/home/history`，套接字固定为 `/run/shiju/relay.sock`。不将宿主路径或令牌放入参数和环境。额外参数和非空 MCP 工具选择在此候选中拒绝；严格审批及 MCP 传输接通前不支持 MCP。通用启动接口的存在不能证明 Node 全部动态依赖或供应商 RPC 在隔离环境中已兼容。

候选单元验证留待统一回归（本轮未运行）：`node --test patches/acp-model-source/auggie/linux-http.test.mjs patches/acp-model-source/auggie/linux-launch.test.mjs`（须 Linux，其他平台跳过）和 `python3 -m unittest discover -s scripts/tests -p test_auggie_linux_acceptance.py`。

## 历史审查记录

此前对 0.36.0 与 `1.2.0-prerelease.202611031510` 的调查未制作可应用补丁：0.36.0 没有 `--extension` 参数；1.x 的公开扩展工厂虽被调用，`registerProvider` 仍抛出 `Extension provider registration is not supported`。这些旧版本的探测证据保留在仓库 `docs/shiju/acp-model-source/evidence/auggie/`，不作为当前 0.37.1 补丁的支持证据。

旧版发行包的 `LICENSE.md` 对 CLI 自有代码包含 `The CLI must not be reverse-engineered, decompiled, or modified.` 条款；1.x 的第三方许可不能自动推定适用于 Auggie 自有实现。此处分发条件记录继续保留，不代表本项目授予上游许可。本轮实现依据用户明确提出的驱动修复请求，固定为独立安装产物；发布前仍需维护者核实对应版本的许可与分发条件。
