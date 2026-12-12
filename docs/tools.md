---
summary: 自写工具清单、入口、数据位置、统一交互约定和资源测量
read_when: 修改或新增自写 TUI、查工具的快捷键和数据目录、判断某个工具是否还存在
code: [packages/mayon-tui, packages/bilitui, packages/mayon-voice, packages/mark-shot, aspects/cli/mayon-tools, aspects/cli/keys-mayon]
checks: [mayon-tui, bilitui, serial-mayon, keys-mayon, keys-mayon-bindings, mayon-voice, mayon-voice-fcitx]
---

# 自写工具

源码只放在 `packages/`；功能目录负责安装、快捷键和配置。会话绑定在
`aspects/desktop/umbriel-session/home.nix`。所有 TUI 共用 `packages/mayon-tui/crates/ui` 设计系统（One Dark、Reset 画布、无框小节标题+细分隔线、下划线页签、▎ 选中标记、右下通知，最小 72×18），说明见该 crate 的 README。

## 清单

| 工具 | 入口 | 按键 | 包输出 | 用户数据 |
|---|---|---|---|---|
| Clash | `clashtui-mayon` | `Super+Shift+C` | `pkgs.mayonTui.clash` | `~/.local/share/mayon-clash/` |
| 工具箱 | `mayon-tools [docker\|ports\|serial\|keys\|voice]` | `Super+Shift+D` | `pkgs.mayonTui.tools` | 见下 |
| 体检 | `mayon-doctor [--json\|--watch]` | — | 随 `pkgs.mayonTui.tools` 安装 | 无 |
| 仓库总览 | `mayon-git [--root DIR]… [--depth N] [--json]` | — | 随 `pkgs.mayonTui.tools` 安装 | 无 |
| 系统总览 | `mayon-nix [--json]` | — | 随 `pkgs.mayonTui.tools` 安装 | 无 |
| MCP | `mayon-mcp` | — | 随 `pkgs.mayonTui.tools` 安装 | 无 |
| 笔记 | `mayon-notes [--vault PATH]` | — | 随 `pkgs.mayonTui.tools` 安装 | 只读 vault；inbox 日记追加 |
| 网络诊断 | `mayon-net [--json]` | — | 随 `pkgs.mayonTui.tools` 安装 | 无 |
| 备份概览 | `mayon-backup [--json]` | — | 随 `pkgs.mayonTui.tools` 安装 | 只读 `~/.config/mayon-backup/config.toml` |
| Bilibili | `bilitui-mayon` | `Super+Shift+B` | `pkgs.bilitui` | `~/.local/share/bilitui/`、`~/.config/bilitui/`、`~/Videos/Bilibili/` |
| 语音输入 | `mayon-voice {toggle,start,stop,status,llm-check,models fetch}` | 专用键，松开触发 | `pkgs.mayonVoice` | `~/.local/share/mayon-voice/models/`、`~/.config/mayon-voice/llm.toml` |

工具箱页签：

| 页 | 内容 | 状态 |
|---|---|---|
| docker | 容器、镜像、卷、概览、空间 | 不写持久配置；切到此页才连接，不会因打开工具箱唤醒 daemon |
| ports | 监听端口与进程 | 无持久状态 |
| serial | 串口监视、参数、命令、烧录 | `~/.config/serial-mayon/`、`~/.local/share/serial-mayon/` |
| keys | Umbriel 快捷键速查，只读 | 读 `~/.config/keys-mayon/bindings.json`（由 Umbriel 会话生成） |
| voice | 语音状态页，经 socket 访问 daemon | 无 |

非交互子命令挂在对应页下，如 `mayon-tools keys list --json`、`mayon-tools serial list`、`mayon-tools ports --json`、`mayon-tools docker df --json`。
详情见 [packages/mayon-tui/README.md](../packages/mayon-tui/README.md) 与各 crate README。

## 体检（mayon-doctor）

`mayon-doctor` 是只读一次性健康报告，随 `pkgs.mayonTui.tools` 安装：检查当前/启动的 NixOS generation、失败 systemd 单元、Noctalia 与 `home-manager-mayon` 服务、磁盘、内存/swap、电池、热区、负载和本次启动的 journal 错误行。默认一行一项并给出 `9 ok, 1 warn` 汇总；`--json` 输出 `{version, generated_at, checks[], summary, exit_code}`，`--watch` 每 2 s 刷新。

退出码 `0/1/2` = 全部正常 / 有 warn / 有 fail，可直接用在更新或登录钩子里。阈值与解析器在 `packages/mayon-tui/crates/doctor/`，`cargo test -p mayon-doctor` 与 `checks.mayon-tui` 覆盖；它不写配置、状态或 systemd 单元。

## 仓库总览（mayon-git）

