# AGENTS.md

开始任务前先查 [`docs/README.md`](docs/README.md) 的路由表，再读对应文档。

以下路径均相对仓库根目录；配置依据当前源码、`flake.lock` 锁定源码和实际运行行为。Den 负责组合，不改变这一证据优先级。

## 仓库

NixOS + Home Manager，Den + flake-parts。当前真实实例为单主机 `nixos-btw`、用户 `mayon`：Intel + NVIDIA 笔记本，使用 Umbriel 桌面。Home Manager 随 NixOS 重建，没有独立 switch。

Umbriel 是唯一图形会话；dwm/Xorg 会话已于 2026-11-05 移除。

| 路径 | 职责 |
|---|---|
| `flake.nix` | inputs 与 mkFlake 接线及 follows 策略 |
| `nix/default.nix`、`nix/den.nix` | flake-parts 导入和 Den schema/quirk 注册 |
| `nix/pkgs.nix` | 单一 nixpkgs 实例、包替换与本地 overlay、`pkgs.local` 第三方别名 |
| `nix/hosts.nix` | host schema 上的 `instantiate` 与 Home Manager 全局接线 |
| `nix/outputs.nix` | Neovim flake 包输出 |
| `nix/checks.nix` | 显式登记功能检查、契约检查、组合检查和架构检查 |
| `nix/dev.nix` | 开发 shell、formatter 与质量工具 |
| `aspects/system/` | 默认工具 schema、系统维护 |
| `aspects/hardware/` | 机型驱动与策略（Legion 笔记本） |
| `aspects/appearance/` | 外观契约、主题数据、壁纸、头像功能 |
| `aspects/desktop/` | 会话支持、共享 session、Umbriel、Noctalia shell（含 benchmark）、greeter |
| `aspects/cli/` | shell、terminal、herdr 与 CLI 工具 |
| `aspects/dev/` | 编辑器（neovim、vscode、jetbrains、editor-runtime）、语言、embedded、containers、virtual machines、AI agents |
| `aspects/apps/` | browser、communication、documents、media、file manager、gaming、science、voice input |
| `aspects/network/` | laptop network、port tools、packet capture、remote access、SakuraFrp 内网穿透 |
| `aspects/workspace/` | workspace-task、project-workbench |
| `bundles/` | 只通过 Den `includes` 组成的常用功能组合 |
| `inventory/` | 实体、硬件事实、用户身份、绑定选择、秘密声明 |
| `packages/` | 自写程序源码只放在这里；功能目录通过公开包使用，负责安装、快捷键与配置 |
| `lib/` | 至少两个功能目录共同使用的纯 helper；不是模块发现器 |
| `tests/checks/`、`tests/composition/`、`aspects/**/checks.nix` | 契约检查、跨功能组合与功能检查 |
| `secrets/` | sops 加密数据 |
| `docs/` | 现行文档，入口 [`docs/README.md`](docs/README.md) 按任务路由到文档、代码和检查；`docs/history/README.md` 是按月追加的执行记录索引，旧原文在 Git 标签 `history-archive-2026-11-06` |

`aspects/default.nix` 显式登记 feature 入口。资源、模块和配方就近放在功能目录，不会递归扫描成为模块。`bundles/default.nix` 只通过 `includes` 组合已登记 feature。真实实例只在 `inventory/` 声明；测试 fixture 不属于可部署主机清单。

九个领域目录是导航分类，不代表依赖层级。aspect ID 与目录路径解耦，迁移目录时 ID 保持稳定。`desktop/session` 提供会话无关的 shell/target 接线，`desktop/umbriel-session` 只贡献合成器与配置；`workspace-task` 是命令行与桌面共用的独立功能。Neovim Lua、插件/parser 与配置包位于 `aspects/dev/neovim/config/` 和同目录 `package.nix`、`plugins.nix`、`parsers.nix`；薄 flake 输出由 `nix/outputs.nix` 调用公开包工厂。

## 配置与数据边界

