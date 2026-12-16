---
summary: 已安装软件的去留决定、理由和备选方案
read_when: 想新增、替换或删除软件之前
code: [aspects/default.nix, aspects/apps]
checks: []
---

# 保留应用逐项评估与补充候选

软件取舍记录，首次核对于 2026-10-18，之后逐项更新；具体日期以 Git 历史为准。依据是源码、`flake.lock` 与官方文档，未做应用间性能基准。自写工具的去留见 [tools.md](tools.md)。

## 建议先看这些

| 优先级 | 项目 | 建议与条件 |
|---|---|---|
| 已装 | Zotero Connector / uBlock Origin | 2026-11-27 起由 Firefox 策略 `force_installed` 强制安装（首次启动联网下载签名 XPI）；对应旧“缺失推荐”两条已落地。 |
| 已定归档 | File Roller | GTK4 归档 GUI，Thunar TAP 固定其可执行路径；替换旧 Xarchiver。 |
| 已修改 | `pavucontrol` | 由 `session-support` 安装，可从启动器打开并按浮窗规则显示；用于精细调节。音量键负责日常调节，顶栏不放音量图标。 |
| 已修改 | Discord → Vesktop | 用户确认替换；使用 stable 包及系统 Vencord，Wayland/PipeWire 接线已构建，实际分享待验。 |
| 按需 | 跨设备同步、远程开发 | 有第二台设备/服务器后，再选 Syncthing、Remote-SSH、Tailscale；不提前把所有服务打开。 |

固定方向继续沿用：Umbriel 桌面、Kitty + tmux、One Dark、原生 Lua + Nix 管理 Neovim 插件、混合工具链、Den 实体与绑定。本文不重新打开这些选择。

## 日用桌面

仓库入口：[应用清单](../aspects/default.nix)、[应用模块](../aspects/)、[MIME 与图片配置](../aspects/apps/media/images.nix)、[Umbriel 配置](../aspects/desktop/umbriel-session/home.nix)。

| 应用 | 判断 | 更优解、收益和代价 |
|---|---|---|
| Firefox | 保留，完整 One Dark chrome | 受管深色策略与界面接线保留；`userChrome.css` 通过 Firefox 161 design-system token bridge 统一 toolbox/标签/侧栏/地址栏/菜单/下载/扩展面板，`userContent.css` 覆盖 about:preferences/addons/config/logins/downloads/profiles/support 等内页（网站保留自身颜色）。没有证据支持为优化而换浏览器；迁移会重做扩展、登录和界面。 |
| Google Chrome | 用户决定删除 | 包与 `chrome` feature 已从配置移除。Firefox 仍是默认浏览器。 |
| QQ | 保留当前包与 wrapper | PipeWire、Wayland、输入法及桌面入口已有处理。26.11 通道自带的 3.2.34 CDN 对象已被 QQ 删除（签名 URL 返回 404），宿主在 `nix/pkgs.nix` 用同一签名配方覆盖到 3.2.35 源；官方 Linux 包仍维护，但换包装不等于解决当前 Nix 兼容问题。 |
| 微信 Linux | 已替换 UOS | 使用 26.11 stable 官方版 4.1.13.29；按锁定 AppImage/FHS wrapper 保留官方后端探测，登录、中文输入及剪贴板待实机回归。旧数据保留。 |
| Vesktop | 已替换 Discord；已接入 One Dark | 用户确认使用系统 Vencord；锁定包包含 PipeWire/venmic，Wayland wrapper 跟随会话环境。One Dark 通过 Vencord QuickCSS 的受管标记块注入（`aspects/apps/communication/vesktop.nix`，仅写已有 `~/.config/vesktop/settings/quickCss.css`，尊重显式 `useQuickCss: false`，不创建 profile、不改 `settings.json`）；Discord 新版 token 仍随上游变化，未映射的 token 保留 Discord 深色默认值。实际音频与屏幕分享仍待验证，Discord 数据保留。 |
| 原生 mayon-clash | 保留 | Mihomo service + TUN 覆盖整机应用，TUI 管理订阅、节点和设置。 |
| Luciole | 保留（默认 GUI 文件管理器） | Noctalia 家族的原生 Wayland 文件管理器（C++23/OpenGL ES，无 Qt/GTK），负责默认 `inode/directory` 与 portal Open/Save 对话框；大目录性能、grid/list/Miller、tabs/split、归档、SFTP/SMB/WebDAV 与预览。由 nixpkgs 26.11 按源码构建，跟随本仓库 nixpkgs。 |
| Thunar | 保留为次级/FileManager1 回退；已补 One Dark 紧凑界面 | GUI 拖放、GVFS、缩略图及自定义菜单有独立价值；`finder.css` 统一 34px 工具栏/28px 按钮、13px 行、侧栏蓝色左标记选中、紧凑表头/状态栏与更细滚动条。换 Dolphin 要迁移菜单、快捷键、终端及 MIME，未发现足够收益。 |
| Yazi | 保留 | 终端文件管理、Git/文档预览和 Kitty 图像与 Thunar 互补。换 lf/ranger 要重写插件与预览，不是现成精简。 |
| Swayimg | 保留，已迁移到 5.7 Lua 配置 | nixpkgs 26.11 提供 **5.7**，配置由 Home Manager `programs.swayimg.initLua` 写入 `~/.config/swayimg/init.lua`；保留 One Dark 背景/字体、gallery 缩略图、信息浮层、旋转/缩放键位，以及经单引号转义后调用 trash/copy/GIMP helper 的删除与外部动作。 |
| mpv | 保留，One Dark uosc 深化 | 现有 Anime4K、Vulkan、NVDEC、字幕和播放脚本值得保留；uosc 菜单/悬停栏改为 surface 浮层（1px 中性描边、10px 圆角），面板底色与选中标记来自 palette。更有价值的是按内容/电池状态使用不同播放 profile，避免始终启用高成本 shader；收益需实测。 |
| mark-shot | 保留，上游源码 + 仓库补丁 | 框选、注释、置顶、滚动截图和录制。上游 `v0.2.6` tag 源码加 `packages/mark-shot/patches/`（物理像素网格、配置容错、One Dark、OCR runtime 校验缓存）。Umbriel 没有窗口检测后端，窗口吸附暂不可用；区域/滚动截图与 OCR 不受影响。`Print` 标注，`Shift+Print` 为 `mark-shot --scroll`。 |
| Tesseract OCR | 保留 | 现有中英 OCR 是独立功能；截图 OCR 与 OCRmyPDF 共用 `nix/pkgs.nix` 的裁剪构建（`eng`、`chi_sim`、`osd`），截图工具不能自动替代语言数据与识别流程。 |
| 桌面剪贴板历史 | Noctalia 剪贴板面板 | `Super+V` 打开 Noctalia 历史；旧 cliphist 数据库不删除、不迁移。 |
| cliphist | 已移除 | 历史 owner 改为 Noctalia；桥接保留。 |
| X11↔Wayland 剪贴板桥 | 保留 | 解决跨协议同步，和历史界面职责不同；QQ/微信图像粘贴链路仍需回归。 |
| Fastfetch | 保留 | 终端快照，不与实时监视器等价；若以后发现启动拖慢，再测量并改成显式 `ff`，当前不假定存在延迟问题。 |
| btop | 保留 | 进程选择、资源排序和结束进程；暂不另加 Mission Center。 |
| pamixer | 已修改：移除 | 仓库无命令消费者，删除安装声明；音量键调用 Noctalia IPC。 |
| pavucontrol | 保留 | 由 `session-support` 安装。桌面没有等价的硬件 card profile 菜单，高级操作也可用 wpctl/pw-cli，命令见 README。 |
| brightnessctl | 保留 | Noctalia 的亮度控制仍需要背光设备访问；包内 udev 规则把亮度节点交给 `video` 组。 |
| ddcutil | 保留 | 外接显示器 DDC/CI 后端，与笔记本背光不同。无支持设备时不会凭空带来功能。 |
| playerctl | 保留 | MPRIS 命令行工具，不是另一个播放器；桌面媒体键改由 Noctalia IPC（`media toggle/stop/previous/next`）转发，playerctl 仍是排障与脚本入口。 |
| Lenovo Legion 工具 | 保留主机专属 | 面向该笔记本；后续放入 host 硬件能力，服务器不继承。不能仅凭包名判断硬件功能已生效。 |