`mayon-git` 是只读一次性仓库总览，随 `pkgs.mayonTui.tools` 安装：从 `--root`（可重复，默认当前目录）向下扫描 `--depth`（默认 3）层，跳过 `target`、`node_modules`、`result*`、`.venv` 等噪声目录，把 `.git` 目录或 worktree/子模块的 `.git` 文件识别为仓库，输出路径（相对 root）、分支、dirty 数、`↑ahead ↓behind` 和最近提交相对时间，汇总为 `N repos, M dirty`。`--json` 输出 `{repos[], summary}`（字段见 crate README），`--color auto|always|never` 默认只在 tty 上色，`--fail-dirty` 在有未提交改动时退出 1。

它没有配置、缓存或持久状态：每个仓库只执行 `git status --porcelain=v2 --branch` 与 `git log -1` 读取，并设置 `GIT_OPTIONAL_LOCKS=0`，不刷新 index、不修改仓库，也不 fetch 或 commit；git 调用失败显示为 warning 而不是中断报告。退出码 `0` 正常、`1` `--fail-dirty` 下有 dirty、`64` 参数或根目录无效。实现与测试在 `packages/mayon-tui/crates/git/`，`cargo test -p mayon-git` 与 `checks.mayon-tui` 覆盖。

## 系统总览（mayon-nix）

`mayon-nix` 只读展示 lived/boot 默认/已启动 generation、系统与 Home Manager generation 表、GC roots 与可达 store 估算、仓库 `flake.lock` inputs；三页 TUI + 稳定 `--json`。它只读符号链接、EFI 变量与 `flake.lock`，唯一启动的进程是 `nix path-info`，不会执行 `nixos-rebuild`、`nix-collect-garbage` 或任何写操作。系统 profile/EFI/flake.lock 路径可注入 fixture，测试不依赖真实主机；实现与测试在 `packages/mayon-tui/crates/nix/`。

## MCP（mayon-mcp）

`mayon-mcp` 是 stdio 的只读 MCP server，把 `mayon-doctor`、`mayon-git`、`mayon-tools ports/keys/docker` 以 `--json` 暴露为 MCP 工具：`arguments` 校验与 `tools/list` 的 schema 同源，60 秒超时、无 shell、失败返回 `isError`，绝不转发纯文本或启动 TUI。客户端配置（DSH MCP bundle 与通用 JSON）见 `packages/mayon-tui/crates/mcp/README.md`；它本身无配置文件、无状态、无界面。

## 笔记（mayon-notes）

`mayon-notes` 浏览 `~/Documents/notes/learning`（`--vault PATH` 覆盖）：按 mtime 排序、拼音/首字母搜索、markdown 纯文本预览、`[[..]]` 反向链接、`$EDITOR` 打开当前笔记；唯一写操作是向配置的 inbox 追加当天日记，inbox 不存在时拒绝而不是新建。`~/.config/mayon-notes/config.toml` 只读，程序不创建/改写。实现与测试在 `packages/mayon-tui/crates/notes/`。

## 网络诊断（mayon-net）

`mayon-net` 只读展示本机链路与地址、默认路由/网关、`/etc/resolv.conf` 的 DNS、Wi-Fi 信号（可选 `iw` 补 SSID）和 `mayon-tools ports --json` 的监听端口摘要；只有按 `p` 才执行一次有界 `ping -c 1 -W 2 <gateway>`。启动与 `--json` 不发送任何包，不需要 root，不写配置/缓存/路由；`--json` 结构稳定，`--ports-json PATH` 可注入离线端口数据。见 `packages/mayon-tui/crates/net/README.md`。

## 备份概览（mayon-backup）

`mayon-backup` 是 restic 的只读概览：读取用户所有、程序只读的 `~/.config/mayon-backup/config.toml`（`repo` 必填，`password_file`/`host`/`newest_max_age_hours` 可选），执行 `restic snapshots --json` 与 `restic stats --json`，展示快照数量、最新/最旧时间、主机/标签、数据量、超龄告警与仓库所在文件系统剩余空间；绝不执行 backup/restore/forget/prune/check，也不写配置/缓存/状态。`--json` 稳定输出，`--config PATH`、`--restic PATH` 可覆盖；本机当前未安装 restic、也未配置仓库，默认显示空状态与配置示例。见 `packages/mayon-tui/crates/backup/README.md`。

## 已移除（不要找也不要恢复接线）

