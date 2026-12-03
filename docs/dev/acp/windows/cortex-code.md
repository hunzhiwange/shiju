# Cortex Code 1.2.46 Windows 回执

任务 20 的安装实施已接线，协议与隔离实施仍受阻。固定版本 `1.2.46+175654.6f8561fd271f` 的 Windows x64、ARM64 安装合约现为 `reviewed`，均保持 `cli_local=false`、`session_model=false`。安装身份与模型、MCP、技能能力分别判定；本轮没有运行安装或原生验收，不提升能力矩阵。 [官方固定清单](https://sfc-repo.snowflakecomputing.com/cortex-code-cli/a4643c4278/1.2.46%2B175654.6f8561fd271f/manifest.json) · [安装合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/cortex-code.json)

## 固定制品与完整清单

本轮重新下载两种官方归档，只读盘点完整目录、文件、链接及脚本使用路径。归档摘要与原有固定清单一致，未重打包或发布。配套文件包含全部供应商普通内容、许可证、资源及每架构独有依赖。x64 额外包含 `rg.exe`、`rtk.exe` 和 `reladiff-runtime`，未套用 ARM64 清单。主入口字节不变，仍由共享发现路径校验 PE 架构与全树摘要。

| 目标 | 压缩字节 | 解压字节（含 TAR 头及补齐） | 归档 SHA-256 | 主入口 SHA-256 |
| --- | ---: | ---: | --- | --- |
| x64 | 170653550 | 550522880 | `ce7ecc4da11b151c3a9c0e3982e6d3e3d0d1e789093dd90885c9c3bd559a52de` | `ba6cca717dd389060aa6341bed7d9d34afbd24b126373f8f0a01e62c534d8cf6` |
| ARM64 | 100486557 | 328652800 | `0b0bc51435905ba43f6f044472ab8998322fcf75764e2ef7f70687b51034bb48` | `0031a746a7c1db6c574a3a9a5e072c8536b7339ebd41b8f269c51c4eebbff955` |

x64 包有 14127 个普通文件和两个符号链接，安装后固定 14129 个普通文件；ARM64 包有 7800 个普通文件和两个符号链接，安装后固定 7802 个普通文件。两个包还使用 GNU 长文件名头。共享提取器仅接受命名已声明成员的有界长名，要求下一条原始头与长名的截断字节一致，拒绝嵌套、悬空、未声明长名、PAX、GNU 长链接目标头、硬链接和稀疏文件。

供应商空目录也保持显式身份：x64 的 `bundled_web/_next/GQKctYDMyhql53MyRJWar`、`reladiff-runtime/Lib/ensurepip/_bundled`，以及 ARM64 的 `bundled_web/_next/87AHhkaQX4jZUiXe24t4p`。安装时创建，发现时核对普通目录身份；其他未声明目录仍拒绝。路径支持包中实际存在的 npm scope、内部空格及许可证文件名的方括号，仍拒绝保留名、重解析点、大小写别名和文件/目录冲突。

## Playwright 链接的本地物化

两种归档的完整链接表相同，类型均为 TAR symlink，原始目标均为 `../playwright-core/cli.js`：

| 包内相对链接名 | 包内已哈希普通目标 |
| --- | --- |
| `node_modules/@playwright/mcp/node_modules/.bin/playwright-core` | `node_modules/@playwright/mcp/node_modules/playwright-core/cli.js` |
| `node_modules/playwright/node_modules/.bin/playwright-core` | `node_modules/playwright/node_modules/playwright-core/cli.js` |

四个目标文件的 SHA-256 均为 `a0ef30b76aa5d64d49b74f454a15cb5fdb063149f3cc4758446941b724851f38`，内容使用 `require('./lib/cli/programWithTestStub')`。Playwright 及父包的固定 `package.json` 没有 ESM `type`，CLI 为 CommonJS；目标及许可证声明 Apache-2.0，原文件和许可证全部保留。直接复制脚本到 `.bin` 会改变相对模块路径，所以每个固定链接在当前用户 DACL 暂存内生成普通转发文件：

```javascript
#!/usr/bin/env node
require('../playwright-core/cli.js');
```

`archive_links` 逐项固定原始类型、原始目标及普通源文件身份；源必须位于同一固定包内，不能也是转换链接或补丁输入。生成内容也有最终文件摘要。提取器先完整检查原包及成员，再核对源路径各层普通身份、打开前后 inode/大小/时间及内容摘要，使用独占创建生成转发文件，随后沿用共享全文件摘要、PE、私有原子发布与重启发现。任意未登记链接、目标改变、循环/缺目标、普通文件冒充链接、替换和预存输出均拒绝；不建立文件系统链接，不忽略成员，不产生或对外复制新归档。

## 生产接线与尚缺能力

共享 `6b6773d57` 的固定 TAR.GZ 支持已被本 key 实际消费。安装 URL、压缩/解压大小、顶层根、全文件表、两个本地转换和空目录均按架构编入注册表。生产安装和发现仍使用网关私有暂存、原子发布与完整身份校验，启动为受管绝对 `cortex.exe acp serve`。Gemini 的 ZIP/组件合约及 Poolside 默认拒绝任意链接的安装路径不添加转换条目。

原版 PE 内嵌 `newSession` 未消费 `mcpServers`，但有 `clientTools` 注册锚点。现有 Cortex 模型补丁依赖 Mach-O 与 Seatbelt；离线 Windows LPAC 入口缺少 Cortex 工作区、模型和 MCP 受控中继。这是当前首个实施断点，不能通过安装原包解决。两种模型来源继续明确拒绝，驱动在写入模型配置前拒绝 Windows。下一步需移植固定 PE 的会话绑定和 clientTools 路由，接入当前工作区、模型、逐次 MCP 审批、撤权及 Job 回收；技能和恢复同样需要独立接线与证据。 [Darwin MCP 基线](../mcp-acceptance/cortex-code.md) · [技能基线](../skill-coexistence/cortex-code.md)

早期入口静态记录含 Snowflake Inc. Authenticode 证书表；Windows 信任链、签名策略、ARM64 供应商正式支持范围、登录与授权模型验收仍待原生确认。先前“需供应商另发无链接包”的阻塞结论已由本轮获授权的本地物化实施取代，无需等待替代发行。

## 已编写测试与待执行验证

新增独立 Rust 用例覆盖两种完整合约、链接/空目录别名及发现身份；独立 Python TAR 用例覆盖固定转换、实际 Node 相对模块解析、GNU 长名、硬链接/逃逸/循环/缺项/重复、篡改、预存输出、重解析点和同内容 inode 替换。探针新增真实网关冷装、全树身份、发现和幂等流程，继续检查模型来源广告及实际拒绝。旧的安装缺失断点更新为 `cortex_code_windows_isolated_model_mcp_relays_unavailable`。全部仅编写，未运行。

本轮没有运行 Cargo、单元测试、打包、安装或实机验收。双架构原生有效用例、回环与真实模型轮次均为 0，协议协商、终态及回收没有新增观测。统一回归应先复验共享 Poolside/Gemini 行为及本 key 安装，再验证能力门禁；以下是待执行命令，不是通过记录：

```powershell
py -3 -m unittest discover -s scripts/tests -p 'test_cortex_code_windows*.py'
py -3 -m unittest discover -s scripts/tests -p test_windows_acp_tar.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_cortex_code_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_cortex_code_
py -3 scripts/verify_acp_windows.py --agent cortex-code --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```
