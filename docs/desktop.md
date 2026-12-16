---
summary: Umbriel 会话与共享 Noctalia shell 的桌面组成、服务与外观分工
read_when: 修改顶栏、通知、OSD、壁纸、锁屏、启动器、窗口规则、会话选择或应用主题接线
code: [aspects/desktop/session, aspects/desktop/umbriel-session, aspects/desktop/noctalia-shell, aspects/desktop/noctalia-benchmark, aspects/desktop/session-support, aspects/desktop/greeter]
checks: [desktop-composition, umbriel-session, unified-noctalia-session, greeter-tech, gtk-qt-theme, noctalia-config-schema, clipboard-bridge]
---

# 桌面

登录器（greetd + Noctalia Greeter，默认；可切回 gtkgreet）列出 **Umbriel** 这一个 Wayland 会话，它是唯一图形会话。桌面 shell、input method、GTK/Qt 会话支持和窗口规则都由共享 aspect 提供：`desktop/session` 是会话无关的 shell/截图/OCR/target 接线，`desktop/umbriel-session` 是合成器与其配置。参数值见 [visual.md](visual.md)，按键见 [keymap.md](keymap.md)，文件归属见 [config-ownership.md](config-ownership.md)。

## 共享 Shell（Noctalia）

- **顶栏**：Noctalia 的 32px 全透明栏。左侧工作区编号（当前 blue、占用 brightFg、空 on_surface 且 Noctalia 对未占用编号再降权）、窗口标题（沿用上游 80/260 px 像素上限），右侧托盘、网络、电池、`CPU`/`MEM` 标签、取色器（Noctalia 5.7 `color_picker`：点击冻结屏幕取色并复制 `#RRGGBB`，合成器无截屏协议时组件自行隐藏）、通知、控制中心与中文日期时间（`%m月%d日 %H:%M`）；CPU/内存采样 2 s；GPU、网络、磁盘采样均为 0，不采样也不排 wakeup（没有组件读取这些值）。本地 Noctalia 插件（最小化计数）随 Mango 会话移除，顶栏不再有 eye-off 计数。
- **启动器与面板**：`Alt+Space` 打开 Noctalia launcher；`Super+V` 打开剪贴板历史面板；`Super+W` 打开壁纸面板（浏览 `~/Pictures/Wallpapers`，`managed/` 为内置 18 张、`local/` 为用户图）；`Super+Shift+Escape` 打开会话面板。没有 Dock、Launchpad 或第二套启动器。
- **通知与 OSD**：Noctalia 统一绘制通知、音量/亮度/麦克风 OSD 和键盘锁定提示；OSD 在底部居中（`bottom_center`，`offset_y` 48），通知保持右上。音量、亮度、麦克风与媒体键都通过 Noctalia IPC 转发，不再有 swayosd 或直接调用 playerctl 的媒体键。
- **壁纸与锁屏**：Noctalia 绘制壁纸，壁纸面板只浏览 `~/Pictures/Wallpapers`（HM 只维护 `managed/` 链接，`local/` 用户数据不动）；`Super+Alt+L` 调用 Noctalia 锁屏，通过登录 PAM 栈认证。没有 swaybg/sweetbgd/Matuwall/swaylock/swayidle。
- **优化配置**：`shell.offline_mode = true`（关闭 palette/天气/定位的周期 HTTP）、关闭 weather/calendar/community templates/screen time、剪贴板历史上限 50、动画跟随 `palette.reducedMotion`；`system.monitor` 只保留顶栏实际显示的 CPU/内存采样，其余采样组为 0。生成配置由 `noctalia-config-schema` 检查调用锁定的 `noctalia config validate` 按 shell 自身 schema 校验。

## 会话

- **Umbriel**：Noctalia 家族合成器（nixpkgs 26.11 `programs.umbriel`，wlroots + SceneFX），是唯一的 display-manager session。`home.nix` 按 host facts 生成 `config.toml`：eDP-1 2560×1600@165、**scale 1.5**、scrolling 布局、12 px gap、2 px border/18 px radius、One Dark 派生色，以及启动/终端/文件/窗口/工作区/scratchpad/截图/媒体键位和 Noctalia IPC（launcher/clipboard/session/wallpaper、音量/亮度/媒体键）；配置在检查里用 `umbriel config validate` 验证。Xwayland 懒启动，portal 由 `xdg-desktop-portal-umbriel` 提供。
- **登录选择**：Noctalia Greeter 从 `share/wayland-sessions` 列出 Umbriel 并默认选中；会话身份变量由 `start-umbriel` 导出。

## 服务

Umbriel 在启动 `graphical-session.target` 前把 `WAYLAND_DISPLAY`/`XDG_SESSION_TYPE` 导入 systemd user manager，因此同一套 unit 在会话里可用：

