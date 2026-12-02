# Windows ACP 深度打通任务提示词

按批次推荐顺序推进。同批次任务可并行，局部阻塞只影响明确依赖其产物的任务。复制相应提示词到独立对话框。

# 批次 1 · Windows 宿主与验收工具

## 任务 1 · Windows 原生 Cargo 槽位【批次 1】 依赖 无

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/1-windows-cargo-槽位.md`。
```

## 任务 2 · ACP 命令发现与安全启动【批次 1】 依赖 无

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/2-win32-命令解析.md`。
```

## 任务 3 · Windows 工作区文件边界【批次 1】 依赖 无

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/3-工作区文件.md`。
```

## 任务 4 · ACP 进程树与终端回收【批次 1】 依赖 无

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/4-进程树回收.md`。
```

## 任务 5 · Windows ACP 私有状态目录【批次 1】 依赖 无

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/5-私有状态与凭据.md`。
```

## 任务 6 · Windows 网关与原生验收入口【批次 1】 依赖 无

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/6-windows-验收脚本.md`。
```

# 批次 2 · 共享生产接线

## 任务 7 · Windows 安装与能力真实发布【批次 2】 依赖 任务 2、5

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/7-受管制品和能力接线.md`。
```

## 任务 8 · Windows 会话、MCP 与技能接线【批次 2】 依赖 任务 3、4、5、6

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/8-会话挂载恢复.md`。
```

## 任务 9 · Windows 隔离执行与私有 IPC【批次 2】 依赖 任务 3、4、5

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/9-原生隔离.md`。
```

# 批次 3 · ACP 逐适配器与桌面

## 任务 10 · 识矩数字员工 · `employee-acp` Windows 适配【批次 3】 依赖 任务 6、7

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/10-employee-acp.md`。
```

## 任务 11 · aionrs · `aionrs` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/11-aionrs.md`。
```

## 任务 12 · omp · `omp` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/12-omp.md`。
```

## 任务 13 · MiMo Code · `mimo-code` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/13-mimo-code.md`。
```

## 任务 14 · VT Code · `vtcode` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/14-vtcode.md`。
```

## 任务 15 · Stakpak · `stakpak` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/15-stakpak.md`。
```

## 任务 16 · Poolside · `poolside` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/16-poolside.md`。
```

## 任务 17 · Junie · `junie` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/17-junie.md`。
```

## 任务 18 · Harn · `harn` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/18-harn.md`。
```

## 任务 19 · Corust Agent · `corust-agent` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/19-corust-agent.md`。
```

## 任务 20 · Cortex Code · `cortex-code` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/20-cortex-code.md`。
```

## 任务 21 · Amp · `amp-acp` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/21-amp-acp.md`。
```

## 任务 22 · siGit Code · `sigit` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/22-sigit.md`。
```

## 任务 23 · Nova · `nova` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/23-nova.md`。
```

## 任务 24 · Grok Build · `grok` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/24-grok.md`。
```

## 任务 25 · GLM Agent · `glm-acp-agent` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/25-glm-acp-agent.md`。
```

## 任务 26 · Dirac · `dirac` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/26-dirac.md`。
```

## 任务 27 · DimCode · `dimcode` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/27-dimcode.md`。
```

## 任务 28 · Autohand Code · `autohand` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/28-autohand.md`。
```

## 任务 29 · Auggie CLI · `auggie` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/29-auggie.md`。
```

## 任务 30 · Claude Code · `claude` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/30-claude.md`。
```

## 任务 31 · Codex CLI · `codex` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/31-codex.md`。
```

## 任务 32 · CodeBuddy · `codebuddy` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/32-codebuddy.md`。
```

## 任务 33 · Goose · `goose` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/33-goose.md`。
```

## 任务 34 · Mistral Vibe · `vibe` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/34-vibe.md`。
```

## 任务 35 · Hermes Agent · `hermes` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/35-hermes.md`。
```

## 任务 36 · Snow CLI · `snow` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/36-snow.md`。
```

## 任务 37 · GitHub Copilot · `copilot` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/37-copilot.md`。
```

## 任务 38 · Cursor · `cursor` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/38-cursor.md`。
```

## 任务 39 · DeepAgents · `deepagents` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/39-deepagents.md`。
```

## 任务 40 · Factory droid · `droid` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/40-droid.md`。
```

## 任务 41 · Gemini CLI · `gemini` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/41-gemini.md`。
```

## 任务 42 · iFlow · `iflow` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/42-iflow.md`。
```

## 任务 43 · Kilocode · `kilocode` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/43-kilocode.md`。
```

## 任务 44 · Kimi Code CLI · `kimi` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/44-kimi.md`。
```

## 任务 45 · Kiro · `kiro` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/45-kiro.md`。
```

## 任务 46 · OpenCode · `opencode` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/46-opencode.md`。
```

## 任务 47 · OpenClaw · `openclaw` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/47-openclaw.md`。
```

## 任务 48 · PI · `pi` Windows 适配【批次 3】 依赖 任务 6、7、8、9

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/48-pi.md`。
```

## 任务 49 · Qoder CLI · `qoder` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/49-qoder.md`。
```

## 任务 50 · Qwen Code · `qwen` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/50-qwen.md`。
```

## 任务 51 · TRAE CLI · `trae` Windows 适配【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/51-trae.md`。
```

## 任务 52 · 桌面安装、会话选项与诊断【批次 3】 依赖 任务 6、7、8

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/52-桌面诊断与错误.md`。
```

# 批次 4 · 原生安装包与公共回归

## 任务 53 · Windows ZIP、MSI 与生产链回归【批次 4】 依赖 任务 1–52 的产物或缺口记录

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/53-双架构安装包回归.md`。
```

# 批次 5 · 全矩阵交付验收

## 任务 54 · 42 个 ACP 双架构交付矩阵【批次 5】 依赖 任务 10–51 的回执及任务 53

```text
执行 `.plans/2026-12-02-windows-acp-深度打通/54-全量清单交付验收.md`。
```
