---
summary: One Dark 配色令牌、用色规则、字体和桌面现行尺寸
read_when: 调整任何界面的颜色、字体、圆角、间距、透明度或动效
code: [aspects/appearance/appearance/onedark.nix, aspects/desktop/mango-session/mango.nix, aspects/desktop/noctalia-shell/noctalia.nix, aspects/desktop/noctalia-shell/services.nix, aspects/desktop/session-support/gtk.nix, packages/mayon-tui/crates/ui]
checks: [palette-contrast, palette-invariants, gtk-qt-theme, unified-noctalia-session, mayon-tui, bilitui]
---

# 视觉规范

**颜色的唯一来源是 `onedark.nix`。** 数值以源码为准：本文记录语义与 2026-12-02 全量核对时的现值。
所有应用固定深色，不从壁纸取色，不新增源色；派生色只由源色和透明度混合得到。

用户偏好：One Dark、低饱和、下划线指示、简洁；2026-12-02 起桌面层在保持这一基线的前提下加入克制的玻璃材质（半透明表面、细节阴影、更大圆角），但仍不叠高饱和整块底色。不要高饱和整块蓝底、紫粉配色和 Tokyo Night；不要复杂的 IDE 式布局。技术标签（布局名、键名、模式名）保持英文。

## 颜色令牌

| 令牌 | 色值 | 语义 |
|---|---|---|
| bg | `#1e2228` | 默认背景 |
| deep | `#181b20` | 终端、代码阅读面、侧栏 |
| surface | `#272c33` | 背景参考；Rust TUI 不填充，桌面浮层/工具栏使用 |
| selection | `#323843` | 分隔线、滚动条轨道；Rust TUI 不作选中填充 |
| brightFg | `#d7dae0` | 正文、标题、输入 |
| fg | `#abb2bf` | 次级信息 |
| muted | `#828a95` | 辅助灰字、AI 幽灵文本 |
| border | `#5c6370` | 分隔和描边，不用于需要阅读的文字 |
| blue | `#61afef` | 焦点线、短选中标记、函数 |
| cyan | `#56b6c2` | 类型、信息图标 |
| purple | `#c678dd` | 特殊模式小图标，不作正文或大片背景 |
| green | `#98c379` | 成功、字符串 |
| orange | `#d19a66` | 数字、常量 |
| yellow | `#e5c07b` | 警告 |
| red | `#e06c75` | 错误图标、删除标记 |
| black | `#0e1013` | 阴影、遮罩 |

## 用色规则

- 正文统一 brightFg，次级用 fg。选中态是 blue 短标记加 brightFg/加粗文字，不填底色、不铺整块蓝。
- Noctalia shell 和登录器 greeter 的 Material `primary` 是 `blue` 与 `fg` 的 60/40 混合（`lib/color-mix.nix` 的 ratio 0.4 是 fg 权重；同色相、低饱和），用于启动器选中行、控制中心开关、滑块等大面积填充。实测它压 bg 约 6.96:1、压 surface 卡约 6.12:1，`on_primary` 黑字压它约 8.30:1，因此只用于大字号/填充，不承担正文。一等焦点蓝留给 GTK/Qt/Firefox 焦点线、顶栏当前工作区（直接取 `blue` token）和 shell/greeter 的 `secondary` 焦点环。
- 红、紫只做标记，错误句子正文仍用 brightFg。状态要配文字或符号，不只靠颜色。
- 对比度门槛：正文 ≥7，次级 ≥4.5。muted 在 surface 和 selection 上不达标（4.03、3.38），border 不能作文字。`palette-contrast` 检查负责校验。
- 半透明只用于桌面壳层的“玻璃”表面，且必须同时满足：有 1 px 中性描边或阴影定义边缘、正文区不透明度 ≥0.88。通知/OSD 卡片 0.90，浮动面板按 Noctalia `transparency_mode = "soft"`（面板 0.80、卡片 0.88）。文字不直接压在低不透明度大面积填充上。