`seek`、`power-mayon`、`mcsrv-mayon`、`study-mayon`、`shots-mayon` 于 2026-10-31 删除，
相关数据目录已由用户清理。截图由上游 [mark-shot](https://github.com/jswysnemc/mark-shot) `v0.2.6` 源码加本仓库补丁（[packages/mark-shot](../packages/mark-shot/README.md)）提供，含滚动截图。
`musicfox` 决定继续使用上游，不自写。代码可从 Git 历史 `47fcebe` 找回。
`mayon-ai`（本地 llama.cpp 聊天 TUI）与 `aspects/dev/local-inference`（CUDA llama.cpp）于 2026-12-01 按用户要求移除，模型与实验数据已清理；语音输入 ASR 不在此列，继续保留。

## 统一约定（新增工具必须遵守）

共享实现在 `packages/mayon-tui/crates/ui`（包名 `mayon-ui`）：

| 模块 | 职责 |
|---|---|
| `search` | `Matcher`：多词 AND、大小写不敏感、中文、全拼、首字母；短文本才启用子序列；返回分数与命中范围 |
| `input` | `TextInput`：CJK 宽度、光标移动、Ctrl+A/E/U/K/W、安全粘贴、真实光标位置 |
| `style` | `Tone`、`Notice`、`modal`、`list_state`、数值右对齐、按键提示 |
| `lib` | `chrome`、`table`、终端生命周期（bracketed paste、焦点事件） |

交互：

- 本地过滤用 `/`，边打边滤；上下键直接移动选中项；Enter 保留结果；输入中 Esc 恢复打开前的过滤；列表态 Esc 清除过滤。远程搜索（如 bilitui 的 `s`）才用 Enter 提交。
- 显示 `匹配数/总数` 和命中高亮；无匹配时提示 Esc 清除。
- 刷新和过滤按稳定 ID 保持选中项，任何情况都不越界。
- 文本量大的搜索（如 keys）优先显示真实命中，子序列只作无命中时的回退。

外观：One Dark，不引入新色；绿成功、黄警告、红错误、蓝可操作，并配文字或符号；标题、正文、次要信息三级文字色。

资源（硬性要求，见下方测量）：

- 事件驱动，只在有变化时重绘，不用固定帧率循环。
- 失焦（FocusLost）暂停刷新与流；工具箱只刷新当前页，页签首次打开才初始化。
- 日志、串口、搜索缓存都有容量上限。
- 宁可多占磁盘，不多占 CPU、内存和显存。

布局规定了鼠标命中的行号（如 tabs 在第 1 行），改 `chrome` 行数时要同步 clash、docker、serial 的鼠标计算。

## 资源测量

2026-10-31，部署版本，15 秒采样，clash 和 docker 未连接真实服务，采样时机器有其他构建负载。显存未测，这些工具不使用 GPU。

| 工具 | CPU 聚焦 旧→新 | CPU 失焦 旧→新 | 唤醒/秒（聚焦）旧→新 | 内存 旧→新 |
|---|---|---|---|---|
| ports | 1.60% → 0.53% | 1.53% → 0% | 16.2 → 2.1 | 5 → 6 MB |
| keys | 0.33% → 0% | 0.33% → 0% | 4.0 → 0 | 3 → 6 MB |
| clash | 0.20% → 0% | 0.13% → 0% | 22.5 → 3.7 | 7 → 8 MB |
| docker | 0.67% → 0.13% | 0.67% → 0% | 15.1 → 1.2 | 7 → 8 MB |

一个 Kitty 窗口约 150 MB，这才是开销大头；工具箱让这几个工具共用一个窗口。

2026-12-01，同一台机器，release 构建，`hyperfine` 直接测二进制启动（含所需探测）：

| 命令 | 改动前 | 改动后 | 原因 |
|---|---|---|---|
| `mayon-nix --json` | 669.5 ms | 356.2 ms | 两个独立 `nix path-info` 探测并行，不再前后串行 |
| `mayon-doctor --json` | 13.8 ms | 5.8 ms | 9 项只读检查并行，报告顺序保持固定 |
| mayon-voice daemon 空闲 | 49 次/s 自愿上下文切换 | 0 次/s | 空闲时用 `poll(2)` 等 socket，不再 20 ms 轮询 |
| mayon-voice 首次识别（私有 runtime，停止录音→完成，2.2 s 录音） | 738 ms | 42 ms | 录音开始就向 worker 发 `warm`，Python/依赖/模型加载约 685 ms 与录音并行 |
| mayon-voice 停止录音→完成（模型已加载） | 48 ms | 42 ms | 预加载后首次与后续一致，停止后只剩解码 |
| `mayon-voice stop` 命令响应 | 10.4 ms | 3.4 ms | 结束录音时对 `pw-record` 退出的轮询从 10 ms 收紧到 2 ms |

mayon-voice 的采样来自私有 runtime 的独立 daemon：10 秒窗口读 `/proc/<pid>/status` 的
`voluntary_ctxt_switches`，CPU tick 从 1 降到 0；空闲时用 `poll(2)` 等 control socket，
命令到达立即唤醒，录音/识别期间仍按 20 ms 检查录音子进程和完成通道。

## 验证

```sh
cd packages/mayon-tui && cargo test --workspace --locked
nix build --no-link --no-write-lock-file .#checks.x86_64-linux.mayon-tui
```

终端界面要用真实 Kitty 截图验证，方法见 [operations.md](operations.md#隔离视觉验证)。
