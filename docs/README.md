---
summary: 文档入口，按任务路由到文档、代码和检查
read_when: 每次开始任务时先看这里
code: [AGENTS.md, README.md]
checks: [docs]
---

# 文档索引

先按任务查下表，再读对应文档。**当前源码和 `flake.lock` 优先于任何文档**，发现矛盾时修正文档。

## 按任务查

| 要做什么 | 先读 | 代码入口 | 检查 |
|---|---|---|---|
| 新增、移动功能，跨功能传数据 | [architecture](architecture.md) | `aspects/default.nix`、`bundles/default.nix` | `architecture` |
| 验证、应用、回滚、清理 | [operations](operations.md) | `nix/checks.nix` | `treefmt`、`architecture`、`docs` |
| 改生成文件，查谁写入、移除后留下什么 | [config-ownership](config-ownership.md) | 表内路径 | — |
| 新增或修改后台服务 | [service-policy](service-policy.md) | 各功能 `default.nix` | `unit-contract` |
| 查、改快捷键 | [keymap](keymap.md) | `aspects/desktop/umbriel-session/home.nix` | `umbriel-session`、`keys-mayon-bindings` |
| 改硬件驱动、NVIDIA、电源与风扇策略 | [Legion 硬件](../aspects/hardware/legion-laptop/README.md) | `aspects/hardware/legion-laptop` | `legion-conservation` |
| 改 Clash 代理、网络与防火墙接线 | [laptop-network](../aspects/network/laptop-network/README.md) | `aspects/network/laptop-network` | `laptop-network`、`mayon-clash-vm` |
| 改自写工具（Clash、工具箱、系统总览、MCP、笔记、网络、备份、Bilibili、语音、截图） | [tools](tools.md) | `packages/mayon-tui`、`packages/bilitui`、`packages/mayon-voice`、`packages/mark-shot` | `mayon-tui`、`bilitui`、`mayon-voice` |
| 改颜色、字体、尺寸、透明度 | [visual](visual.md) | `aspects/appearance/appearance/onedark.nix` | `palette-contrast`、`palette-invariants`、`gtk-qt-theme` |
| 改顶栏、面板、通知、OSD、窗口规则 | [desktop](desktop.md) | `aspects/desktop/noctalia-shell`、`aspects/desktop/umbriel-session` | `desktop-composition`、`unified-noctalia-session`、`noctalia-config-schema` |
| 改 Neovim | [neovim](neovim.md)、[keymap](keymap.md) | `aspects/dev/neovim` | `neovim` |
| 重构、审阅 Neovim 现状 | [neovim-current-state](neovim-current-state.md)、[neovim](neovim.md) | `aspects/dev/neovim` | `neovim` |
| 改 shell、别名、tmux、yazi、终端外观 | [shell](../aspects/cli/shell/README.md)、[terminal](../aspects/cli/terminal/README.md) | `aspects/cli` | `command-line-runtime` |
| 增删软件 | [apps](apps.md) | `aspects/apps` | 各 feature `checks.nix` |
| Obsidian 主题与笔记库 | [obsidian](obsidian.md) | `aspects/apps/documents` | `documents-visual-config` |
| 用 dsh | [dsh](dsh.md) | `aspects/dev/ai-agents` | — |
| 远程访问、内网穿透 | [sakura-frp](../aspects/network/sakura-frp/README.md) | `aspects/network/sakura-frp` | `sakura-frpc` |
| 规划服务器 | [server-plan](server-plan.md) | `tests/composition/remote.nix` | `remote-workspace-composition` |
| 查某次改动的经过 | [history](history/README.md) | `git log`、标签 `history-archive-2026-11-06` | — |

## 关键事实

- 单主机 `nixos-btw`，用户 `mayon`，Intel + NVIDIA 笔记本，Umbriel 桌面会话与共享 Noctalia shell。Home Manager 随系统重建。
- 仓库总规则在 [AGENTS.md](../AGENTS.md)。功能细节在各功能目录的 `README.md`。
- Neovim 用户键位只在 [keymap](keymap.md#neovim-键位) 维护；结构、加载层、AI 与验证边界见 [neovim](neovim.md)。
- 秘密只经 sops 运行时文件传递，不进 Nix 字符串、日志或 store。
- 回复用户用中文；技术标签保持英文。

## 写文档的规则

`checks.docs` 会强制下列规则（第 4 条覆盖 `docs/*.md` 与根 README，第 7 条覆盖根 README、`AGENTS.md`、`docs/*.md` 与各 feature README）：

1. 顶层文档开头都有 front matter：`summary`（一句话）、`read_when`（何时该读）、`code`（真实存在的路径）、`checks`（相关检查）。
2. 每篇顶层文档都登记在上面的路由表。
3. 本地链接必须有效（`docs/history/` 除外；`aspects/**/README.md` 的本地链接也在检查范围内）。
4. 只写现行事实，不写“本轮”“尚未应用”这类随时间失效的状态；过程和结论按月追加到 `docs/history/README.md`，长篇原文写进提交说明。
5. 能从源码查到的数值，写明源码位置，并以源码为准。
6. 一个事实只写一处，其他地方放链接。
7. 现行文档不得把已移除的组件写成当前实现：`mangobar`、`mako`、`swayosd`、`fuzzel`、`sweetbg`、`Matuwall`、`swaylock`、`swayidle`、`cliphist`、`wl-clip-persist`、WeTypeX 以及 Mango 会话（`mango`/`mmsg`）只在明确说明“已移除/已删除/不再使用”的同一句或 `docs/history/` 里出现。