- 唯一的 nixpkgs 实例只在 `nix/pkgs.nix` 创建。功能通过 `pkgs.local.<名称>` 使用第三方 flake 包的原始 derivation 别名，通过具名 overlay（如 `gamemode`、`tumbler`）替换上游包。本仓库 Rust 工作区通过公开 `pkgs.mayonTui.{clash,tools}` 输出使用；`packages/mayon-tui/default.nix` 是包工厂。不得重新导入 nixpkgs 或新增自建实例。
- `nix/hosts.nix` 经 `den.schema.host` 以 `mkDefault` 提供 `instantiate` 和 HM 全局接线。`homeManagerArgs` 先在 host schema 边界设默认值，再以普通优先级交给 HM，因为 HM 会以普通优先级添加 `nixosConfig`；避免浅层 attrs 合并丢失 host 的 `inputs` 与 `hostFacts`。不要把某台机器的事实闭包捕获进通用接线。
- 功能间只使用 `includes` 做选择，实体 schema 接收输入，quirk/pipe 传贡献，公开模块选项合并模块设置，公开包工厂接收参数。只可引用 feature 的 `default.nix`、`contract.nix` 或 README 明确列出的公开导出；其他 Nix 文件均为私有。
- 有契约、主机侧内容或拥有配置/用户状态的 feature 必须提供 `README.md`，说明用途、输入、输出、拥有文件和移除后的状态。`checks.nix` 是显式登记的测试钩子，不作模块发现。
- inventory 的布局为 `inventory/users/<user>.nix`（跨主机身份），以及 `inventory/hosts/<host>/{default,facts,hardware-configuration,secrets}.nix` 和 `inventory/hosts/<host>/users/<user>.nix`（host facts、扫描配置、秘密声明与用户绑定）。inventory 只写实体、数据与选择，不放 `pkgs`、脚本、activation 或业务模块实现。硬件扫描模块和秘密模块导入为明确例外。
- 秘密不能进入 Nix 字符串、日志或 store；通过 sops 运行时文件/模板交给消费者。配置/资源迁移不等于删除应用数据。保留项目、模型、历史、登录状态、容器卷及 VM 镜像。
- 修改 workaround 前先读原因，按当前锁定源码或实际行为核验；历史测量有时间范围。当前 `flake.lock` 与源码优先，发现矛盾时更新说明。
- 服务生命周期与配置 writer 归属分别遵循 [`docs/service-policy.md`](docs/service-policy.md) 和 [`docs/config-ownership.md`](docs/config-ownership.md)。

## 代码注释

- Nix、Python、C、Rust、Lua 和 shell 注释用英文，说明为什么、约束和不明显的取舍；不写复述代码的 what，也不翻译已有正确注释。
- 不保留注释掉的代码；删除功能时同步删除其注释、README 和文档引用。注释必须与当前源码一致，过程和历史写进 [`docs/history/README.md`](docs/history/README.md)。
- 顶层文档与 feature README 沿用现有语言：`docs/` 用中文，feature README 可保持英文；不要为了统一语言重写所有说明。
- 注释与格式问题先交给 `nix fmt`（含 nixfmt、deadnix、statix、stylua、rustfmt）；`deadnix`/`statix` 是检查门，不自动删除被框架按 lambda 形状使用的绑定。

## 工作与验证

审核请求先给带路径和证据的发现，区分缺陷、可选改进和未验证推测。要求修改时完成实现、文档及相关验证。求值、构建、应用和实机验证是不同证据层级：不把前者写成后者。

```sh
git status --short
git diff --check
nix fmt                          # 会改文件；先查看已有改动
nix flake check --no-build --no-write-lock-file  # 求值，不证明构建成功
nix build --no-link --no-write-lock-file .#checks.x86_64-linux.treefmt
nix build --no-link --no-write-lock-file .#nixosConfigurations.nixos-btw.config.system.build.toplevel
```

按影响选择检查。纯文档检查链接、事实和格式；模块改动求值并构建相关输出；桌面/编辑器行为还需相应运行时证据。缺依赖或网络失败时报告限制，不宣称通过。Git flake 不含未跟踪文件；`path:.` 可能把 Git 忽略的本地文件带入 Nix store，使用前检查源范围，不能包含运行时秘密。临时求值新文件时只构造过滤后的源码快照，排除 `.work/`、`result*`、运行时状态与秘密明文。

构建不会应用配置。`nixos-rebuild switch` 会更改运行系统；只有任务明确包含应用配置时才执行。`nixos-rebuild test` 也会临时激活配置，不能当作只读构建检查。Home Manager 随 NixOS 一起重建，不支持独立 HM switch。系统入口为 `sudo nixos-rebuild switch --flake .#nixos-btw`（`nr`）；清理命令为 `nc`；开发环境为 `nix develop` 和 `nix develop .#cuda`。应用与回滚流程见 [`docs/operations.md`](docs/operations.md)。