## 字体

| 用途 | 字体 |
|---|---|
| 桌面、控件 | Inter，中文回退 Noto Sans CJK SC |
| 代码、终端、读数 | Maple Mono NF CN（Kitty 11 pt） |
| 阅读衬线 | LXGW WenKai Screen |

图标 WhiteSur-dark（蓝色文件夹），光标 Bibata-Modern-Ice 24。正文 14/400，标签 14/500，标题 16/600、20/600；GTK/Qt 10.5 pt 对应 14 逻辑 px。

## 现行尺寸（逻辑 px）

| 项目 | 值 | 位置 |
|---|---|---|
| Mango 边框 / 圆角 | 2 / 18。未聚焦描边用 border，聚焦用 blue。单个平铺窗口和浮动窗口同样保留；只有 monocle 这个整屏堆叠布局去掉边框、圆角和间距 | `mango.nix` |
| 间距 内 / 外 | 12 / 18。单个平铺窗口同样保留（`smart_gaps = 0`），只有 monocle 去掉间距 | `mango.nix` |
| 动画 开 / 关 / 移动 / tag / 焦点 | 220 / 180 / 180 / 280 / 120 ms。开合都是 zoom，起止比例 0.92。开窗透明度从 0 到 1，关窗从 1 到 0。工作区切换是横向滑入。焦点时长只插值边框和 dim | `mango.nix` |
| 非焦点 | 不透明，dim 为 black 的 0x20。浮动窗阴影 size 20、blur 34、下移 11 | `mango.nix` |
| 顶栏 | Noctalia 高 34，**悬浮单条长岛（single pill）**：`background_opacity` 0.94 的 surface 底、1 px `outline_variant` 描边、`margin_edge` 6 / `margin_ends` 200、圆角 17、padding 16，无胶囊、无阴影、无 blur 区域；左侧工作区编号（当前 blue、占用 brightFg、空 on_surface 且 Noctalia 对未占用编号再降权，靠颜色层级区分、无下划线）、最小化计数（`hideclients` 插件，eye-off + 数量，muted，0 时隐藏）与窗口标题（沿用 Noctalia `active_window` 的 80/260 px 像素上限，不按字符截断）；右侧托盘、网络、电池、CPU/MEM、通知、控制中心与 `%m月%d日 %H:%M` 时钟 | `noctalia-shell/noctalia.nix` |
| 搜索 | Noctalia launcher 面板居中，不画应用图标；`Alt+Space` | `noctalia-shell/noctalia.nix` |
| 面板 | Noctalia 浮动/附着面板统一 `transparency_mode = "soft"`（Mango 下拿不到 shell 合成器模糊，所以不用 `glass`）：浮动面板底 0.80、卡片 0.88，1 px outline、阴影开启；`corner_radius_scale` 1.0，`shell.shadow` alpha 0.55、向下 | `noctalia-shell/noctalia.nix` |
| 通知 | Noctalia 通知卡片：右上、`background_opacity` 0.90、1 px 边框、不显示倒计时进度线（否则整条边框会被强调色覆盖）；可见条数由屏幕空间决定（未设 `max_visible`） | `noctalia-shell/noctalia.nix` |
| OSD | Noctalia 音量/亮度/麦克风胶囊：底部居中（`bottom_center`，`offset_y` 48），`background_opacity` 0.90、1 px 边框，避开右上通知；锁定键提示由合成器 IPC 转发 | `noctalia-shell/noctalia.nix` |
| 壁纸 | Noctalia 绘制当前壁纸，背景色 bg；默认图由 appearance 提供。壁纸面板浏览 `~/Pictures/Wallpapers`：`managed/` 为 18 张内置图（16 张 PNG 合计 65.6 MiB），`local/` 归用户 | `noctalia-shell/noctalia.nix` |
| 锁屏 | Noctalia 锁屏覆盖层，`blurred_desktop` 截图 + 自身模糊（`blur_intensity` 0.75）与 surface 色调（`tint_intensity` 0.42），认证走登录 PAM 栈 | `noctalia-shell/services.nix` |

