# MiMo Code · macOS 绑定模型连接

2026-12-03 接续静态核对，任务状态为待回归。正式驱动、双架构夹具、Intel 来源能力单元用例和隔离布局合同均已编写；未发现剩余实施缺口。绑定连接的红灯、绿灯、两种架构的本机验收及真实账户请求均待执行。

2026-12-07 在 Darwin ARM64 开发网关完成真实 OpenAI 订阅编辑器复验。绑定选模和流式工具回放通过定向测试。两次实际写入由宿主完成，原生重复写入仍被 Seatbelt 拒绝。原生平台夹具留待独立回归。 [订阅回执](../../ACP验收.md#mimo-code-回执openai-订阅)

| Rust host | 制品与门控 | 绑定连接回执 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 MiMo Code 0.1.17，修订 `mimo-code-0.1.17-model-source-v1`，仓库安装合约固定 Darwin arm64 Bun。固定源码、补丁和 Bun 已按生产安装器重建；收据绑定来源、工具链、锁文件及实际二进制摘要。 | 已制备私有输入并接入来源校验。绑定连接原生回归待执行，组装成功不代表模型连接通过。 |
| `x86_64-apple-darwin` | 生产能力表在发现受审制品前就以架构为条件拒绝 `session_model`。`cli_local` 仍有独立能力。 | 已写无制品网关夹具。API key 和 ChatGPT 均预期在选模阶段返回平台拒绝，上游零推理请求。待回归。 |

受管驱动核验 `acp` 启动参数和构建收据，以隔离配置将 `@ai-sdk/openai-compatible` 指向私有回环 `/v1`。实际客户端端点为 `/v1/chat/completions`，只传会话中继令牌。原生技能与选集沿用既有策略，`cli_local` 使用主机自己的配置。

正向夹具使用合成授权的 API key 和 Chat 上游。它要求同一会话内完成两轮，回放 `read` 的助手调用 ID 和对应工具 ID，确认取消关闭上游流，并在撤权后拒绝续轮且零新增推理请求。macOS ARM64 的 ChatGPT 对照使用 GPT-6.1 Sol，预期通过绑定选模。仅在官方 OpenAI Token Sharing 端点上启用 Chat → Responses 转换，并沿用连接与部署身份校验。

Intel 夹具通过 `PUT /session/{id}/acp-model-source` 提交两个已选连接。生产选模在解析模型、选择协议和准备启动前执行 `validate_source_capability`，将 `UnsupportedCli` 映射为公开错误。两例均由公共验收入口断言 HTTP 拒绝和零推理请求。另有 Intel 专用单元用例覆盖同一能力校验。

任务 136 的 `18026bb05c` 将网关 HOME 与聊天工作区设为暂存根下的两个同级目录。受审可执行文件、配置和私有启动临时目录均位于 HOME，满足 MiMo 驱动的路径重叠检查。共有夹具合同覆盖工作目录和关键环境变量。 [MiMo 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code.rs) · [共有夹具](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

本轮已解决制品前置缺口。用 [制备脚本](../../../../../patches/acp-model-source/mimo-code/build-macos-reviewed.py) 调用原生产安装器，在仓库外以空 HOME 下载并核验固定源码、补丁和 Bun，再按锁文件安装依赖、组装 Darwin arm64 CLI。退出码 0；上游构建内置的 `--version` 步骤返回 0.1.17，未启动 ACP 或请求模型。

- 固定源码提交 `3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564`，归档 SHA-256 `b09c0045b7bac40c4f25e4d714e925d7e01908129f88d3a31e6c17588cad2eac`。
- 原 `stdio-only.patch` SHA-256 `1d39b67e136a8bda3f5c4a87ece1a87b66a1988f1c0ed6e135dfba4e76e638ae`；Bun 1.3.14 固定归档 SHA-256 `603d327a393c32fec5d9e7165c5f57afc28f1c84ef85593448870ccc41bda636`。
- 锁文件 SHA-256 `5d28aa8cb809436d83dfa503d3dd48ca299b835a23d2e91adf255c87136baa18`；新二进制 SHA-256 `499ce942e973c263c869953fb7fdc8fb6752aec29c670a78d9193adbd6c071b1`。
- 可用无凭据输入根为 `$HOME/.cache/shiju-acp-bound/task13-mimo-code-macos-20261203`，内含 `config/acp-runtime/mimo-code-0.1.17-model-source-v1/mimo` 与同目录 `build-receipt.json`。该根只保留制品和组装记录，不含构建依赖或账户配置。原始下载和构建树保留在 `/private/tmp/shiju-mimo-code-macos-task13-20261203`。

夹具的制品信任根固定在源码，只接受两个已独立复核的实际二进制摘要：历史技能验收 `c086c1bd5c4ada962880f7636de5b07fc442db19edccf3e383887f6f3c47f7ae` 和本次重建 `499ce942e973c263c869953fb7fdc8fb6752aec29c670a78d9193adbd6c071b1`。可用缓存制品已重新计算摘要并核对收据，两者仍一致。新二进制包含 7 处本次构建根绝对路径，因此另行登记本次固定摘要，保留旧固定摘要入口。

MiMo 专用夹具先校验真实 Mach-O 架构、实际二进制命中固定摘要，再核对固定版本、源码、补丁和收据摘要。新制品还必须匹配固定 Bun、锁文件及主机字段；旧制品保留原四字段收据合同，附加字段若存在也须一致。通过后仅将已复核摘要用于当前隔离实例。收据自报来源及自报摘要不能授权其他 Mach-O。原生产发现、构建收据、路径隔离和可执行文件校验照常执行，生产能力表与 Intel 门槛不变。

同源重建的新摘要不会自动获得信任，须独立复核并更新固定信任根后才能接入；组装成功也不代表原生模型连接验收通过。

可重新制备到一个全新目录：

```sh
python3 patches/acp-model-source/mimo-code/build-macos-reviewed.py /private/tmp/shiju-mimo-code-macos-new-build
```

回归时分别用 `rustc -vV` 核对原生目标，再运行以下命令。每个架构预期命中 1 项。Intel 用例预期生成两条选模拒绝回执，可独立复跑。记录实际主机、源码版本、退出码、布尔回执和适用的制品元数据。Apple 芯片还需核对工具回放的消息位置、撤权拒绝及辅助请求行为。真实账户及 `cli_local` 隔离对照需单独回归。

```sh
SHIJU_ACP_BOUND_RUNTIME_ROOT="$HOME/.cache/shiju-acp-bound/task13-mimo-code-macos-20261203" \
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_mimo_code -- --ignored --exact --nocapture
```

[现有原生技能验收](../../skill-coexistence/mimo-code.md) · [验收夹具约定](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/README.md)

本轮按 `do-task-plans-speed` 未执行 Cargo、单元测试或实机验收。新增 Python 制备边界与 Rust 夹具来源校验单元测试，均未运行。新增回执仅限制品组装，未产生模型连接回执；下一步在统一回归中分别补齐两种原生架构及真实账户、`cli_local` 对照。

Intel 分支仍由生产能力合同拒绝 `session_model`，现有无制品网关用例可独立运行同名定向命令（不需设置 ARM64 制品根）。本次 ARM64 制备不构成 Intel 正向隔离验收，也不改变其 `cli_local` 原生配置行为。

统一回归另外执行本次新增测试：`python3 -m unittest discover -s scripts/tests -p test_mimo_code_macos_reviewed.py`；Darwin arm64 下运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support mimo_macos::tests -- --nocapture`，预期 7 项，含伪造匹配摘要收据拒绝及历史制品入口兼容用例。