- `noctalia.service`（`Type=notify`）、`polkit-gnome-authentication-agent-1.service`、`clipboard-bridge.service` 由 `nixDotfiles.graphicalSessionTargets` 列表里的唯一 target（`graphical-session.target`）`WantedBy`；三者都 `After`/`PartOf` 该 target，因此在合成器导入 `WAYLAND_DISPLAY` 后启动，并随会话一起停止。Noctalia 在配置文件变化时由 `X-Restart-Triggers` 触发重启。
- `clipboard-bridge.service` 只在 `WAYLAND_DISPLAY` 存在时启动（`ExecCondition`），异常退出才重启；载荷临时文件放在 `$XDG_RUNTIME_DIR/clipboard-bridge/`，启动时清理上次残留，不再往 `/tmp` 写剪贴板内容。
- `desktop-benchmark.service` 在登录后 90s/300s 写 idle 快照到 `~/.local/state/noctalia-bench/`，用于跨 generation 比较（`Type=exec`，不阻塞 HM activation）。快照带 `/proc/stat` 的 fork/ctxt/intr 累计值与关键进程的 CPU/上下文切换累计值，两次快照相减即 210 s 空闲窗口内的实际触发率；`--snapshot-once` 可手动取一次样本。
- fcitx5、GTK/Qt、X resources 由 `graphical-session-support` 挂到 `graphical-session.target`。
- 生命周期与重启策略见 [service-policy.md](service-policy.md)；配置写入者见 [config-ownership.md](config-ownership.md)。

## 窗口规则

唯一规则表在 `aspects/desktop/umbriel-session/home.nix` 的 `settings.window_rule`：Luciole 选择器、polkit 认证代理、portal 文件选择/设置对话框默认浮动；`mayon-*` 工具窗口（临时终端、Yazi、btop、Clash TUI、工具箱、Bilibili TUI）以 0.82×0.72 浮动打开。没有逐 app-id 的置顶/贴边/逐工作区布局规则；全局布局为 scrolling，窗口边框、圆角、间距与模糊/阴影参数同 [visual.md](visual.md)。

## 跨应用外观分工

| 应用 | 方式 |
|---|---|
| GTK3 / Thunar | adw-gtk3-dark；HM 把 One Dark CSS 渲染进 `gtk-3.0/gtk.css`；CSD 阴影边距清零，窗口边框、圆角与浮动阴影统一由 Umbriel 绘制（否则 Firefox 等 CSD 客户端会在圆角内侧露出方块状深色阴影） |
| GTK4 | 保留 libadwaita 控件；HM 渲染 `gtk-4.0/gtk.css` |
| Qt | qt6ct + Fusion，只读 QSS，既有 GUI 偏好保留；activation 把 Noctalia Qt 模板遗留的 `colors/noctalia.conf` 悬空调色板路径迁回 `one-dark.conf`；Octave 与 MATLAB 自带 Qt 6，不再维护 qt5ct，Qt 5 工具由各自默认主题渲染 |
| KDE 组件 | `kdeglobals` 配色与图标（否则会回到亮色） |
| Firefox | 单一 seed 维护 `userChrome.css` 标记块，页面不反色 |
| Fcitx5 | SVG 主题，横排 7 项；`~/.config/fcitx5` 归用户，`profile`/`classicui.conf` 由 activation 首次 seed（Rime 默认），之后 GUI 可写 |
| Kitty、btop、Yazi | HM 独占渲染 |
| Zathura、Obsidian | documents 自己渲染的 palette 文件/snippet |

Kitty 背景要和 Neovim `Normal` 同步（OSC 11），否则四周出现色框。

## 排障

- 主题改动后 Qt、输入法没变：`systemctl --user restart fcitx5-daemon.service`，已运行的应用要重开。
- 锁屏不能解锁：确认 Noctalia 锁屏通过登录 PAM 栈认证；锁屏中不要重启会话服务。
- 某个会话没有顶栏：`systemctl --user status noctalia.service`，确认该 session target 已 active 且 unit 没被 `reset-failed` 挡住。
- HM 报 “would be clobbered by backing up”：目标旁已有 `*.backup`，先看内容，改名加时间戳，不删除。
- HM 报 “Existing file … would be clobbered”（非备份冲突）：`~/.config` 下某个 HM 管理的链接被外部工具改成了普通文件或指到解析后的 store 目标。删掉该路径后重跑 activation（或 `systemctl restart home-manager-mayon.service`），让 HM 自己重建链接；不要手工把 managed 链接恢复成 `readlink -f` 的结果。
- `nixos-rebuild switch` 结束要确认 `systemctl status home-manager-mayon.service` 为 active (exited)：系统切换成功但 HM activation 失败时，NixOS generation 已更新而用户配置仍是旧的。
- 服务重启失败：先查残留旧进程是否占着 D-Bus 名或单实例锁，结束后 `reset-failed` 再启动。

隔离截图与通用陷阱见 [operations.md](operations.md#隔离视觉验证)。旧版说明归档在 [history/README.md](history/README.md)。
