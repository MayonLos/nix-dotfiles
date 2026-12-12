---
summary: 当前 Neovim 配置的完整现状盘点：版本、构建与加载、目录职责、插件清单、键位所有权、LSP/格式化/调试/AI/主题、校验体系与重构影响面
read_when: 重构 Neovim、替换插件或加载层、调整键位/主题/LSP，或需要快速建立当前实现的完整心智模型时
code: [aspects/dev/neovim]
checks: [neovim]
---

# Neovim 当前现状盘点

本文是重构前的事实基线：只描述当前实现，不替代各处的权威来源。版本与 API 以锁定源码为准，
用户键位以 [keymap.md](keymap.md#neovim-键位) 为唯一文档事实源，设计边界以 [neovim.md](neovim.md)
与[功能 README](../aspects/dev/neovim/README.md) 为准；发现矛盾时改本文或对应文档，并以源码修正。

## 1. 版本与产物

| 项目 | 当前值 | 来源 |
|---|---|---|
| 编辑器 | Neovim **0.13.0**（nixpkgs 26.11 的 0.12.7 recipe + 上游 v0.13.0 tag 覆盖） | `aspects/dev/neovim/package.nix` |
| Lua | 同 nixpkgs 的 `luajit`（LuaJIT 2.1） | 同上 |
| 插件根 | **45** 个配置根 = 44 个 manifest root + parser runtime | `plugins.nix`、`checks.nix` 计数断言 |
| 闭包 payload | **121** 个 = 46 roots + 73 parser/query 资源 + 2 implicit | `checks.nix` 清单断言 |
| lz.n 可寻址名字 | **48** | `mayon.generated.plugins.dependencyMap` |
| Treesitter | 33 个打包 grammar（`parsers.nix`）+ Neovim runtime 自带 c/lua/markdown/markdown_inline/query | `parsers.nix` |
| 打包 profile | `full`（闭包 3.66 GiB）、`minimal`（1.41 GiB，仅去掉 debug 工具闭包） | `package.nix`、`debug-tools.nix` |
| 入口 | 只支持 wrapper；Home Manager 另把 `~/.config/nvim/init.lua` 链到同一 config | `default.nix`、`package.nix` |

## 2. 构建与运行链路

1. `default.nix`（Den feature）安装 normal wrapper 与 `trash-cli`，链接 `~/.config/nvim/init.lua`，
   并断言已选择 appearance。
2. `package.nix` 是公开工厂，参数 `pkgs`、`palette`、`contributions`、可选 `nixOptions`、
   `profile`；返回 `normal`、`dev`、`configDir`。独立 flake 输出（`nix/outputs.nix`）调用同一工厂。
3. 构建期复制 `config/`，把 Nix 数据拆成四个确定性 Lua 段
   `lua/mayon/generated/{theme,plugins,languages,runtime}.lua`（每段 <8 KiB，生成器断言），
   再用锁定的 onedark 与 palette 把高亮编译成 `generated_highlights.lua`（LuaJIT bytecode）。
4. wrapper 通过 `VIMINIT` 把 config、generated 数据、parser runtime 加入 `runtimepath` 后
   `dofile(init.lua)`；设置 `NVIM_CONFIG_DIR`、`NVIM_NOTTYFAST=1`，前置 12 个 PATH 工具
   （`file`、`curl`、`tree-sitter`、`fd`、`ripgrep`、`lazygit`、`yazi`、`trash-cli`、`tmux`、
   `procps`、`wl-clipboard`、`sqlite`），关闭 Ruby/Python/Node/Perl provider。
   `dev` wrapper 只把 `NVIM_CONFIG_DIR` 改成 `--set-default`；`minimal` 只去掉 debug 工具闭包。
5. `init.lua` 做配置幂等与 runtimepath 去重后执行 `mayon.config.bootstrap.setup()`。

## 3. 启动编排

`config/bootstrap.lua` 的顺序（同步段）：

options → `vim._core.ui2.enable()` → theme → loader 注册全部 lz.n spec → Snacks 重命名保护 →
会话懒初始化与保存/恢复命令 → `:Urls`/`:UrlsBuffer` → scratch → ime → math preview（首次相关
filetype）→ 全局 keymaps → autocmds → extras → 最小状态栏。

`UIEnter` 的 scheduled 工作再安装完整 tabline/statusline、自动恢复会话，并触发
`User MayonVeryLazy`（edgy、smart-splits、which-key、tiny-inline-diagnostic、tiny-glimmer）。
空启动（无 UI、无文件）不加载 tabline/statusline/heirline、任何插件根或 `vim.lsp`。

## 4. 目录职责

```
aspects/dev/neovim/
├── default.nix        # Den 注册：安装 wrapper/trash-cli、链接 init.lua、断言 appearance
├── package.nix        # 公开工厂：wrapper、profile、PATH 工具、全局变量、runtimpath 接线
├── plugins.nix        # 唯一插件清单（attr/pkg/group/stage）与派生 dependencyMap/manifest
├── parsers.nix        # nvim-treesitter withPlugins grammar/query 选择与 runtime 去重
├── generated.nix      # 四个 generated 数据段 + 8 KiB 预算断言
├── debug-tools.nix    # full/minimal 的 debug 工具路径与版本
├── checks.nix         # 公开检查钩子：12 个域 + 聚合 neovim
├── patches/           # 上游补丁与 override 登记表
├── templates/         # 可选项目模板（如 OpenComputers .luarc.json）
└── config/
    ├── init.lua       # 幂等入口 + bootstrap
    ├── after/ftplugin/、ftplugin/、after/queries/、colors/、snippets/
    ├── lua/mayon/config/{bootstrap,options,keymaps,autocmds,loader}.lua
    ├── lua/mayon/plugins/*.lua     # 15 个域文件，只放 lz.n spec 数据
    ├── lua/mayon/features/         # 行为：completion/、sessions/、debug、fileops、…
    ├── lua/mayon/lsp/              # 生命周期 + servers/ + adapters/ + commands/
    ├── lua/mayon/ui/               # theme/、statusline/、panels/、pickers、dashboard…
    └── lua/mayon/{util.kinds}.lua  # 共享谓词/工具与补全 kind 图标表
```

Lua 侧 `lua/mayon` 当前 95 个文件、约 11 980 行；`plugins/*.lua` 只允许放 lz.n spec，
行为必须落在 `features/`、`lsp/`、`ui/`；`config/tests/` 54 个 Lua 文件（含测试基础设施）。

## 5. 加载层与预算

- **startup（wrapper 预加载，恰好 3 个）**：`lz-n`、`onedark-nvim`、`snacks-nvim`，外加
  无脚本的 parser/query runtime。
- **eager**：由事件自动加载，无需用户操作（devicons、rainbow、highlight-colors、
  tiny-inline-diagnostic、tiny-glimmer、flash、autopairs、conform、gitsigns、aerial、edgy、
  smart-splits、nvim-lint、todo-comments、which-key）。
- **lazy**：由 keys/cmd/ft 触发（oil、yazi、dial、codecompanion、minuet、codediff、neogit、
  trouble、lazydev、img-clip、render-markdown、vim-table-mode、grug-far、nvim-dap）。
- **explicit**：没有 lz.n spec，由 feature/UI 代码 `loader.pack()`（codecompanion-history、
  mini.diff、mini.sessions、mini.ai、nvim-surround、nvim-treesitter-context、
  nvim-treesitter-textobjects、nvim-jdtls、heirline、nvim-dap-view、nvim-dap-virtual-text、
  one-small-step-for-vimkind）。
- `loader.pack(name)` 只接受 `mayon.generated.plugins.dependencyMap` 中的名字：开发配置与测试
  未知名字直接报错，打包编辑器警告一次后跳过。
- 首文件加载：`.txt` ≤8 个插件根；`.lua` ≤10（多 lazydev）。原生补全在首次 `InsertEnter`
  安装；LSP 图在首个 filetype 命中 36 个已配置 filetype 之一的文档才初始化（`.txt` 不初始化）；
  conform/nvim-lint 在首个保存的 `BufWritePre` 注册；airals 由 toggle 键加载。
- 启动预算（`tests/measure_startup.sh`，5 次独立 HOME/XDG 中位数，沙箱无 LSP server）：
  空启动 ≤14 ms、首个 `.txt` ≤55 ms、首个 `.lua` ≤75 ms；最近一次检查实测中位数
  10.685 / 35.116 / 47.651 ms（`neovim-startup-budget` 报告）。
- 结构不变量（`tests/startup_inventory.lua`）：空启动 0 个插件根、`package.loaded` ≤88、
  autocmd ≤450、`:EditorStartup` 六字段；defer 列表（aerial/gitsigns/mini.ai/textobjects/
  context/conform/lint）保持惰性。

## 6. 插件清单（44 + parser runtime）

版本来自 26.11 锁定 nixpkgs；触发方式见 `config/lua/mayon/plugins/*.lua` 与第 5 节。

| 插件（版本） | 组 | 阶段 | 职责 / 触发 |
|---|---|---|---|
| `lz-n` 3.2.0 | core | startup | 插件加载器；wrapper 预载 |
| `onedark-nvim` 1.0.3 | core | startup | 主题基座；wrapper 预载 |
| `snacks-nvim` 2.31.0 | snacks | startup | picker/dashboard/通知/explorer/terminal/输入；预载 |
| `nvim-web-devicons` 0.100 | decorations | eager | 文件图标；BufReadPre/BufNewFile |
| `rainbow-delimiters-nvim` 0.12.0 | decorations | eager | 彩虹括号；BufReadPost |
| `nvim-highlight-colors` unstable | decorations | eager | 颜色字面量小色块；BufReadPost |
| `tiny-inline-diagnostic-nvim` unstable | decorations | eager | 行内诊断；`User MayonVeryLazy` |
| `tiny-glimmer-nvim` unstable | decorations | eager | 编辑反馈动画；`User MayonVeryLazy` |
| `flash-nvim` 2.1.0 | editing | eager | `s` 跳转；BufReadPre |
| `nvim-autopairs` 0.10.0 | editing | eager | 括号自动配对；InsertEnter |
| `conform-nvim` 9.1.0 | formatting | eager | 保存时格式化；BufWritePre |
| `gitsigns-nvim` 2.1.0 | git | eager | hunk 标记/操作；仓库内首文件 |
| `aerial-nvim` 4.0.0 | layout | eager | 符号大纲；toggle 键 |
| `edgy-nvim` 1.10.2 | layout | eager | 边缘栏；`User MayonVeryLazy` |
| `smart-splits-nvim` 3.0.0 | layout | eager | nvim/tmux 跨层窗口导航；VeryLazy |
| `nvim-lint` 05 | lint | eager | 异步 lint；BufWritePre |
| `todo-comments-nvim` 1.5.0 | utility | eager | TODO 高亮/搜索；BufReadPost |
| `which-key-nvim` 3.17.0 | utility | eager | 键位提示面板；VeryLazy |
| `oil-nvim` 2.16.0 | navigation | lazy | 目录编辑；`-`/`:Oil` |
| `yazi-nvim` 14.0.2 | navigation | lazy | Yazi 文件管理器；`␣fy` |
| `dial-nvim` 0.5.1 | editing | lazy | 数字/日期/布尔递增；`Ctrl+a/x`、`g` 前缀 |
| `codecompanion-nvim` 20.2.0 | ai | lazy | DeepSeek 聊天/内联/命令；`:CodeCompanion*`、`␣a*` |
| `minuet-ai-nvim` 0.10.0 | ai | lazy | DeepSeek FIM 幽灵文本；`:Minuet`/provider 切换 |
| `codediff-nvim` 4.0.8 | git | lazy | 工作区/文件/历史 diff 审阅；`:CodeDiff`、`␣g*` |
| `neogit` 3.0.0 | git | lazy | Git 操作 UI；`:Neogit` |
| `trouble-nvim` 3.7.1 | languages | lazy | 诊断/quickfix/loclist/TODO 列表；`:Trouble`、`␣x*` |
| `lazydev-nvim` 1.10.0 | lua | lazy | Lua LSP 的 Neovim 运行库补全；ft lua |
| `img-clip-nvim` 0.6.0 | markdown | lazy | 粘贴图片；`:PasteImage`、`␣n` 区 |
| `render-markdown-nvim` 8.14.0 | markdown | lazy | Markdown 渲染；ft markdown/codecompanion |
| `vim-table-mode` 4.8.1 | markdown | lazy | 表格编辑；ft markdown、`,tm/tr` |
| `grug-far-nvim` 1.6.78 | utility | lazy | 项目搜索替换；`:GrugFar`、`␣sr` |
| `nvim-dap` 0.10.0 | utility | lazy | 调试核心；首次 Debug 动作 |
| `codecompanion-history-nvim` | ai | explicit | 聊天历史；`loader.pack` |
| `mini-diff` 0.18.0 | ai | explicit | CodeCompanion 内联 review 接受/拒绝；`loader.pack` |
| `mini-sessions` 0.18.0 | utility | explicit | 会话序列化；`loader.pack` |
| `mini-ai` 0.18.0 | editing | explicit | `a/i` 文本对象（TS + 自定义）；`loader.pack` |
| `nvim-surround` 4.0.5 | editing | explicit | 环绕增删改；`loader.pack` |
| `nvim-treesitter-context` 1.0.0 | editing | explicit | 顶部上下文；`[c`、`loader.pack` |
| `nvim-treesitter-textobjects` | editing | explicit | TS 文本对象/移动；`loader.pack` |
| `nvim-jdtls` 0.2.0 | languages | explicit | Java LSP/DAP 适配；Java 项目 |
| `heirline-nvim` 1.0.8 | layout | explicit | 状态栏/tabline；UIEnter/首文件 |
| `nvim-dap-view` 1.3.0 | utility | explicit | DAP 侧栏；首次调试 |
| `nvim-dap-virtual-text` | utility | explicit | 调试内联值；首次调试 |
| `one-small-step-for-vimkind` | utility | explicit | Lua DAP adapter；首次 Lua 调试 |
| parser runtime（`nvim-treesitter`） | — | startup | 33 grammar + query，无运行时安装 |

补丁与 override（10 项）登记在 `patches/README.md`：Snacks 的 LSP coroutine 补丁、mermaid 探测/
文档、picker 回调、dashboard 幂等、norg 图片查询移除、rainbow health 替换、CodeCompanion/
history 的 Plenary 依赖收拢、GDB DAP detach 补丁。

## 7. 键位结构与所有权

Leader 为 Space（`␣`），localleader 为逗号；完整用户键位表在
[keymap.md](keymap.md#neovim-键位) 与调试键位小节，`neovim-keymap` 会用
`config/tests/fixtures/keymaps.json` 快照与 `docs/keymap.md` 覆盖交叉校验。重构时不要在本文件
重复映射表，改键位需同步：`config/keymaps.lua` 或对应 spec 的 `keys`、`docs/keymap.md`、
fixture、`tests/keymap_discovery.lua`（描述必须是英文动词开头且 ≤28 字符）与 which-key 分组。

- **which-key 分组**：`s` Search、`g` Git、`l` LSP、`d` Debug、`a` AI、`t` Terminal、`u` UI、
  `f` Files、`p` Project、`r` Run、`x` List、`m` Multicursor、`c` Code、`b` Buffers、`q` Quit、
  `n` Notes；另有 `␣␣`、`␣/`、`␣,` 三个直接入口。
- **所有权分层**：原生命令（`gc`、`gR`、`r`、`s` 之外的 Vim 默认、折叠/窗口/宏/寄存器、原生
  `Q`/`q=`/`gQ`/`zq`/`]C`/`[C` 多光标、`:Undotree`/`:DiffTool`/`matchit`）；插件映射
  （Flash `s`、smart-splits `Ctrl/Alt+h/j/k/l`、mini.ai `a/i` 系列、surround、dial、gitsigns
  hunk、Trouble、Aerial、Oil/Yazi、DAP F 键与 `␣d*`、CodeCompanion 内键位）；仓库自定义
  （`␣` 前缀全局键位、`␣m*` 多光标别名、`Ctrl+S` 保存、`␣uh` inlay hint、`␣qr` → `:restart!`、
  `␣gT` 双目录 diff、`␣rs` 串口、Markdown `,x/␣n` 区、TeX `,ll/␣n` 区等）。
- **终端层交互**：`Ctrl+h/j/k/l` 与 `Alt+h/j/k/l` 由 smart-splits 与 tmux 的 pane-local
  `@pane-is-vim` 协作；Mango 桌面键位不在 Neovim 范围，见 [keymap.md](keymap.md)。
- **插入模式契约**：`Tab` 依次为“接受整条 AI 幽灵文本 → 原生片段跳转 → 缩进”，
  `Ctrl+y`/`Enter` 确认菜单项（Enter 未选择则换行），`Ctrl+n/p` 选择，`Ctrl+e` 关菜单，
  `Ctrl+Space` 原生 LSP 补全，`Ctrl+→`/`Alt+l` 接受 AI 一个词，`Esc`/`Ctrl+]` 拒绝幽灵文本。

## 8. LSP、格式化与 lint

- **LSP server（18 个内置 + 2 个 PATH 可选）**：`basedpyright`、`bashls`、`clangd`、`cmake`、
  `cssls`、`dockerls`、`html`、`jdtls`、`jsonls`、`lua_ls`、`marksman`、`matlab_ls`、`nixd`、
  `ruff`、`taplo`、`texlab`、`ts_ls`、`yamlls`；可选 `rust_analyzer`、`gopls`（仅当 PATH 存在）。
- **门控 filetype（36 个）**：bash,bib,c,cmake,cpp,css,cuda,dockerfile,go,gomod,gotmpl,gowork,
  html,java,javascript,javascriptreact,json,jsonc,less,lua,markdown,matlab,nix,objc,objcpp,
  plaintex,python,rust,scss,sh,templ,tex,toml,typescript,typescriptreact,yaml。
- **server 侧自定义**：`clangd`（背景索引、clang-tidy、LSP 3.17 position encoding、ARM
  `--query-driver` 白名单、compile_commands 约定）、`nixd`（注入 flake/nixpkgs 路径与空 options
  seed）、`lua_ls`（项目 `.luarc` 优先、LuaJIT 运行时、vim/Snacks 作用域）、`ruff`（诊断与
  import 动作、不重复接 nvim-lint）、`marksman`、`texlab`（构建/正向搜索/清理命令与可选保存
  构建）、`matlab_ls`、`yamlls`、`jdtls`（每项目 hash workspace、过滤后的 Java debug/test
  bundles）。
- **格式化（11 个 filetype）**：bash/sh→shfmt，c/cpp→clang-format，java→google-java-format，
  lua→stylua，matlab→LSP fallback，nix→nixfmt，python→ruff_organize_imports+ruff_format，
  tex→latexindent，toml→taplo。
- **lint（3 个）**：bash/sh→shellcheck，lua→luacheck。
- **能力策略**：CodeLens 默认关闭（`␣uL` 按需）、inlay hints 默认关闭（`␣uh`）、linked
  editing/on-type/document color 仅在 server 支持时启用、签名帮助在 `(`/`,` 后请求、注释用原生
  `gc`。

## 9. 补全与 AI

- **原生补全**（无 blink.cmp）：`features/completion/{init,menu,accept,ai,ui}.lua`；LSP 菜单、
  文档/signature 面板、C++ 仓库片段（`snippets/cpp.json`，`Ctrl+x Ctrl+u`）、路径补全；
  注释/大文件不触发；状态消息隐藏；修改/接受契约由 `neovim-completion` 检查。
- **AI 三层**：CodeCompanion（DeepSeek HTTP 聊天、内联改写、中文 prompt library、history）；
  Minuet（DeepSeek FIM 幽灵文本）；Copilot（原生 `vim.lsp.inline_completion`）。三者只出幽灵
  文本、不进补全菜单；菜单打开时隐藏幽灵文本；provider 循环 Copilot → DeepSeek → off
  （`␣au`/`␣ua`/`:AICompletion`）。
- **凭据与网络**：DeepSeek 只读运行期 `DEEPSEEK_API_KEY`；Copilot 用
  `:LspCopilotSignIn`/`:LspCopilotSignOut`，不读取/迁移既有凭据；ACP 预设隐藏，Claude/Codex/
  Sidekick adapter 未安装；离线检查不发起模型请求。
- **内联 review**：CodeCompanion inline diff 由 `features/cc_minidiff.lua` 桥接 mini.diff；
  接受保留未保存内容、拒绝还原；`␣gd` 打开 CodeDiff 做工作区审阅。
- **AI 面板**：`ui/panels/ai.lua`；winbar 只显示当前 adapter/模型与密钥配置状态，无 provider
  tabs；聊天为按宽度重算的浮窗（上限 100 列）。

## 10. 调试

- 工具闭包由 `debug-tools.nix` 注入（GDB+DAP patch、codelldb、probe-rs、debugpy Python、
  jdtls/JDK、Microsoft Java debug/test bundles）；`minimal` profile 不含这些，debug 入口提示
  缺少 profile 而不是启动未配置 adapter。
- adapter：C/C++（GDB DAP / probe-rs / remote）、Rust（codelldb）、Python（debugpy）、
  Lua（one-small-step + `DebugLuaListen`）、Java（jdtls + Java test bundles）。
- DAP view 七个 section；`␣d*` 与 F5/F9/F10/F11/Shift+F11/Shift+F5 键位完整表见
  [keymap.md](keymap.md#调试键位)；probe-rs 是唯一会写硬件的入口，需用户选择并确认。
- `tests/debug.lua`/`debug_gdb.lua`/`java_debug.lua` 只覆盖适配器接线与 prompt 校验，硬件行为
  不属于 headless 证据。

## 11. 主题与 UI

- **构建期高亮**：palette 唯一来源 `aspects/appearance/appearance/onedark.nix`；高亮编译为同版
  LuaJIT bytecode；主题模块按域拆在 `ui/theme/{core,statusline,floats,pickers,diagnostics,
  markdown,ai,compat,terminal}.lua`，只允许 palette 派生色。
- **视觉契约**：单画布、圆角细边框、`transparent=false`（透明度由 Kitty `background_opacity
  0.96` 承担）；Neovim 只同步 OSC 11；0.13 标准组 `Dimmed`/`Added`/`Changed`/`Removed` 已映射；
  `previewpopup` 把预览窗做成共享边框浮窗；`scrolloffpad=1` 允许 EOF 居中。
- **UI 模块**：`ui/statusline/`（heirline 组件树 + AI/诊断缓存）、`ui/tabline.lua`、
  `ui/dashboard.lua`（居中 60 列、Recent Projects/Files/Actions）、`ui/pickers.lua`（Snacks
  底部 workbench、宽屏右侧预览、窄屏堆叠）、`ui/panels/`、`ui/floats.lua`、
  `ui/notifications.lua`、`ui/whichkey.lua`、`ui/outline.lua`、`ui/terminal.lua`、
  `ui/extras.lua`、`ui/icons.lua`、`ui/motion.lua`、`ui/search.lua`、`ui/text.lua`、
  `ui/workspace.lua`、`ui/debug.lua`。
- **0.13 原生替代**：ui2（`vim._core.ui2.enable()`）接管命令行/消息；原生 Progress 接入
  statusline；原生多光标（Q/q=/gQ/zq/]C/[C/g<C-A>/v Q/<C-LeftMouse>，`␣m*` 别名，`<C-l>`
  留给窗口导航）；`:restart!`/`:Undotree`/`:DiffTool`/matchit 直接使用 runtime。

## 12. 自写行为模块（features/）

| 模块 | 职责 |
|---|---|
| `ai_completion.lua` | Copilot/DeepSeek/off 单 owner 切换、幽灵文本接受/拒绝/轮换、PUM 互斥 |
| `cc_inline_indicator.lua` | CodeCompanion 内联状态指示 |
| `cc_minidiff.lua` | CodeCompanion inline diff ↔ mini.diff 接受/拒绝桥 |
| `completion/` | 原生补全菜单、接受契约、AI 桥、文档/signature UI |
| `debug.lua` | nvim-dap 配置、按 filetype 选择 launch、probe-rs/remote 入口 |
| `diagnostic_panel.lua` | 快速修复面板与 palette 更新 |
| `embedded.lua` | 嵌入式/串口（tio）、ARM query-driver 与 MP157 SDK 支持 |
| `fileops.lua` | 重命名/移动/回收站、路径安全、跨实例保护、picker 动作 |
| `folds.lua` | LSP 优先、TS fallback、折叠摘要 |
| `ime.lua` | Fcitx5 按编辑模式切换中/英，Prose buffer 记忆状态 |
| `java_debug.lua` | Java 测试/调试入口 |
| `lua_workspace.lua` | 托管 Lua 配置根与 lazydev/lua_ls 协作 |
| `math_preview.lua` | 光标下 LaTeX 公式的 live PNG 预览（复用 Snacks 渲染/缓存） |
| `oil.lua` | Oil 文件操作守卫与集成 |
| `scratch.lua` | 持久 scratch buffer |
| `sessions/` | 按 cwd/分支命名、保存过滤工具 buffer、mtime 跨实例保护、直接 source 恢复 |
| `tasks.lua` | justfile/Make/package.json/flake apps 任务发现与执行 |
| `urls.lua` | 从目录/buffer 提取 URL（CJK/标点边界处理） |

仓库自定义命令：`:EditorStartup`、`:EditorStatus`、`:AICompletion`、`:Urls`/`:UrlsBuffer`、
`:DebugLuaListen`、`:ImagePreview`、`:Texlab{Build,ForwardSearch,Clean,ToggleBuildOnSave}`；
插件命令与原生 `:Undotree`/`:DiffTool` 按需使用。

## 13. 校验体系

聚合 `.#checks.x86_64-linux.neovim` 依赖 12 个域，均使用私有 HOME/XDG、无网络、pinned server：

`neovim-core`（负向 selfcheck、7 条启动路径、运行期 mapping/command 清单、`keymap_discovery`、
wrapper 模式）、`neovim-editing`（文件安全、会话、原生多光标、Markdown、Lua workspace、嵌入式）、
`neovim-completion`、`neovim-ui`、`neovim-lsp`（13-filetype 矩阵、9 个语言 sample、enabled
config 清单、原生默认键审计）、`neovim-integrations`（CodeDiff/debug/Java）、
`neovim-startup-budget`、`neovim-manifest`（Nix payload/计数/测试归属双向校验）、
`neovim-health`（全插件 `:checkhealth` + 白名单）、`neovim-minimal`、`neovim-keymap`
（启动映射快照、leader 解析、`docs/keymap.md` 覆盖）、`neovim-theme`（palette 派生、圆角、
无字面颜色）。

测试基础设施：`tests/selfcheck_capture.lua` 捕获 ERROR 通知/echo/autocmd/scheduled 异常/
`:messages`/`v:errmsg`/LSP 原始日志，未知错误失败；`tests/run.lua` 统一 runner；
`tests/fixtures/keymaps.json` 是启动映射快照；`neovim-manifest` 校验 49 个测试文件均有域归属。

## 14. 数据、所有权与边界

- 编辑器、插件、parser、语言 server 全部来自锁定 nixpkgs；运行期不下载、不安装、不自更新，
  不使用 lazy.nvim、vim.pack、mason 或 `:TSInstall`。
- 用户数据保留在原 `stdpath`：undo、shada、session、CodeCompanion history；feature 移除只删除
  包和托管 `~/.config/nvim/init.lua` 链接。
- Neovim 配置包写入：`~/.config/nvim/init.lua`（HM 链接）；generated 数据与 parser runtime 在
  store 中，不写用户目录。
- 已知限制：ui2 是实验接口；Kitty graphics、真实模型请求、硬件调试、Mango/kitty/tmux 实际按键
  路径属于实机证据，不由 headless checks 覆盖；`nvim_win_set_width` 仍是 0.13 弃用 API（尚未
  迁移到 `nvim_win_resize`，见 `plugins/layout.lua`）；`<C-l>` 保留给窗口导航，原生多光标清空
  由 `␣mc` 提供。

## 15. 重构影响面清单

| 改动 | 必须同步 |
|---|---|
| 增删/替换插件 | `plugins.nix` entry（attr/pkg/group/stage）、`lua/mayon/plugins/*.lua` spec、`mayon/ui/theme/compat.lua` 组、manifest 断言（45/44、121、48）、`patches/README.md`（若 patch）、对应域 tests |
| 改加载阶段/触发 | source check 的 `startup_inventory.lua` 预算与 defer 列表、`pluginSet` 派生数据、首文件根数（8/9）、`neovim-startup-budget` 阈值 |
| 改键位 | `config/keymaps.lua` 或 spec `keys`、`docs/keymap.md`、`tests/fixtures/keymaps.json`、`keymap_discovery.lua`（英文动词 desc ≤28 字符）、which-key 分组、`keymap_export.lua` 的 deferred 白名单 |
| 改 LSP/语言 | `aspects/dev/languages` contributions、generated languages 数据、`lsp/servers/<server>.lua`、enabled 清单 18 + optional 2、filetype gate 36、`neovim-lsp` |
| 改主题/视觉 | `ui/theme/*`（palette 派生、无字面颜色）、`palette` 源、`neovim-theme`、`gtk-qt-theme`/`palette-contrast` 相关契约 |
| 改 wrapper/构建 | `package.nix` 参数契约（`nix/outputs.nix`、`default.nix`、checks 调用方）、dev/minimal parity、PATH 工具表、闭包尺寸记录 |
| 改 generated 数据 | `generated.nix` 四段拆分与 8 KiB 预算；调用点不得 require 未使用段 |
| 改测试/域 | `checks.nix` 的 `domainTests` 单一来源、`tests/manifest.lua` 覆盖、`docs/neovim.md` 检查表 |