## 启动与登录

**Plymouth 启动画面**使用仓库自己的 `onedark` 主题（`aspects/hardware/legion-laptop/plymouth/`，stock `two-step` 插件）：
背景由 deep `#181b20` 渐变到 bg `#1e2228`；旋转弧与进度条前景 blue `#61afef`，进度条轨道 selection `#323843`（420×5，垂直位置约 62%）；`NixOS` 字标 brightFg `#abb2bf`；Plymouth 文本用 DejaVu Sans 14（标题 24）。无 appearance palette 的宿主回退上游 `bgrt`。

**Noctalia 登录屏**（现行可见路径）：模糊壁纸 blur 0.8、surface tint 0.45，`corner_radius_scale` 1.0，时钟 56/15 px；palette 不变（primary = mix(blue, fg, 0.4)，secondary = blue）。**gtkgreet 回滚路径**：背景叠 `alpha(deep, 0.5)` → `alpha(black, 0.35)`@55% → `alpha(black, 0.7)` 的暗角，面板 border alpha(border, 0.9) + inset 高光 alpha(brightFg, 0.08)，时钟 64 px/300，输入焦点环 alpha(blue, 0.18)，按钮 hover = mix(blue, brightFg, 0.2)，transition 120 ms。

systemd-boot 本身没有主题能力：保留 `timeout=0`、`consoleMode=max`、`editor=false`；console 字体 `ter-v32n` 与 `quiet`/`loglevel` 不变，systemd-boot/早期 console 主题化记为已知 gap。

**应用级 One Dark token bridge**：Firefox、Thunderbird、Vesktop、Zotero、Obsidian、Thunar、VS Code 等把上游应用自己的颜色变量映射到上述角色，而不是逐控件硬编码色值；派生透明度/混合只用 `color-mix()`，palette 仍是唯一色源。各 feature README 记录具体 token 与种子/激活边界。

## TUI（mayon-ui）

Rust TUI（`packages/mayon-tui` 与 `bilitui`）共用 `packages/mayon-tui/crates/ui` 设计系统：整屏 `Color::Reset` 画布继承 Kitty 的 One Dark 背景与 0.96 透明度，**任何组件都不填充背景、也不画带底色的卡片矩形**；内容按“桌面小节”组织：第一行是内联标题（聚焦 `brightFg`、非聚焦 `fg`；计数在标题行右端 `muted`），下一行是全宽 `SELECTION` 细分隔线，正文在标题 + 分隔线之下，四边统一预留 1 格 inset，所以聚焦与否正文位置完全不变。**焦点层级**：只有当前面板画 1px 圆角 `BLUE` 描边（内部仍是画布），非聚焦面板不画边框；单面板页面（ports、keys、docker 各页、serial、voice、bilitui 等）不画任何框，只用蓝色 `▎` 与亮字表示选中；聚焦面板正文/标题 `BRIGHTFG`，非聚焦面板正文/标题 `FG`、次要文字 `MUTED`（画布即 `DEEP` 级深色，`MUTED` 在其上 ≥4.5:1）。**选中行不填充**：聚焦面板用蓝色 `▎` + `BRIGHTFG` 加粗文字，非聚焦面板只用 `MUTED ▎` + `FG` 文字；滚动条只染字元前景（track `SELECTION`、thumb 聚焦 `BLUE` / 非聚焦暗蓝），不打底色。**状态色只做小面积**：强色用于 1 格符号，状态词、延迟数字、超时/错误文字与流量数字用 `dim(tone) = mix(tone, FG, 0.6)`（在 `DEEP`/`BG`/`SURFACE` 上均 ≥4.5:1），超时写作 dim red 的 `×` + muted 的 `超时`。**浮层无底色**：`Clear` 后只画单层圆角 tone 描边，标题内联在顶边上，正文左右各 1 格 padding、末尾 hint 右对齐 `FG`；对话框高度收紧为正文行数 + hint + 2 条边框（不留多余空行），`scroll_dialog` 同规则并 clamp；输入浮层用蓝色 `▏` 标记 + 蓝色下划线值 + 真实光标表示焦点，不填充输入域。顶部是标题 + 下划线导航（当前项蓝色编号 + brightFg 文本）与右对齐上下文，底部一条快捷键栏，通知在右下。最小 72×18，<100 列隐藏编号与上下文，窄屏由各页隐藏次要列。`card_surface`/`field_surface`/`selection_fill` 等填充派生色已删除；组件与行为以 `crates/ui/src/shell.rs`、`widgets.rs`、`modal.rs`、`theme.rs` 为准（`checks.mayon-tui`、`checks.bilitui` 覆盖构建与测试）。

