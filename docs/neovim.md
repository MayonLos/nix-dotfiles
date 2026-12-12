---
summary: Neovim 配置结构、加载层、AI 集成与验证边界
read_when: 修改 Neovim 包、加载层、LSP、AI 或查验证方式；用户键位见 keymap.md
code: [aspects/dev/neovim]
checks: [neovim]
---

# Neovim

编辑器由单一 Den feature `aspects/dev/neovim` 提供：Nix 拥有插件/parser/语言工具 payload，
Lua 拥有行为，lz.n 只负责按事件/命令/键位触发加载。用户键位只在 [keymap.md](keymap.md#neovim-键位) 维护；
功能边界、Changed interfaces、语言与调试说明见[功能 README](../aspects/dev/neovim/README.md)。

## 结构与入口

`default.nix` 是 Den 注册入口：安装 normal wrapper 与 `trash-cli`，把 `~/.config/nvim/init.lua`
链接到 store 内 config 的 `init.lua`，并断言已选择 appearance。`package.nix` 是公开工厂，
参数为 `pkgs`、`palette`、`contributions`、可选 `nixOptions = { flake; host; }` 与
返回 `normal`、`dev`、`configDir`；`checks.nix` 是公开检查钩子，
`config/`、`plugins.nix`、`parsers.nix` 是私有实现。独立 flake 输出经
`nix/outputs.nix` 调用同一工厂（`neovim`、`neovim-dev`）。39 个插件/parser 配置根（38 个 manifest root 加 parser runtime）的清单与依赖图在 `plugins.nix`；LSP 的 server
数据来自 generated languages，编辑器侧适配按 server 放在
`config/lua/mayon/lsp/servers/<server>.lua`，生命周期拆为 attach/progress/capabilities/
keymaps/diagnostics，texlab 命令与 jdtls adapter 分别在 `lsp/commands/texlab.lua`、
`lsp/adapters/jdtls.lua`；补丁与 override 登记在
[patches/README.md](../aspects/dev/neovim/patches/README.md)。

Lua 侧按域分文件：`config/` 是启动编排与全局设置，`plugins/*.lua` 只放 lz.n spec 数据，
`features/` 放行为（`features/completion/`、`features/sessions/` 各自按候选/接受/AI/文档与
命名/存储/恢复拆成 `init.lua` 加领域文件），`lsp/` 放生命周期与按 server/适配器划分的配置，
`ui/` 放视觉面：`ui/theme/` 按 core/statusline/floats/pickers/diagnostics/markdown/ai/
compat/terminal 分域，`ui/statusline/` 分为 init（安装与事件）、ai（状态缓存）、diagnostics
（计数缓存）与 sections（heirline 组件树），AI 面板视觉层在 `ui/panels/ai.lua`。拆分保持模块
名与公开函数名不变（`require("mayon.ui.theme")` 等仍解析到各目录的 `init.lua`），单文件超过
300 行时在提交说明中给出理由（`ui/panels/ai.lua` 由原文件原样移动，`ui/statusline/sections.lua`
是单个 heirline 组件树，进一步拆分只会把状态跨文件传递）。

wrapper 闭包（`nix path-info -S`）为 2 284 843 256 B（2.13 GiB）；`normal` 与 `dev` 共用同一份
config、插件 payload 与 LSP，差异只在主题缓存与 `NVIM_CONFIG_DIR` 的默认值。

构建期做了三件事：复制仓库 `config/`；把 Nix 拥有的数据按第一个消费者拆成
`lua/mayon/generated/{theme,plugins,languages,runtime}.lua` 四个确定性数据段（每段 <8 KiB，
生成器断言），不再有 `generated.lua` 兼容层，调用点直接 `require` 对应段；再用锁定的 onedark 与
palette 编译 `generated_highlights.lua`（LuaJIT bytecode，`test -s` 断言非空）。空启动只 require
theme/plugins/runtime，languages 段在首次建立 LSP 数据时加载。开发配置没有缓存时即时生成主题，
行为与 store 版本一致。

wrapper 的 `VIMINIT` 把 `configDir`、generated 数据目录与 `parser_runtime` 加入 runtimepath 后
`dofile` 同一份 `init.lua`；它设置 `NVIM_CONFIG_DIR`、`NVIM_NOTTYFAST=1`（跳过 0.12/0.13 早于配置的
OSC 11/DSR 阻塞探测），把 11 个 pinned 工具前置到 PATH（opencode-nvim 的 nixpkgs runtimeDeps 还会由 wrapper 自动加入 `opencode`/`lsof`），并关闭 Ruby/Python/Node/Perl provider。
`dev` wrapper 只把 `NVIM_CONFIG_DIR` 改为 `--set-default`，`reduced` 变体只是 reduced-motion 的
palette 变体，两者都复用同一 config。Home Manager 构建还会生成 `nix_options`（flake 路径与宿主名）
供 nixd 使用；独立 flake 包没有这份数据，因此两者 config 的差异只在 generated 的 nix_options。

编辑器本体在 26.11 的 `pkgs.neovim-unwrapped` 0.12.7 recipe 上覆盖上游 0.13.0 tag（同一 nixpkgs 实例，`aspects/dev/neovim/package.nix`），`lua` 固定为同一 nixpkgs 的
`pkgs.luajit`。插件、parser 与语言 server 全部来自锁定 nixpkgs；运行期不下载、不安装、不自更新。

**唯一受支持的入口是 wrapper**（`packages.neovim` / Home Manager 安装的 `neovim`）。Home Manager
链接的 `~/.config/nvim/init.lua` 只是同一 config 的入口；直接用未包装的 nvim 运行它会因找不到
`onedark` 模块报 E5113，headless 下仍可能以 0 退出，不能当作可用配置。

## 加载层

启动只加载 3 个 start payload：lz.n、onedark.nvim、snacks.nvim。`bootstrap.lua` 同步执行
options → `vim._core.ui2.enable()` → theme → loader 注册 lz.n spec → Snacks 重命名保护 →
会话懒初始化与保存/恢复命令 → `:Urls`/`:UrlsBuffer` → scratch → ime → math preview（首次相关
filetype）→ keymaps → autocmds → extras → 最小状态栏；UIEnter 的 scheduled 工作再安装完整
tabline/statusline、自动恢复会话，并由 loader 触发 `User MayonVeryLazy`（smart-splits、
which-key、tiny-inline-diagnostic、tiny-glimmer）。空启动（无 UI、无文件）不加载 tabline、
statusline/heirline、任何 plugin root 或 `vim.lsp`。原生补全的插入模式映射在首次 `InsertEnter`
才安装；LSP 图在首个 filetype 有已配置 server 的文档才初始化，纯文本文档不注册或启用 server，
只装不触碰 `vim.lsp` 的折叠面。`mayon_startup_ms` 记录 bootstrap 段耗时，`:EditorStartup`
把它连同已加载 payload 数（启动层 3 个 / 依赖图 49 个名字）、lz.n spec root 数、LSP client、
AI provider 与 Git 分支一起显示成六项。

`loader.pack(name)` 只接受 `mayon.generated.plugins.dependencyMap` 中的名字：开发配置/测试遇到
未知名字直接抛错，打包编辑器只警告一次并跳过。`config/lua/mayon/plugins/*.lua` 只放 lz.n spec
数据（event/ft/keys/cmd），行为在 `config/lua/mayon/features/*`、`lsp/`、`ui/`。

首个普通文件只加载 8 个插件根（`.txt`；`.lua` 为 9 个，多出 lazydev），其余全部按需
（`nvim-lspconfig` 只是配置载体而非 packadd 根：LSP 图由首个带已配置 server 的 filetype 触发，
`.txt` 不初始化；原生补全只在首次 `InsertEnter` 安装插入契约）：
flash 随首个文件；surround 由 FileType 白名单、textobjects 由 `]m`/`[m`/`]]`/`[[`/`<leader>c]`、
treesitter-context 由 `[c`、mini.ai 由 Visual/Operator-pending 的
`a`/`i` 前缀触发；aerial 由 `<leader>o`（`<leader>co`/Alt-7 走同一 toggle 入口）加载；
gitsigns 先 `vim.fs.root(buf,{".git"})` 判断，仓库外只在按 `<leader>g*`/`]h` 时提示，不加载；
conform/nvim-lint 移到首次保存的 `BufWritePre`（加载后第一个 `BufWritePost` 即 lint，保存仍先
格式化，见 `tests/save_hooks.lua`）；mini.sessions 随首个文件初始化，heirline/statusline 只随
首个文档或 UIEnter 加载。少数入口用显式 `loader.pack()`：heirline、
devicons、CodeCompanion history、mini.diff、mini.sessions、one-small-step、nvim-jdtls；原生
`:DiffTool`、`:Undotree`、matchit 直接使用 Neovim runtime。

原生多光标来自 Neovim 0.13（不再使用 multicursor.nvim）：`Q` 增删光标、`q=` 跟随模式、
`gQ` 恢复、`zq{motion}` 批量放置（`zqw`/`zqgn`）、`]C`/`[C` 跳转、`g<C-A>` 递增、`v Q` 按行、
`<C-LeftMouse>` 点击添加；`<C-l>` 让给窗口导航，因此由 `<leader>mc/mt/mf/mr` 提供清空、开关、
跟随和恢复。光标是 `nvim.multicursor` extmark，主题使用原生 `MCursor`/`MCursorVisual`；
`tests/multicursor.lua` 用真实按键断言 `Q`/`1Q`/`2Q` 的放置与移除、`q=` 跟随开关、`zqj`/`v Q`
批量放置以及 `]C`/`[C` 跳转。

启动预算用 `tests/measure_startup.sh` 的固定协议（5 次独立 HOME/XDG 的 `NVIM STARTED` 中位数，
check 沙箱 PATH 不含 LSP server）：check 实测中位空启动 9.90 ms、首个 `.txt` 32.29 ms、
首个 `.lua` 44.74 ms（并行构建时该协议曾测到 11.47/36.69/51.96 ms）；与改动前 wrapper 交替配对
重跑方向一致（空启动 −1～−3 ms、首个 `.txt` −5～−11 ms、首个 `.lua` −1～−4 ms）。`neovim-startup-budget` 因此锁存空启动 ≤14 ms、首个 `.txt` ≤55 ms、
首个 `.lua` ≤75 ms（阈值为并行构建噪声留出余量），并把完整 JSON 写入 `$out`。`neovim-core` 的 `tests/startup_inventory.lua`
再从空启动/首 `.txt`/首 `.lua` 三个全新进程断言：空启动 0 个插件根、`package.loaded` ≤88、
autocmd ≤450、`:EditorStartup` 六字段；首个 `.txt` 插件根 ≤8 且不初始化 LSP 图，首个 `.lua`
插件根 ≤10 且启动 LSP 图；打开文档不加载补全，`InsertEnter` 才安装补全契约；defer 列表
（aerial/gitsigns/mini.ai/textobjects/context/conform/lint）仍为惰性。插件仍由 Nix
管理：不使用 lazy.nvim、vim.pack、mason 或 `:TSInstall`，不允许运行期 git 拉取或下载。

## AI 三层与补全

AI 分三层：CodeCompanion 负责 DeepSeek HTTP 聊天、内联改写、中文 prompt library 与历史；
Minuet 提供 DeepSeek FIM 灰色幽灵文本；Copilot 通过原生 `vim.lsp.inline_completion` 提供
inline 建议。三者都只输出幽灵文本，不进入补全菜单；菜单打开时隐藏幽灵文本。原生 LSP
补全负责普通补全，Tab/Enter 契约见 [keymap.md](keymap.md#neovim-键位)。

OpenCode 由 `opencode.nvim` 接入：nixpkgs 的插件 runtimeDeps 把 `opencode` CLI 放进 wrapper
PATH，首次询问时在 Snacks 右侧终端打开 `opencode`（v2 CLI 自动启动/附着后台 daemon，插件发现
该 daemon），`␣ao` 询问（`@this` 上下文）、`␣aO` 选择 prompt/命令/server、`␣aT` 切换 TUI。
nixpkgs 26.11 固定的是面向 v1 `--port` server 的 opencode.nvim 1.0.2，与本仓库的 v2.3.0 CLI
不匹配，因此 `plugins.nix` 覆盖到上游 main（v2 daemon 支持），兼容版本进入 nixpkgs 后移除该覆盖。
登录和 provider 凭据留在 CLI 自己的用户状态，Nix 不读取也不保存；它与 CodeCompanion 的 API
聊天/内联审阅、Copilot/Minuet 幽灵文本是独立入口。

CodeCompanion 固定在 20.2.0（26.11 stable 自带该版本），Plenary runtime
保持 stable；history 扩展保持锁定版本并关闭上游 check。聊天是每次打开时按宽度重算的固定浮窗
（上限 100 列），没有右侧栏路径；上游 ACP 预设被隐藏且不注册 Claude/Codex/Sidekick adapter，
Claude Code、`claudecode.nvim` 与 ACP adapter 均未安装。AI 面板 winbar 只显示当前 adapter/模型
与密钥配置状态，没有 provider tabs。

Copilot 登录在首次打开普通文件、服务器 attach 后用 `:LspCopilotSignIn` / `:LspCopilotSignOut`；
认证由服务器运行时管理，配置不读取或迁移既有凭据。DeepSeek 只读运行期 `DEEPSEEK_API_KEY`，
缺失时显示中文提示，不自动切到付费兜底；provider 循环 Copilot → DeepSeek → off。
CodeCompanion 内联 diff 由 `cc_minidiff.lua` 桥接 mini.diff：接受保留未保存内容、拒绝还原，
并禁止同一 buffer 重叠审阅。升级 CodeCompanion/Minuet/mini.diff 时要复核这两个回调桥，
`tests/ai.lua` 会在主版本变化时失败；真实联网请求不属于离线检查的证明范围。

## 原生能力替换

依据是锁定 Neovim runtime（0.13.0，见 `aspects/dev/neovim/package.nix`）
的 doc/news.txt、doc/lsp.txt、doc/options.txt 及 pack/dist/opt；[上游原生 LSP 文档](https://neovim.io/doc/user/lsp/)
只作背景，实际版本 API 以本机源码为准。

| 替换前 | 替换后 | 行为与边界 |
|---|---|---|
| blink.cmp 与 AI source | 原生 LSP 菜单 + 独立幽灵文本 | 少量 LSP 需求；片段/路径走原生；无 AI 菜单项 |
| copilot.lua / copilot-lsp | inline_completion + Nix Copilot server | 单个 client 只做 inline completion |
| Noice / nui | `vim._core.ui2.enable()` | 实验接口；消息 pager 为 buffer，命令行实时高亮；通知仍 Snacks |
| 自写 LSP progress 聚合 | Progress + `vim.ui.progress_status()` / busy | 状态栏读取原生摘要 |
| 无撤销树入口 | `packadd nvim.undotree` + `:Undotree` | `␣su` 按需加载，原 undo 数据保留 |
| Flash 的 S 语法选择 | 原生 an/in、节点移动、Treesitter select | LSP selectionRange fallback；Flash 只用 s 跳转 |
| 手动 LSP 扩展 | 原生 CodeLens/linked editing/on-type/document color | 按 supports_method；`␣uL` 按需打开 CodeLens |
| colorizer 包含 CSS/HTML | LSP 处理支持的 document color | colorizer 只负责 Lua/Nix，避免重复覆盖 |
| 单一诊断列表 | 原生 workspace_diagnostics | `␣xw` 收集工作区诊断，Trouble 入口仍保留 |
| 原 `:restart` 语义为全新启动 | `:restart!` / `:restart` / `ZR` | `␣qr` 改用 `:restart!`（0.13 起 `:restart` 保存/恢复会话）；目录比较用 `:DiffTool`（`␣gT`）；关闭迁到 `␣qq` |
| 默认字符 diff | `diffopt+=inline:word` | CodeCompanion 与其它 diff 保持统一配色 |
| 自维护 Git fork | codediff 2.45.0 + libvscode_diff | Nix 构建原生库，禁止在线安装 |

CodeLens 默认关闭、按需显示；0.12 自动 CodeLens 的晚到响应在 buffer 删除后可能触发无效 buffer
redraw，隔离测试已复现，因此 attach 时不自动请求。linked editing、on-type formatting 与 document
color 仅在服务器声明支持时启用；签名帮助在 `(` / `,` 后请求。注释使用原生 `gc`，无额外注释插件。
ui2 仍是实验接口，headless 可用性属于检查范围，不当作稳定保证。

## 主题、透明与数据

palette 唯一来源是 `aspects/appearance/appearance/onedark.nix`；高亮在构建期编译为同版 LuaJIT
bytecode，主题覆盖只使用 palette 派生色。视觉契约为单画布、圆角细边框、`transparent=false`：
透明度由 Kitty（`background_opacity 0.96`）承担，Neovim 只在 UIEnter/ColorScheme/VimResume 同步
OSC 11、退出/挂起恢复，细节见 [visual.md](visual.md) 与[功能 README](../aspects/dev/neovim/README.md)。
0.13 的标准组 `Dimmed` 映射为 muted 前景，`Added`/`Changed`/`Removed` 使用语义色；`previewpopup`
把 `:ptag`/`CTRL-W }` 预览变成共享圆角边框的浮窗，`scrolloffpad=1` 允许文件末尾的光标保持居中。

用户数据路径与格式不随重构改变：undo、shada、session、CodeCompanion history 都在原 `stdpath`
位置，会话命名、恢复、工具 buffer 过滤与多实例并发保护见功能 README 的 Runtime self-check。
`stdpath('data')/site` 下的 treesitter 目录只用于 health 识别（parser 实际由只读 `parser_runtime`
提供）。移除 feature 只删除包和托管的 init 链接，项目文件、历史、登录状态与 CodeCompanion 会话保留。

## 验证方式与边界

检查分为 11 个可单独构建的域，`neovim` 是汇总入口：

| 检查 | 覆盖 |
|---|---|
| `neovim-core` | 负向 selfcheck、7 条全新进程启动路径、运行期 selfcheck/actions 清单、空启动/首文件加载清单、`keymap_discovery`、normal/dev/reduced wrapper |
| `neovim-editing` | 文件安全、会话、文本编辑、原生多光标、Markdown 写作、Lua workspace、嵌入式/串口 |
| `neovim-completion` | 原生补全、AI 幽灵文本与插入契约 |
| `neovim-ui` | dashboard、panels/picker、outline、视觉表面 |
| `neovim-lsp` | 13-filetype 矩阵、9 个语言 samples、pinned server 集成、首文件 argv 路径、enabled config 清单、原生默认键审计、`:checkhealth vim.lsp` headless 白名单 |
| `neovim-integrations` | CodeDiff 与工作流接线 |
| `neovim-startup-budget` | 5 次独立 HOME/XDG 的空启动与首文件中位数断言与 JSON 报告，阈值与实测值见[加载层](#加载层) |
| `neovim-manifest` | Nix 插件/依赖清单断言、Lua spec↔payload 双向校验、每个测试文件都有域归属 |
| `neovim-health` | 全插件 `:checkhealth`：headless 只接受环境型 ERROR（kitty graphics、无 display/terminal/图像工具）与 sandbox WARNING 白名单，未知 ERROR/WARNING 失败；真实 UI 拒绝所有 ERROR（白名单与 README 同步） |
| `neovim-keymap` | 启动期全局映射快照（`tests/fixtures/keymaps.json`）对比、leader 前缀解析、`docs/keymap.md` 键位覆盖；懒加载后注册的映射按 owner 白名单登记 |
| `neovim-theme` | palette 派生断言（`Normal.bg`/浮窗/状态栏/诊断色/mode 组）、圆角边框、已删除组不回流、`ui/theme/` 无字面 `#rrggbb`；与 `palette-contrast` 互补。状态栏当前文件名 bold/bright、tabline 分支 cyan、诊断 virtual text/lines 用淡色斜体、cursorline 混合 0.68、dashboard 标题下细线，均为视觉层改动 |

汇总检查只是依赖这 11 个域；任一域可单独重跑（`nix build .#checks.x86_64-linux.neovim-<域>`）。
每条检查使用私有 HOME/XDG、无网络、pinned server；`selfcheck_capture.lua` 在 VIMINIT 前装载，
捕获 ERROR 通知、echo、autocmd/scheduled 异常、`:messages`、`v:errmsg`、setup 失败与 LSP 原始日志，
未知错误会让进程失败；负向 fixture 验证捕获机制本身。求值、构建、隔离 headless 与实机是不同证据
层级：headless 不能证明真实 Kitty graphics、实际模型请求、硬件调试或 Umbriel/kitty/tmux 的按键路径，
这些限制与待验项按原样保留。结构拆分（主题、状态栏、补全、会话、AI 面板）用同一份打包 wrapper
在隔离 HOME/XDG 下对比拆分前后的固定 artifact：`nvim_get_hl(0, {})` 全量高亮表、构建期
`generated_highlights` LuaJIT bytecode 的表语义、多 buffer/宽度下的状态栏渲染字符串、
completion/sessions/AI 面板公开接口的规范快照，以及 `:map`/autocmd/command 清单；判定标准是
字节语义逐字段相等（模块 `package.loaded` 只允许因拆分新增领域模块）。这类对比证明的是同一
wrapper 下的行为等价，仍不构成真实 Kitty 视觉或实机交互证据。私有 headless sway + 真实 kitty
的截图流程见
[operations.md 的隔离视觉验证](operations.md#隔离视觉验证)，属于本地集成证据而不是配置应用证据。
