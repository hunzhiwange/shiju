# Pi GNU Linux 模型候选

`pi-0.0.22-linux-model-only-v2` 是待原生回归的实现候选。正式安装与发现仍为 `Profile::Local`，生产 `session_model`、Skill、MCP 和受限原生工具能力继续拒绝。组装成功、摘要相同均不作为原生运行或权限验收。

本候选复用正式 `pi-acp@0.0.22` 的 ACP/会话实现，将它的唯一 RPC `spawn` 替换为带独立 stdin/stdout/stderr 的 Node Worker。Worker 运行正式 `@mariozechner/pi-coding-agent@0.73.1` 的 RPC CLI，没有重写推理循环或工具实现。Pi 的三个内部包同样固定为 0.73.1。锁文件固定全部非可选传递依赖的 npm 归档、版本和 SHA-512；不执行生命周期脚本，不安装可选剪贴板原生模块。对已核验入口施加精确文本变换，不使用 Darwin 构建摘要。

宿主入口为 `acp_host_io::pi_linux::spawn_candidate`，输入是本架构运行树、宿主请求中继的固定 IPv4 loopback 地址、所选模型及短期中继 bearer。它先核对编译内固定的完整文件清单摘要和目标，再把每个文件按摘要复制进新的私有树。只挂载该副本、空工作区、私有状态和配置；额外的源文件不进入沙箱。模型 bridge 的 Unix listener 由同一候选对象持有，取消时关闭子进程和活动上游流，丢弃时回收暂存树。

沙箱使用现有 `RestrictedStdioPaths`：无宿主工作区、无宿主 HOME、无 TCP/DNS，包和共享库只读。固定 loader/Node 启动后立即调用已有 N-API exec-lock，要求继承 `no_new_privs`/seccomp，并 TSYNC 拒绝后续 exec；Worker 在加载引擎前再次同步。只挂载新 PID 命名空间的 procfs；线程可创建，进程不可创建。令牌只在私有配置和私有模型状态中使用，不是供应商凭据。

Worker 强制 `--no-tools --no-skills --no-extensions --no-prompt-templates`。ACP 新建和恢复仅接受 `/tmp/work` 与空 MCP 选集，不公开图片和登录能力。每个模型请求须匹配固定 Chat 路径、模型、bearer、流式模式且零工具，才经 AF_UNIX 转发；无重定向和 TCP 回退。当前候选只实现同进程多轮与进程存续期间的私有恢复，不承诺跨候选实例恢复或宿主文件读写，也不替代既有全访问授权。

## 可复现组装

```sh
python3 patches/acp-model-source/pi/prepare_linux.py --arch x64 --output target/acp-pi-linux-candidate/x64 --cache /private/tmp/shiju-pi-linux-cache
python3 patches/acp-model-source/pi/prepare_linux.py --arch arm64 --output target/acp-pi-linux-candidate/arm64 --cache /private/tmp/shiju-pi-linux-cache
```

输出路径必须不存在。每棵树包含 `package`、`libraries` 和 `managed-files.json`。后者是全部包、原生 Node、exec-lock 和 loader/库的 SHA-256 与可执行位映射，其聚合摘要由 `linux-runtime.json` 固定。`--authoring` 只供生成待审清单，不更改运行时信任，不修改仓库 pin，不启用能力。

共用原生输入来自 `../auggie/guard-artifacts.json` 对应的 `native/{x64,arm64}/exec-lock.node`，库闭包复用 `../auggie/ubuntu-closure.py`、`ubuntu-closure.json` 和 `ubuntu-closure-key.asc`。Pi 清单固定这些共享输入的摘要，库准备核验 Ubuntu 归档签名、Packages、deb 及 ELF ABI；这些共享文件须随对应任务的交付保留。Pi 没有接管或改写这些文件。运行候选只依赖已组装运行树和编译内摘要，不依赖现场 npm、Python、共享准备脚本或系统 Node。

## 本轮制品结果

2026-12-03 在 macOS 主机做非执行式组装；两个架构均再次在非 authoring 模式组装并命中固定摘要，四次命令退出码均为 0。未启动任何 Linux ELF、供应商 ACP/Pi、沙箱或真实账户。

| 目标 | 文件数 | `managed-files.json` SHA-256 |
| --- | --- | --- |
| x86_64 GNU | 20109 | `46636508573e758ed62fb0ab9310625ff6e36adbb98e0aa5307e1a5694b83ccf` |
| aarch64 GNU | 20109 | `164c2852cbb663201f34e10d4c6b7f682576ccfcd574acd85167602efab688a0` |

制备阶段曾以退出码 1 拒绝本机 npm 镜像来源、`@types` 非 package 归档根及 agent-base 的规范路径重复项。现已固定官方 npm 来源，安全支持单一归档根与逐字节相同的重复文件，路径逃逸、链接和冲突重复仍拒绝；之后上述四次制备成功。

工作区制品位于 `target/acp-pi-linux-candidate/{x64,arm64}`，再次组装副本位于对应 `*-reassembled` 目录；下载缓存只存公开固定归档。构建后完整清单已生成，不再是缺失实施输入。实际代码执行、安全隔离、会话与账户成功均未验证。

## 统一回归入口

在对应 GNU 原生架构先核对 `rustc -vV`，再运行下列入口。所有命令本轮均未执行，实际运行测试数为 0。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-host-io --lib pi_linux_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-host-io --lib pi_linux::tests::pi_linux_candidate_native_two_turns_and_cleanup -- --ignored --exact
PYTHONPATH=scripts python3 -m unittest discover -s scripts/tests -p test_pi_linux_candidate.py
node --test patches/acp-model-source/pi/linux-candidate.test.mjs
```

第一个入口预期 4 项纯 Rust 测试通过、1 项原生测试 ignored；第二个命令需设置 `SHIJU_PI_LINUX_CANDIDATE_ROOT` 为本架构制品的绝对路径，预期精确运行 1 项。原生测试使用真实 ACP/Pi 与临时 HTTP 模型端：两轮检查历史回复、第三轮持有上游流后取消候选并核对断连，最后检查临时目录清理。Python 和 JS 分别预期 5 项、Linux 上 3 项（macOS 上 Worker 参数用例跳过）。另需逐架构运行已有隔离拒绝探针，证实文件、网络、exec/子进程边界和运行中撤权。

原生结果通过后，由共享模型/启动任务消费候选，再接正式网关发现、选模、连接修订与授权生命周期，补原生回执后才提升生产能力。原生 `read` 工具同 ID 回放、外部工具审批、Skill/MCP、跨进程持久恢复和真实账户仍单独门控，不计为该无工具候选的成功。