## 顶栏与面板材质

顶栏是**悬浮单条长岛（single pill）**而不是横贯全屏的玻璃条，也不是逐组胶囊：一条 34 px 高的圆角长岛，`background_opacity` 0.94 的 One Dark surface 底、1 px `outline_variant` 描边、`margin_edge` 6、`margin_ends` 200、圆角 17，无投影、无胶囊、无 composer/layer blur。0.94 的面板保证正文 brightFg 在纯白壁纸附近仍远高于 7:1、次级 fg 高于 4.5:1；长岛外露出的壁纸是清晰的，所以不存在此前的“矩形模糊带”，也不产生胶囊之间的碎片感。浮层保持原有可读性：Mango 0.19.7 没有 ext-background-effect-v1，Noctalia 无法为它们发布模糊区域，所以浮动面板用 `soft`（面板 0.80、卡片 0.88），通知/OSD 卡片 0.90，并全部保留 1 px 中性描边和 shell 阴影。

## 模糊

Mango 只对选中的透明客户端窗口（kitty 与终端/scratchpad 家族）开模糊；Noctalia 的所有 layer 面（顶栏、面板、OSD、通知、锁屏）都是 `no_blur:1`。此前的例外（`^noctalia-bar-.*$,no_blur:0`）会在栏下留下与模糊底缓存范围不一致的矩形边界，已随顶栏改为悬浮单条长岛撤掉；`blur_layer`/`blur_optimized` 保留给未来的 layer 需求，但当前没有 layer 消费者。Noctalia 的 `compositor_blur` 设回 `false`，因为 Mango 0.19.7 没有 ext-background-effect-v1。

Mango 模糊参数取 `blur_params_radius = 7`、`blur_params_num_passes = 2`：radius 只改采样偏移、不增加 tap 数，几乎免费；pass 数才是核显（本机 eDP 由 Intel iGPU 驱动）的成本乘数，所以从 2 不再升到 3；kitty 等透明窗口复用同一套参数。壁纸由 Noctalia 绘制，layer 壁纸面自身仍按 `no_blur:1` 不参与 Mango 层模糊。

## 实现边界

配置接口按锁定的 Mango 源码核实，不虚构字段。Mango 没有的能力才打局部补丁（`mango/*.patch`），每个补丁必须有构建期检查，上游升级时失败而不是静默退化。窗口的边框、圆角、焦点描边与浮动阴影只由 Mango 绘制；X11/Wayland 客户端不得再自带窗口阴影边距，`gtk3.css` 因此把 GTK3 `decoration` 节点的阴影、边框与内边距清零，否则 CSD 客户端（Firefox）的 toplevel 表面会大于 xdg 窗口几何，Mango 裁切后四角露出方块状深色阴影。锁屏、壁纸渲染和 GTK/Qt 主题现在都由独立组件或 HM 静态文件提供，不依赖桌面 shell 生成。旧版完整规范（含 TUI 外观细节、Firefox、Thunar、Fcitx 的设计依据）归档在 [history/README.md](history/README.md)（原文 `visual-design-2026-10-30.md`），其中数值可能已过时。