资料：[Mozilla 定制](https://support.mozilla.org/en-US/kb/firefox-advanced-customization-and-configuration)、[QQ Linux](https://im.qq.com/linuxqq/index.shtml)、[Discord 分享限制](https://support.discord.com/hc/en-us/articles/360040816151-Go-Live-and-Screen-Share)、[Vesktop 排障](https://vesktop.dev/wiki/linux/troubleshooting/)、[Mihomo TUN](https://wiki.metacubex.one/config/inbound/tun/)、[Yazi](https://yazi-rs.github.io/docs/configuration/yazi/)、[Swayimg v5.7](https://github.com/artemsen/swayimg/blob/v5.7/README.md)、[mpv 手册](https://mpv.io/manual/stable/)、[btop](https://github.com/aristocratos/btop)。

版本证据：[本仓库 mark-shot](../packages/mark-shot/README.md)。已移除的剪贴板历史组件只保留历史记录，当前实现见前表。音频与屏幕控制的文档范围不能代替本机实际验证。

社区边界：[Vesktop Wayland 分享 issue #1207](https://github.com/Vencord/Vesktop/issues/1207) 是需要验证 Portal 行为的具体案例，不是当前机器必然故障的证明。

## 创作、办公、笔记与阅读

入口：[应用清单](../aspects/default.nix)、[Blender](../aspects/apps/media/blender.nix)、[OBS](../aspects/apps/media/obs-studio.nix)、[LibreOffice](../aspects/apps/documents/default.nix)、[Thunderbird](../aspects/apps/communication/thunderbird.nix)、[Zathura](../aspects/apps/documents/zathura.nix)、[Musicfox](../aspects/apps/media/musicfox.nix)。

| 应用 | 判断 | 更优解、收益和代价 |
|---|---|---|
| Blender | 保留 | 通用 3D 创作没有直接等价的轻量替代。26.11 的 nixpkgs 默认不编译 Cycles CUDA/OptiX，走 CPU 渲染；需要 GPU 渲染时在 [media feature](../aspects/apps/media/blender.nix) 用 `pkgs.blender.override { cudaSupport = true; }` 局部重建（代价是较大的本地构建），并实际测试显存与驱动。不能把 NVIDIA 存在当成最佳后端已配置。 |
| GIMP | 保留，已补 One Dark | 通用位图编辑；`gimp-user.css` 以受管 marker 块 seed 到个人 `gimp.css`，只覆盖 `@define-color` 语义色（deep/bg/surface/selection/border/fg/muted/brightFg 等），GIMP 自带结构仍归其主题；无 marker 的用户文件原样保留，首次运行 GIMP 后才创建配置树。26.11 升到 3.2.8 后目录从 `GIMP/3.0` 变为 `GIMP/3.2`；首次运行 3.2 后再执行一次 switch/重启让 activation 写入 `gimp.css`（seed 脚本刻意不创建配置树）。Krita 更偏绘画，darktable 偏 RAW，不是等价替代。 |
| Inkscape | 保留 | 矢量示意图、流程图和插图；与 GIMP 的位图编辑、Blender 的 3D 分工。没有矢量工作流时再考虑删除。 |
| OBS Studio | 保留，比较捕获源 | 已配 wlrobs 与 obs-vkcapture；新增受管 One Dark 主题（Yami variant，`obs-onedark.ovt`），首次启动仅当 `user.ini` 缺少 Theme 时 seed 为 `com.mayon.OneDark`，显式选择不被覆盖。可在 Umbriel 上比较原生 PipeWire 与 wlrobs 的画面、帧率和卡顿，再决定是否移除插件；游戏捕获也需单独验证。 |
| Kdenlive | 2026-11-27 删除 | 清理审计无使用证据：recently-used 0 次、配置停在 2026-10-18、无 MIME 关联；只撤回包声明，项目文件保留，需要时间线剪辑时重装即可。只做裁剪/转码时 FFmpeg 够用。 |
| Thunderbird | 保留，完整 One Dark chrome | 邮件、日历、联系人集中入口不变；`thunderbird-userChrome.css` 把 TB161 Bolt token 映射到 One Dark，统一主窗口/消息列表/线程/文件夹树/菜单/附件区，未读/标记等状态色保持语义。网页邮箱会改变离线和多账户流程，没有明确替换收益。 |
| LibreOffice | 保留，应用色已补 Dark | DOC/DOCX、XLS/XLSX、PPT/PPTX 与 ODT/ODS/ODP 均由 LibreOffice 默认打开，分别使用 Writer、Calc、Impress。界面经 qt6ct 继承共享 One Dark palette；wrapper 默认 `VCL_ICONS_FOR_DARK_THEME=1`，图标样式明确为 `colibre_dark_svg`。activation 仅在已有 `registrymodifications.xcu` 且 `Common/Appearance/ApplicationAppearance` 缺失时写入 `2`（Dark），保留显式值、检测到 soffice 运行时跳过；`LibreOfficeTheme` 的启用/Dark 选择仍属用户档案，需要时在「工具 → 选项 → LibreOffice → 外观」手动开启。复杂文档仍应使用真实文件检查排版，不凭格式支持宣称兼容性普遍更好。 |
| Zotero | 保留；已补 Connector 与 One Dark 界面 | 文献库和论文注释已有一体化流程；Connector 已随 Firefox 策略安装。Zotero 10.0.10 内嵌 Firefox ESR 140，现有 profile 通过受管 `chrome/userChrome.css` + `user.js` 默认块获得 One Dark chrome（`aspects/apps/documents/zotero.nix`；不改 `prefs.js`、不建 profile，显式用户 prefs 优先）。内置 PDF 阅读器仍是独立深色主题设置，不在 userChrome 覆盖范围。不要用普通文件同步器同步正在使用的数据目录。 |
| Obsidian | 保留，One Dark 阅读面 | 本地 Markdown 知识库、链接和检索有明确角色；受管 snippet 把标签页/侧栏/代码块/引用/callout/表格/滚动条/选中映射到 One Dark，`appearance.json` 按既有 seed 机制启用，不改用户主题/插件。无需为减少应用数量直接并入单文档编辑器。 |
| Typora | 已移除声明 | 用户确认删除包与受管主题；Markdown 默认跟随 default-tools 的 GUI 文本编辑器，CLI 编辑仍遵循 default-tools。Typora 配置、文档与历史保留。 |
| Zathura | 保留，One Dark 加载/签名细节 | 键盘式 PDF 阅读与 SyncTeX；加载页用 deep/fg，签名徽章用 palette green/red，状态栏按 F4 切换；PDF 批注使用 Zotero 内置阅读器。若另有手写批注需求，再评估 Xournal++，不安装 Okular。 |
| Quill | 已移除 | 快记/todo 面板原为 Noctalia 社区插件；现行 shell 只启用仓库自有插件（`nix-dotfiles/hideclients`），插件运行数据未删除。长期笔记与待办以 Obsidian 为准，避免两处维护。 |
| Musicfox | 保留，One Dark accent | 网易云终端入口；锁定 5.1.0 只有 `[theme] primaryColor`，activation 仅当该值仍是上游默认红色时替换为共享 blue，显式自定义值/其余配置字节保留；不承担通用本地音乐库，无需因为已有 mpv 就删除。 |
| Audacity | 保留，主题由应用内选择 | 多轨录音、降噪与波形剪辑；26.11 起为 Qt/MuseScore 框架的 4.0 重写，主题在应用内选择（浅色/深色/系统），旧的 `audacity.cfg` `[GUI] Theme` 已不存在，feature 只安装包、不写配置。Linux 下应用强制 X11(xcb) 与 GTK3 平台主题，经 Xwayland 渲染，会话 qt6ct 不生效。FFmpeg 仍是转码后端，`wl-screenrec` 只负责录制。 |
| FFmpeg | 保留 | 视频/音频转换、截取和工作流后端；OBS 自带库不等于 shell 有可用命令。 |
| ImageMagick | 保留 | Thunar 图片动作及编辑器 PDF/图像处理有消费者；不要因存在 GIMP 就删命令行图像后端。 |

2026-11-16 补齐：`wl-screenrec`（VAAPI 与音频实录通过）、`yt-dlp`/`streamlink`（公开视频解析通过）、`ocrmypdf`（共享 `eng+chi_sim+osd` Tesseract；`chi_sim` force-OCR 通过）、`qpdf`、`foliate`、`pandoc`、`typst`。系统工具 `lm_sensors`、`s-tui`、`nvme-cli`、`smartmontools`、`nvd`、`bluetui`、`gdu` 已安装并做启动/读取冒烟；`trip` 通过 `CAP_NET_RAW` wrapper 实测；`newsboat` 已配 5 个源（重载 147 篇）。

2026-12-02 视觉缺口审计（One Dark 全栈）：已实现 Vesktop QuickCSS 与 Zotero `userChrome.css` 两个安全缺口，均通过 activation 冲突检查、种子夹具检查和受影响 feature check；`documents-zotero-ui`、`communication-vesktop-ui` 覆盖模板与种子行为。审计同时确认 CLI/TUI 已无缺口：fastfetch、starship、fzf、tmux、atuin、eza、bat、btop、yazi、lazygit、glow 均已由共享 palette 渲染，zellij 未安装，未重复配置。未实现项及原因：Steam 皮肤、微信/QQ 内嵌 Chromium、Zotero 内置 PDF 阅读器、Discord 上游 token 漂移都没有可靠且不破坏应用状态的注入点，保留为已知 gap；LibreOffice 的 `LibreOfficeTheme` 仍由用户档案选择；应用重启后的实际观感仍待实机复核。

2026-11-27 清理落地：删除 Kdenlive（无时间线剪辑使用证据）与 CLion（2026-08-07 后未启动、无项目目录；CLion/CVE-2026-111497 的临时 insecure 放行已撤回，当前 `nix/pkgs.nix` 的 `permittedInsecurePackages` 仅用于 Zotero 的 Firefox ESR 140 运行时）；按旧“缺失推荐”给 Firefox 增加 `uBlock0@raymondhill.net` 与 `zotero@chnm.gmu.edu` 两个 `force_installed` 扩展。

2026-11-23 补齐：按用户要求安装 Wireshark（[packet-capture](../aspects/network/packet-capture/README.md)，`programs.wireshark` + dumpcap capability wrapper）、Inkscape、Audacity（media）、GParted（extra-tools）、Meld（file-manager），并重新安装 Octave（science）；当前锁定版本以 `flake.lock` 和各 feature 为准。构建到 toplevel，捕获与 GUI 运行行为未实测。

资料：[Blender GPU](https://docs.blender.org/manual/en/5.2/render/cycles/gpu_rendering.html)、[OBS 捕获源](https://obsproject.com/kb/display-capture-sources)、[wlrobs](https://github.com/zsien-debian-repo/wlrobs)、[Thunderbird](https://www.thunderbird.net/en-GB/)、[LibreOffice 格式](https://help.libreoffice.org/latest/ug/text/shared/guide/ms_user.html)、[Zotero Connector](https://www.zotero.org/support/connector)、[Typora](https://support.typora.io/Quick-Start/)。

## 编辑器、终端与 Git

入口：[JetBrains](../aspects/dev/jetbrains/jetbrains.nix)、[VSCode](../aspects/dev/vscode/vscode.nix)、[Neovim](../aspects/dev/neovim/default.nix)、[Kitty](../aspects/cli/terminal/kitty.nix)、[tmux](../aspects/cli/shell/tmux.nix)、[Git](../aspects/cli/shell/git.nix)、[Shell](../aspects/cli/shell/zsh.nix)。

| 项目 | 判断 | 更优解、收益和代价 |
|---|---|---|
| IntelliJ IDEA | 保留，已装 OneDarkMayon 配色 | JVM 主 IDE；`OneDarkMayon.icls` 从 IDE 自带 Islands Dark scheme 骨架生成并 seed 到现有产品目录，继承 palette 的编辑器/语法/诊断/diff/ console 颜色。已有显式颜色方案选择不被覆盖（本机当前保留 `One Dark Vivid`），需在 Settings → Editor → Color Scheme 手动选 OneDarkMayon。可以覆盖部分其他语言，但插件和订阅决定完整能力，不据“一套 IDE”口号重新扩装。 |
| PyCharm | 保留；已装 OneDarkMayon 配色 | IDEA 官方有 Python 插件；受管 scheme 与 IDEA 共用，现有显式方案（Islands Dark）保留，需手动切换。只有现有许可、插件和 Python 工作流都满足时，才值得试把 PyCharm 项目放入 IDEA；会改变独立设置与窗口习惯。用户已确认常用，保留。 |
| CLion | 2026-11-27 删除 | 清理审计显示 2026-08-07 后未启动、无 `CLionProjects`、shell 历史无真实使用；同时撤回 nixpkgs CVE-2026-111497 的临时放行。C/C++ 仍可用 IDEA + VSCode + clangd/CMake/GDB，需要时按原配置恢复。 |
| VSCode FHS | 保留 | 为扩展附带的二进制和 USB/调试库提供兼容环境。改普通包会重新承担逐个扩展追依赖的工作。Remote-SSH 是否已手动安装需核对。 |
| VSCode 视觉 | 保留，克制紧凑 | One Dark Pro 上增加 88 项 `workbench.colorCustomizations`（滚动条/概览尺/查找/括号/悬停/菜单/状态栏等），关闭面包屑与 sticky scroll，平滑光标/滚动、行高 1.6、Maple Mono；`seed-settings.py` 只补缺失键，保留用户显式设置。 |
| Neovim | 已迁移到原生 Lua + Nix 包 | `aspects/dev/neovim/config/` 承载配置，`aspects/dev/neovim/` 固定插件/parser 和 wrapper；保留插件由 Nix 提供，不使用在线插件管理器。专项包检查已通过；见[迁移计划](history/README.md)（原文 `neovim-migration-plan.md`）了解尚待核验项目。没有性能比较结论。 |
| colorizer | 已改原生 | 移除外部插件，使用内建 LSP documentColor 和 `<leader>uc` 当前 buffer 开关；不再独立扫描无相关 LSP 的文件/Tailwind 类名，没有新写 CSS 解析器。 |
| vim-matchup | 已改原生 | 移除外部插件，使用内建 matchit/matchparen；不保留 matchup 离屏 popup、专有 surround/transmute，独立 nvim-surround 保留。 |
| Heirline | 已恢复固定插件 | 按旧 Nixvim 效果参考重建状态栏、标签和宽度收缩，保留同名消歧、未保存保护和 LSP/Git/AI 状态，主题保持 OneDark。 |
| Kitty | 保留 | 图形协议、Yazi/Snacks Neovim 图片预览和主题已有接线；服务器终端可用 `kitten ssh` 处理 terminfo，不需换整个终端。 |
| tmux | 保留 | 会话持久化和远程复用。passthrough 用于图像；后续按实际终端能力核对宽泛 overrides，而非直接关闭造成预览退化。 |
| tmuxp | 保留 | 项目工作台的会话布局工具；`workspace-project PROJECT workspace` 用它创建或复用编辑器加两个 shell 的 tmux 会话。tmux server 负责会话持久化。 |
| Git | 保留 | 基础版本控制和 diff3 冲突上下文；现有编辑器/IDE 已有差异工具，不再默认添加另一个 diff GUI。 |
| GitHub CLI（gh） | 保留 | PR、仓库等 GitHub 操作；与本地 Git 分工。只有不使用这些命令时才有删的理由。 |
| lazygit | 保留 | 交互暂存、提交和 rebase；`lg` 已接线，和 gh 分工不同。 |
| delta | 保留 | diff pager，不是另一个完整 Git 客户端；删除会简化显示而非删除 Git 能力。 |
| Meld | 保留 | 目录比较和三方差分合并的 GUI；不做 MIME 默认或 Thunar 自定义动作，IDE 与 delta/lazygit 保留各自角色。 |
| direnv / nix-direnv | 保留 | 自动加载用户自己的项目 flake，缓存进入环境的工作。首次下载仍取决于项目依赖及缓存，不承诺首次进入零等待。 |
| nix-index / comma | 保留 | 文件/命令所属包查询及临时运行共享同一数据库。不能只删数据库却保留依赖它的 command-not-found/comma 接线。 |
| nh / nix-output-monitor | 保留 | 重建、清理与构建展示已有 `nr`/`nc` 工作流；不需再堆一套 Nix 管理前端。 |
| Zsh / 自动建议 / 语法高亮 | 保留 | 属于当前交互体验；迁移 Fish 会重做 shell 函数和脚本习惯，未见足够收益。 |
| Starship | 保留，统一主题 | 原生 Zsh prompt 可以重写当前信息布局，但会把现成模块维护转为自维护；用户选择精致丰富，暂不为删包重做。 |
| fzf | 保留 | 历史、文件和目录选择器已有接线。 |
| fzf-tab | 保留 | 服务 Zsh 补全菜单，不等于 fzf 历史搜索；删后会退回普通补全。 |
| zoxide | 保留 | 按使用习惯跳目录，与 fzf 选择目录互补。 |

资料：[IDEA Python](https://www.jetbrains.com/help/idea/python.html)、[IDEA 统一发行](https://blog.jetbrains.com/idea/2025/07/intellij-idea-unified-distribution-plan/)、[PyCharm 版本](https://www.jetbrains.com/pycharm/editions/)、[VSCode Remote-SSH](https://code.visualstudio.com/docs/remote/ssh)、[matchup](https://github.com/andymass/vim-matchup)、[Heirline](https://github.com/rebelot/heirline.nvim)、[Kitty FAQ](https://sw.kovidgoyal.net/kitty/faq/)、[tmux FAQ](https://github.com/tmux/tmux/wiki/FAQ)、[lazygit](https://github.com/jesseduffield/lazygit)、[delta](https://dandavison.github.io/delta/features.html)、[comma](https://github.com/nix-community/comma)。IDEA 2026.2 文档代表当前上游能力，不能证明本机的订阅、插件及实际功能已经就绪。

## AI 应用与编辑器集成

入口：[AI agents](../aspects/dev/ai-agents/ai-agents.nix)、[CodeCompanion](../aspects/dev/neovim/config/lua/mayon/plugins/ai.lua)。当前安装 DeepSeek Harness（`dsh`，含 `dsh web`）、Miyu（`miyu`，终端版）、Google Antigravity（`antigravity`/`agy`）、OpenCode（Neovim 的 opencode.nvim，CLI 随插件环境提供，2026-12-12 按用户要求恢复）和 CodeCompanion；Grok Build、Grok Bot 于 2026-12-02 按用户要求移除，Codex 与 `codex-acp`（2026-11-06）、Claude Code（2026-11-15）、MCPHub 已按用户决定移除，Quill 面板随 2026-10-30 的 Noctalia 社区插件清理移除。决策与执行记录见[历史索引](history/README.md)。

| 项目 | 当前定位与建议 | 代价或边界 |
|---|---|---|
| Codex | 用户于 2026-11-06 决定删除 | CLI、`codex-acp`、CodeCompanion adapter 与 `NVIM_CODEX_ACP` 会话变量已从配置移除；`~/.codex` 此前已由用户删除。 |
| Claude Code | 用户于 2026-11-15 决定删除 | `claude`、`claude-agent-acp`、状态栏脚本、`NVIM_CLAUDE_ACP` 与 Neovim 的 Claude 面板已从配置移除。 |
| Grok Build | 用户于 2026-12-02 决定删除 | 包与文档已移除；用户数据 `~/.grok` 保留（约 709 MB，确认后可删）。 |
| Google Antigravity | 保留 | `pkgs.local.antigravity-hub` 提供桌面命令 `antigravity`，`pkgs.local.antigravity-cli` 提供命令 `agy`。两者都是 `llm-agents` 的原始 derivation，登录态不进 Nix。 |
| OpenCode | 保留（2026-12-12 按用户要求恢复，仅 Neovim 集成） | Neovim 安装 `opencode.nvim`；nixpkgs 的插件 override 自带 `opencode`/`lsof`/`curl` runtimeDeps，wrapper 自动把它们放进编辑器 PATH，因此不单独安装用户级 `opencode` CLI。插件在 Snacks 终端打开 `opencode`（v2 CLI 自行启动/附着后台 daemon）；nixpkgs 的 1.0.2 插件面向旧 v1 `--port` server，因此配置覆盖到上游 main 的 v2 支持版本，兼容版本进入 nixpkgs 后移除。登录和 provider 凭据留在 CLI 自己的用户状态，不写入 Nix。旧的 CodeCompanion CLI 兼容入口不恢复。 |
| DeepSeek Harness | 保留（CLI + 网页界面） | `llm-agents` 的 `dsh` 原始 derivation 提供 `dsh` 与 `dsh web`；专用 Web-app 窗口与 Chromium profile 于 2026-12-02 移除后，`dsh web` 直接用默认浏览器打开同一官方 UI。Harness home 沿用 `${XDG_DATA_HOME:-$HOME/.local/share}/dsh-desktop/harness`（`DSH_HOME` 可隔离），登录态和插件不写入 Nix。 |
| Miyu | 保留（终端版） | 官方 `miyu-2026.12.1-linux-x86_64.tar.gz` 由 `miyu.nix` 固定版本与哈希，`autoPatchelfHook` 处理后提供 `miyu`；数据在 `~/.miyu`（`MIYU_HOME` 可改），网页界面由 `miyu pkg install webui` 按需装入用户目录。升级只改 Nix 版本与哈希，不使用 `miyu upgrade`。 |
| Grok Bot | 用户于 2026-12-02 决定删除 | 包、`grokbot://`/`sand://` handler 与文档已移除；`~/.config/Grok Bot` 用户数据保留，确认后可删。 |
| CodeCompanion | 保留 | Nvim 内联/聊天/选区上下文有独立价值；聊天默认 DeepSeek，不再注册 ACP adapter。原生 Lua 配置保留现有历史和快捷键；插件由 `aspects/dev/neovim/plugins.nix` 固定提供。 |
| MCPHub | 用户确认删除 | 编辑器面板、CodeCompanion 扩展、专用输入与二次 nixpkgs 接线移除；各 agent 的独立 MCP 设置保留。 |

当前保留的本地编码入口是 DSH headless、Miyu（`miyu` 终端版）、Antigravity（桌面 `antigravity`、命令行 `agy`）与 OpenCode（仅在 Neovim 的包装器内提供，按需启动），图形入口按需打开。进程数、模型费用和实际速度取决于使用方式，单纯安装多个 CLI 不等于全部常驻。各工具的账号/密钥及运行时状态不强制合并进 Nix。

资料：[DeepSeek Harness 官方仓库](https://github.com/deepseek-ai/deepseek-harness)、[Miyu 官方仓库](https://github.com/miyu-agent/miyu)、[Antigravity](https://antigravity.google/)、[OpenCode](https://opencode.ai/)、[opencode.nvim](https://github.com/nickjvandyke/opencode.nvim)。

## 语言工具链、工程与虚拟化

入口：[工具链模块](../aspects/)、[共享版本](../aspects/dev/languages/toolchains.nix)、[Java 版本](../lib/java.nix)、[开发 shell](../nix/dev.nix)、[Docker](../aspects/dev/containers/host.nix)、[libvirt](../aspects/dev/virtual-machines/host.nix)。同组中的工具分别说明，相关安装可按项目长期使用情况再收敛。

| 工具 | 判断与更优解 |
|---|---|
| Clang / LLD | 保留全局常用 C/C++ 编译与链接；项目 flake 可覆盖版本。与 clangd 编辑功能不同。 |
| CMake / Ninja / pkg-config / GNU Make | 保留。项目配置、执行构建和查库分工不同；不因 IDE 存在就删编译工具。 |
| 主机 GDB | 保留原生调试；不是 Cortex-M 交叉 GDB 的替代。 |
| Python 3 | 已简化为基础解释器；项目库留给 uv/项目环境，不恢复全局 IPython 大集合。 |
| uv | 保留，负责 Python 项目依赖/虚拟环境；不替代 flake 的系统库和编译器环境。 |
| Lua 5.4 | 保留轻量脚本入口；LuaLS/格式化等独立维护。Neovim 内嵌 LuaJIT 不要求恢复独立 LuaJIT/LuaRocks。 |
| Node.js | 保留现有脚本/开发入口；编辑器服务自己的依赖不能仅看 shell 的 node 来判断重复。项目仍可固定其他版本。 |
| JDK 8/17/21/25/26 | 已确认全部保留，Prism 与开发共用，默认 25。IDE 自带启动运行时和项目目标 JDK 不等价；不凭 IDEA 自带 JBR 就删这些版本。 |
| TeX Live Full | 用户编译完整文档，保留。项目固定小集合更可控但会持续补包，当前不接受以公式预览用途代替实际文档需求。 |
| Ghostscript | 保留，普通 PDF/文档转换仍有用途；公式预览已通过 Snacks 恢复，渲染与错误提示仍需分别验收。 |
| 编辑器 LSP | 保留按现有语言使用的 bash、clangd、CMake、Docker、Java、Lua、Markdown、MATLAB、Nix、Python、TeX、TS/HTML/CSS/JSON/YAML 服务；迁移时验证启动及项目根识别。 |
| 格式化与检查 | 保留 clang-format、google-java-format、nixfmt、shfmt、stylua、luacheck、ruff、shellcheck；它们与完整 IDE 并非所有调用方都相同。暂不为统一品牌换一整套。 |
| trash-cli | 保留，Neovim 文件树的安全适配需要回收站命令；不是无消费者的杂项。 |
| MATLAB | 保留课程/工具箱/Simulink 工作流；Python 科学计算不保证等价。 |
| Octave | 2026-11-23 按用户要求重新安装：`pkgs.octaveFull`（26.11 起为 Qt 6 GUI），用于 .m 课程和免登录的快速启动。nixpkgs 的 `octaveFull` 只比 `octave` 多 GUI，不包含 62 个 `octavePackages` 工具箱；需要 signal/control 等 toolbox 时在 [science feature](../aspects/apps/science/README.md) 里改用 `octaveFull.withPackages`，它们针对该 Octave 本地编译。GUI 使用会话的 qt6ct 与共享 One Dark palette，不再需要 qt5ct 包装。 |
| CUDA toolkit / cuDNN | 继续放 `.#cuda`，不迁入全局。重复 nvcc 声明已经精简，不把共享闭包去重说成额外释放空间。 |
| llama.cpp（CUDA） | 2026-12-01 按用户要求清理：移除 `local-inference` aspect（CUDA llama.cpp）与本地 AI 实验数据；模型与项目数据已删除，不再随系统安装。 |
| sccache / mold | 只进 `nix develop` 默认 shell：`RUSTC_WRAPPER=sccache`（缓存库/proc-macro crate，最终 bin crate 按设计不缓存）、`CARGO_INCREMENTAL=0`、原生目标 `-fuse-ld=mold` 负责链接。nix 构建在沙箱内，不经过这两个缓存。实测 C 与 Rust 库 crate 都是首次 miss、再次 hit。 |
| 容器 GPU | 硬件功能开机生成 CDI spec，并把 Docker 的 CDI 开关同时交给 rootful/rootless daemon；容器用 `--device nvidia.com/gpu=all`。设备节点与 `video` 组仍是前提。 |
| ARM GCC / 交叉 GDB | 保留 STM32 编译调试；与主机 Clang/GDB 分工。 |
| OpenOCD | 保留通用探针与 GDB server。 |
| stlink | 保留 ST-Link 专用的简短烧录/诊断入口；实际长期不用时再按探针选择精简。 |
| probe-rs | 保留按芯片选择、RTT 等流程；不是所有目标/探针都能替代 OpenOCD。 |
| dfu-util | 保留 USB DFU 引导加载路径。 |
| stm32flash | 保留 UART 引导加载路径，与 DFU 不同。 |
| STM32CubeMX | 保留时钟、引脚和 HAL 工程生成。 |
| STM32CubeProgrammer | 2026-10-29 移除：官方安装包需登录下载，无法自动获取；烧录改用 OpenOCD、st-flash、probe-rs 或 dfu-util。 |
| tio | 保留串口终端；不需再添 minicom/picocom。 |
| Docker rootless | 保留，未来用 SSH context 管远程 Docker。换 Podman 需核对 socket/Compose/既有工具接线，不因“无守护进程”就断言更适合。 |
| QEMU/KVM | 保留虚拟机执行和硬件加速。 |
| libvirt | 保留虚拟机、网络、存储管理层，不和 QEMU 二选一。 |
| virt-manager | 保留现有 GUI；命令行 virsh 可补充操作，不需换 Web 管理面板。 |
| swtpm / SPICE USB | 作为当前虚拟机能力保留；是否具体 VM 使用需看 VM 配置，未来服务器 role 不默认继承桌面 USB 重定向。 |

资料：[uv 项目](https://docs.astral.sh/uv/guides/projects/)、[MATLAB](https://www.mathworks.com/products/matlab.html)、[STM32CubeIDE](https://www.st.com/en/development-tools/stm32cubeide.html)、[Docker contexts](https://docs.docker.com/engine/manage-resources/contexts/)、[virt-manager](https://virt-manager.org/)。嵌入式工具的选择以探针、芯片和项目为准，本次没有连接开发板验证。

不默认补 STM32CubeIDE：当前已有 VSCode 与 IDEA。若确实需要 ST 专属调试界面，先比较其 VSCode 工作流，避免无目的增加第四个 IDE。

## 游戏

| 应用 | 判断与更优解 |
|---|---|
| Steam | 保留，优先使用官方 Proton；特定游戏有问题再指定其他兼容版本，不恢复已删除 ProtonUp-Qt。 |
| Prism Launcher | 保留实例、模组和多 JDK 工作流。Minecraft 性能更应在实例 Java、模组、显卡选择和游戏设置中测量。 |
| MangoHud | 保留，基准测试时显示关键指标；日常可简化 HUD，减少视觉干扰。 |
| Gamescope | 保留按游戏启用；用于分辨率/显示封装，不能保证每个游戏增帧。不默认给 Minecraft 再套一层。 |
| GameMode | 保留，与 HUD/兼容层职责不同。当前 GPU 设备编号等硬件设置应在迁移 host 时核对，不能复制到所有服务器/机器。 |
| 游戏加速器 | 不装客户端，也不采用共享 Proton 前缀的 Windows 加速器方案；Steam Deck/SteamOS 优先官方 Steam Deck 插件，本机 NixOS 桌面不集成厂商插件，走硬件（路由插件/加速盒/加速棒）与网络层。原因与边界见下文。 |

资料：[Proton](https://github.com/ValveSoftware/Proton)、[MangoHud](https://github.com/flightlessmango/MangoHud)、[Gamescope](https://github.com/ValveSoftware/gamescope)、[GameMode](https://github.com/FeralInteractive/gamemode)、[proton-wrapper](https://github.com/SHORiN-KiWATA/proton-wrapper)、[UU 主机加速](https://uu.163.com/console/)。

社区边界：[Gamescope #1596](https://github.com/ValveSoftware/gamescope/issues/1596) 于 **2024-10-26** 开启，最初是 AMD/Gamescope 3.15.9 的 Steam Remote Play 黑屏；2025 年跟帖包含 NixOS/NVIDIA 550.142 案例，2026 年仍有讨论。它针对远程串流场景，不证明当前普通本地游戏或 Minecraft 必然出问题。实际测试应区分裸跑、GameMode、Gamescope、录制/分享。

### 游戏加速器

不安装 Windows 客户端，也不把 Windows 加速器与游戏放进同一个 Proton 前缀来运行。`proton-wrapper` 的“独立网络”能在普通 Linux 上无 root 运行 Windows 版加速器（`WE-Proton + passt` 独立网络命名空间），但它要求加速器和游戏共用同一个前置环境（默认 `~/.proton`），并先启动加速器、再启动游戏：

- **共享前缀与补丁冲突**：同一前缀会话中的程序必须沿用先启动者的 Proton/运行器，两个 Wine 版本不能共用一个会话。为某个游戏安装的运行库、补丁或指定 Proton 会同时影响同前缀里的其它游戏；Steam 原本按 AppID 隔离的 `compatdata/<AppID>` 也被绕过。
- **Steam 云存档失效**：游戏写入 Windows 用户目录的存档落在共享的 `~/.proton`，而 Steam Cloud 的文件同步读取各 AppID 自己的 `compatdata/<AppID>`，两边不是同一份存档，文件型云存档因此不会被同步。
- **启动顺序与 Wine 会话**：加速器必须先于游戏启动，游戏再加入加速器已经建立的 Proton/wineserver 会话；对运行器、补丁或会话状态敏感的游戏会因此无法拉起。

Steam Deck / SteamOS 优先使用厂商的 Steam Deck 插件（UU、迅游、奇游等；如 [UU 主机加速](https://uu.163.com/console/) 的 Steam Deck 插件）。插件在设备上运行原生 Linux 守护进程，由手机端加速 App 控制，不经过 Windows 前缀，因此没有上述前缀、云存档与 wineserver 问题；代价是需要 root 权限、手机 App 和对应会员。官方页面面向 Steam Deck/SteamOS，普通 Linux 安装属于非官方用法，本机 NixOS 桌面不集成厂商插件。桌面 Steam 游戏仍走网络层分流与帧率侧工具（`mayon-clash`、GameMode、MangoHud、Gamescope）；主机/掌机按设备选择 Steam Deck 插件或硬件（路由器插件、加速盒、加速棒）。

## 桌面集成

入口：[Noctalia 配置](../aspects/desktop/noctalia-shell/noctalia.nix)、[会话服务](../aspects/desktop/noctalia-shell/services.nix)、[输入法](../aspects/desktop/session-support/input-method.nix)、[Portal/keyring](../aspects/desktop/session-support/host/portal-common.nix)。启动器、剪贴板、壁纸面板和通知都由 Noctalia 提供（`Alt+Space`/`Super+V`/`Super+W`）；没有 fuzzel/Matuwall/sweetbg 或第二套桌面 shell。旧用户数据保留。

输入法补充：2026-11-27 按用户要求删除了试用过的 WeTypeX（`fcitx5-wetypex` 可选 addon）；Rime 始终是 `DefaultIM`，其用户词库与学习数据不受影响。后续若要再试，需要重新引入 flake 输入并把专有 runtime 下载到用户目录（不进 Nix store）。

| 项目 | 结论 |
|---|---|
| Fcitx5 / Rime / rime-ice | 保留为唯一默认输入法，后续统一候选框配色；GTK/Qt addon 为应用接入，不能因有 Wayland frontend 一并删除。 |
| qt6ct / GTK 设置 | 保留现有外观桥接；One Dark 应集中提供语义颜色，再输出各应用格式，避免每个模块各写一份色值。 |
| GNOME keyring | 保留应用 Secret Service；不是网站密码库或 sops 的替代。 |
| sops | 保留运行时秘密管理；不能把密码管理器主密钥或服务令牌直接写进 Nix 字符串。 |
| polkit / 锁屏 / idle | 图形认证由宿主 polkit 提供；锁屏由 Noctalia 锁屏（登录 PAM）；没有 swaylock/swayidle；通知与 OSD 由 Noctalia。 |
| Portal / 屏幕共享 | 保留当前 workaround。捕获固定 eDP-1；若需共享外接屏，应调整该接线并实测，不是换 Discord 就能解决选择范围。 |

## 常用小工具

主要声明见[应用清单](../aspects/default.nix)、[系统小工具](../aspects/system/maintenance/tools.nix)。这些程序多数按需运行；不把安装数量等同于常驻占用。原生命令可替代基础用法，但会减少交互便利，不建议为删包统一重写。

| 工具 | 判断与用途 |
|---|---|
| bat | 保留高亮查看，现有 `cat` alias 使用它。 |
| eza | 保留文件列表、Git 标记和图标；现有 ls 系列 alias 已接线。 |
| ripgrep | 保留文本搜索，编辑器/picker 也可能调用。 |
| fd | 保留文件名搜索，与 ripgrep 分工不同。 |
| jq | 保留结构化 JSON 处理，桌面脚本有消费者。 |
| duf | 保留文件系统可用空间视图。 |
| dust | 保留目录占用定位，与 duf 不是相同查询。 |
| hexyl | 保留二进制查看；若完全不用可用内建/现有十六进制工具替代基础查看，损失较小。 |
| tealdeer | 保留命令示例；man 更完整但不同于简明用法，和 nix-index 的“哪个包提供命令”不同。 |
| qalc / libqalculate | 保留交互计算；桌面没有计算器入口不代表 CLI 多余。 |
| 7zz / unzip / unrar | 保留格式后端；图形归档前端也需要解压工具，不能因加 GUI 就直接删。2026-11-06 起以官方 7-Zip（`_7zz`）替换停更的 p7zip 分支。 |
| wl-clipboard / xclip | 保留两种显示协议接线；当前跨协议桥仍有需求。xclip 只作为剪贴板桥、Thunar 与 swayimg 脚本的 `runtimeInputs`，2026-11-06 起不再进入用户 PATH。 |
| grim / slurp | 保留截图与 OCR 后端，不因已有 GUI 截图入口而删除。 |
| wget | 保留基础下载入口，暂不因无明确并行/断点任务额外添 aria2。 |
| lshw | 保留硬件诊断；可按需运行，不需要常驻。 |
| Wireshark | 保留网络排障 | `programs.wireshark` 装 GUI 与 `tshark`，创建 `wireshark` 组并给 `/run/wrappers/bin/dumpcap` 提供 `cap_net_raw,cap_net_admin`；用户入组后捕获不需要 root。`usbmon` 未启用。 |
| GParted | 保留磁盘维护 | 图形分区/格式化；不预设布局、不写 `fstab`，授权由会话 polkit agent 处理。 |
| 系统 Vim | 保留应急编辑入口；与 Home Manager 的完整 Neovim 配置生命周期不同。 |

## 缺失推荐：选择标准、成本和落点

下面的“缺口”指**仓库未声明对应完整方案**。如果已有外部方案，应该接入或记录，不能重复部署。标为条件项的工具不建议整批安装。

| 候选 | 补什么、适合什么场景 | 成本与现有功能边界 | 建议落点 |
|---|---|---|---|
| Borg + Vorta（备选） | 偏重本地/SSH 备份，想用 GUI 管档案 | 多一个 GUI 集成；不要和 Restic 同时成为默认引擎。Pika 可另作更简化的 Borg GUI 比较，不装三个前端。 | 桌面前端与备份引擎分开。 |
| **File Roller（替换 Xarchiver）** | 浏览压缩包、选择性解压，与 Thunar archive plugin 配合 | 使用 GTK4 版本，TAP 指向包的绝对可执行路径；不再安装 Xarchiver。 | 桌面文件工具能力；保留 Thunar。 |
| Syncthing（条件） | 第二台电脑间同步文档/Obsidian 等普通文件 | 同步会传播修改/删除，不能替代备份。不要同步正在使用的 Zotero 数据目录、VM 磁盘或任意应用数据库；Zotero 使用自己的同步方案。 | 设备逐个启用，明确目录，避免整个 home。 |
| rclone（条件） | 已有网盘/对象存储，需要批量传输或接入备份目的地 | 云端 API、授权和挂载行为需要维护；没有具体云服务需求就暂不装。 | 需要的主机/用户角色，非默认常驻挂载。 |
| VSCode Remote-SSH（条件） | 后续服务器上的图形编辑/调试 | 服务端组件及系统要求需核对，NixOS 目标也需验证动态库兼容。现有 `kitten ssh` 解决终端接入，不等于远程 IDE。 | VSCode 扩展与目标主机分别配置。 |
| Tailscale（条件） | 多台设备跨网络互联，需要方便地访问 SSH/服务 | 引入账户、控制面和 ACL 管理；只有一台本机时价值有限。Headscale 自建控制面以后有真实需求再选，不同时铺开。 | host 选择网络角色，不复制桌面配置。 |
| fwupd（条件） | 支持 LVFS 的设备固件更新 | 先核对具体设备是否支持。现有 redistributable firmware 是驱动固件分发，不等于 BIOS/设备更新服务。 | 硬件能力；不预设 Lenovo 全部设备可更新。 |
| Okular（已移除） | 用户决定移除；PDF 默认仍为 Zathura，批注使用 Zotero 内置阅读器 | 删除包与 MIME association；Zotero 当前锁定版本 9.0.6。 | 不删除 PDF 或应用数据。 |
| Crosspipe（条件） | 可视化 PipeWire 节点连接，例如复杂录音/直播路由 | 日常音量已有 Noctalia OSD，排障可用 wpctl/pw-cli。锁定 nixpkgs 已移除 Helvum 包别名，不照旧推荐它；Crosspipe 仍需验证实际路由。 | 桌面音频工具，按需打开。 |
| EasyEffects（条件） | 明确需要麦克风 EQ、降噪、压缩或输出处理 | 系统不常驻 echo-cancel（曾拖垮蓝牙 A2DP），通话应用自带回声消除。效果链增加调试和处理成本，没有需求先不加。 | 用户级音效能力，避免双重处理。 |
| Heroic（条件） | 确实有 Epic/GOG/Amazon 游戏 | 商店登录和 Wine/游戏兼容另需维护，Steam/Prism 用户不自动需要。 | 游戏桌面角色。 |
| darktable（条件） | 拍 RAW，需要冲洗和照片库 | 与 GIMP 分工；普通截图/网页图片无需增加。 | 摄影角色。 |
| Nvim DAP / Neotest（条件） | 希望断点、变量、测试发现/结果留在 Nvim | 当前配置不安装 DAP/Neotest；IDE 已有对应能力，重新引入需按语言维护 adapter。 | 按语言单独决定，不默认加入。 |
| JupyterLab（条件） | Python 实验、数据分析和可交互报告 | PyCharm/VSCode/MATLAB 已覆盖部分场景；优先项目 flake/uv 环境，不扩大全局 Python。 | 具体项目。 |

官方依据：[Borg](https://borgbackup.readthedocs.io/en/stable/)、[Connector](https://www.zotero.org/support/connector)、[uBlock Origin](https://github.com/gorhill/uBlock)、[Xarchiver](https://github.com/ib/xarchiver)、[Syncthing FAQ](https://docs.syncthing.net/users/faq.html)、[Zotero 数据目录限制](https://www.zotero.org/support/kb/data_directory_in_cloud_storage_folder)、[rclone](https://rclone.org/)、[Tailscale](https://tailscale.com/docs/concepts/what-is-tailscale)、[LVFS/fwupd](https://fwupd.org/)、[Okular](https://apps.kde.org/okular/)、[Xournal++](https://xournalpp.github.io/)、[Crosspipe](https://github.com/dp0sk/crosspipe)、[EasyEffects](https://github.com/wwmm/easyeffects)、[Heroic](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher)、[darktable](https://www.darktable.org/)、[Wireshark](https://www.wireshark.org/docs/)、[Inkscape](https://inkscape.org/doc/)、[Audacity](https://support.audacityteam.org/)、[GParted](https://gparted.org/documentation.php)、[Meld](https://meldmerge.org/help/)。

早期选型时只读求值过的候选包版本包括 Borg 1.4.4、Vorta 0.11.0、Syncthing 2.1.3、Xarchiver 0.5.4.26、Tailscale 1.98.10、fwupd 2.1.4、rclone 1.75.1、Okular 26.04.3、Xournal++ 1.3.4、Crosspipe 0.1.1、EasyEffects 8.2.4、Heroic 2.22.1；这是候选版本记录，不代表当前安装清单。**属性/版本可求值不等于构建、运行和桌面集成已经通过**；在线最新文档也不能替代锁定版本验证。

## 后续执行顺序与验收

1. 软件选型已结束；压缩包改用 File Roller，移除 Okular。用户后续决定移除 OnlyOffice，由 LibreOffice 统一处理九种 Office MIME；备份、密码库、Connector 及其他条件项以后有实际需求再纳入，不继续阻塞 Neovim 迁移。
2. `pamixer` 与 `pavucontrol` 的安装决定不变：pamixer 不安装，pavucontrol 保留；剪贴板历史改由 Noctalia 提供。不顺带删截图/OCR、剪贴板桥或用户历史。
3. 先删无用，再原生替换；Neovim Lua + Nix 入口现已接入。先前 Heirline/Navic 原生替代已被用户后续重建要求覆盖；现恢复成熟界面插件与公式预览，OneDark 继续固定，主题选择器不恢复。完整 LaTeX 保留。当前状态见[重建记录](neovim.md)，性能结论需独立测量。
4. 在 Den 重构中，把桌面、开发、游戏、备份和服务器能力组合起来；实际主机只启用需要的能力，不把笔记本应用全集给服务器。
5. 每批实现后做模块求值、相关构建；涉及剪贴板、音频、截图、分享、游戏和编辑器交互时做运行验证。应用配置另作明确步骤。

初次评估完成的是仓库/锁定源码阅读、官方与具体社区资料核对、候选包的只读版本求值及文档整理。没有应用性能测量、真实屏幕共享/游戏回归、设备固件支持查询或备份恢复。后续音频/剪贴板清理的独立验证记录见执行计划；不以文档检查或先前系统构建结果代替运行验证。
