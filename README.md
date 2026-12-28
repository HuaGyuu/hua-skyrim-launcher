# HSL · 花际启动器

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](https://www.gnu.org/licenses/gpl-3.0.html)
[![GitHub release](https://img.shields.io/github/v/release/HuaGyuu/hua-skyrim-launcher)](https://github.com/HuaGyuu/hua-skyrim-launcher/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-2f7ff0.svg)](#)
[![GitHub stars](https://img.shields.io/github/stars/HuaGyuu/hua-skyrim-launcher)](https://github.com/HuaGyuu/hua-skyrim-launcher)

简体中文 | [English](README.en.md)

**HSL**（**Hua Skyrim Launcher**，中文名“花际启动器”）是一个面向《The Elder Scrolls V: Skyrim Special Edition》的轻量实例启动器。

它不提供游戏下载，而是使用你自己准备好的游戏本体；在这个共享本体之上创建多个互相隔离的实例，
每个实例拥有独立的 Mod、存档、INI、插件列表和根目录层。启动时通过 SKSE 进入对应的实例，
不会把当前实例的 Mod 文件写回共享本体，也不会与其他实例共用存档。

> 当前版本：`0.1.7` · 许可证：GPL-3.0-or-later · 平台：Windows 10/11 x64
>
> 发布页与安装包：[github.com/HuaGyuu/hua-skyrim-launcher/releases](https://github.com/HuaGyuu/hua-skyrim-launcher/releases)

## 界面预览

默认是白色主调 + 天际蓝强调色；设置页可以切换“晴空 / 夜幕”模式，以及蓝、青、紫、金、玫瑰五种强调色。界面支持简体中文与 English，切换后立即生效。

![浅色首页](docs/screenshots/home-light.png)

![浅色实例页](docs/screenshots/instance-light.png)

![新建实例时选择存档来源](docs/screenshots/create-instance.png)

![从其他实例导入存档](docs/screenshots/saves-import.png)

![浅色设置页](docs/screenshots/settings-light.png)

![深色设置页](docs/screenshots/settings-dark.png)

## 功能

- **共享本体，实例隔离**：一份 Skyrim SE 本体可以挂载多个实例；每个实例单独保存 `mods`、`saves`、`config`、`plugins.txt` 与 `overwrite`。
- **自动扫描游戏本体**：自动检查 Steam 注册表、Steam 库目录、Bethesda 注册表项与常见安装位置，也可以随时手动指定目录。
- **新建实例时选择存档来源**：可以选择“新存档”从空存档开始，或选择“沿用 Steam 云存档”，把本机 `文档\My Games\Skyrim Special Edition\Saves` 中已与 Steam 云同步的存档复制进新实例（原存档不会被修改）。
- **运行状态与停止游戏**：启动器通过 USVFS 助手的进程存活状态监视游戏会话。游戏运行期间，主页卡片与实例页的“启动游戏”按钮会变为“停止游戏”并显示已运行时长；停止时会结束该实例的游戏进程树，不影响其他实例。关闭启动器后重新打开，也会尽量重新接管仍在运行的游戏会话（记录保存在数据目录的 `runtime/sessions/`）。
- **游戏内错误弹窗捕获**：监视游戏进程弹出的错误对话框（例如 `skee64.dll` 插件报错、版本不匹配、缺少 Address Library），在启动器内即时弹出错误提示，同时把弹窗内容写入实例 `logs/game-error-*.log`，并纳入“导出诊断信息”报告，不再“静默无日志”。
- **启动前兼容性预检**：启动游戏前自动检查已启用的 Mod：SKSE 运行时 DLL 与本体版本是否匹配（例如 1.5.97 本体启用了 AE 版 SKSE 2.3.1）、是否有 SKSE 脚本包覆盖 `Data\Scripts`、RaceMenu SE / AE 是否混用、Address Library 是否提供与本体匹配的数据库等；发现问题时弹窗说明原因与建议，可选择处理后启动或“仍然启动”。实例概览也会显示预检结果，可随时重新检查。
- **实例错误中心**：实例概览的“错误中心”汇总兼容性预检、系统弹窗记录、SKSE / RaceMenu（skee64）/ CrashLogger / Papyrus 日志中的错误摘要，并可展开查看日志原文。每次游戏会话结束时会把共享文档目录中的 SKSE / Papyrus / 崩溃日志按实例快照保存到 `logs/skse-*/`；还可在错误中心一键开启或关闭该实例的 Papyrus 脚本日志（写入实例 `config\Skyrim.ini` 的 `[Papyrus] bEnableLogging`）。
- **游玩时长统计**：自动累计每个实例的游玩时长（游戏退出或停止时结算），在“统计”页查看总游玩时长、各实例时长排名与占比、上次游玩时间与当前运行中的游戏。
- **应用内检查与下载更新**：设置页“软件更新”可检查 GitHub 最新 Release；发现新版本后展示更新说明与安装包大小，在应用内下载（带进度条）并启动安装程序（以 `/UPDATE` 模式保留现有数据与安装位置）。
- **可更改数据目录**：设置页可把数据目录迁移到任意空目录：自动复制已有实例、Mod、存档与设置（旧目录原样保留作为备份），并写入 `%APPDATA%\HuaSkyrimLauncher\data-root.txt` 记住位置；也可恢复默认目录。游戏运行期间禁止迁移。当前数据目录也可在设置页直接打开。
- **实例间导入存档**：在实例的“存档”页可以把另一个实例的存档导入当前实例；导入前会自动备份当前存档，同名 `.ess` 不会覆盖。
- **删除存档**：实例“存档”页的每张存档卡片都有删除按钮。确认后会删除该 `.ess` 存档以及同名的 `.skse` 共存档；删除前会自动把当前存档备份一次（备份会出现在“备份”列表，历史备份不会被一并删除）。游戏运行期间禁止删除存档。删除的存档本身无法撤销，只有备份里的副本可以找回。
- **缺失前置自动修复**：如果某个插件的缺失前置恰好由已导入（但未启用）的 Mod 提供，启动器会在导入 Mod 和启动游戏时自动启用该 Mod，并把它调整到依赖它的 Mod 之前；概览里也提供“自动修复前置”按钮。
- **错误详情与导出**：启动失败等错误会弹出完整错误信息，可复制或导出为诊断报告；报告包含实例 Mod/插件列表、缺失前置、最近启动日志、SKSE 日志和崩溃日志。实例页还提供“导出诊断信息”按钮，游戏内插件报错时也能导出排查材料。
- **通用 Mod 导入向导**：支持 `.zip` / `.7z`；导入前先预扫描压缩包，把条目按顶层自动归类为游戏 `Data`、游戏根目录、实例配置 INI（写入该实例 `config/`）或跳过，并在向导里展示文件数与示例路径，可逐组手动修改后再安装。借助 USVFS，一个整合包/前置包导入后只作为该实例的一个 Mod 生效，其它实例与共享本体不受影响。FOMOD 只按文件类型分类、不执行其中的选项脚本；`.rar` 仍暂不支持。
- **启用、停用与优先级**：按列表顺序决定文件覆盖优先级；排在顶部的 Mod 文件优先。新导入的 Mod 默认排在列表底部（优先级数字最大、优先级最低），不会默认覆盖已有 Mod。
- **插件列表与前置检查**：读取 TES4 插件头部的 MAST 记录，按 master 依赖排序，发现缺失前置时阻止启动并给出说明。
- **独立存档与自动备份**：使用每实例唯一的虚拟存档目录；启动前自动备份已有存档（保留最近 12 份自动备份），也支持手动备份。
- **独立 INI**：每个实例一份 `Skyrim.ini` / `SkyrimPrefs.ini`，不会更改真实“文档”目录里的配置。
- **每个实例自己的 ENB / ReShade / DLSS 层**：这些不在 `Data` 下的文件可以作为根目录 Mod 导入，仅对当前实例生效。
- **好看的桌面体验**：自绘无边框标题栏、白色主调 + 蓝色强调色、可切换晴空/夜幕与五种强调色、实例卡片、页面/页签/弹窗/列表动效，并支持 `prefers-reduced-motion`。
- **中英双语界面**：设置页提供“界面语言 / Language”切换（简体中文 / English），切换立即生效并记住选择；整个界面、提示、后端报错、兼容性预检和错误中心都会跟随语言。首次启动没有记录时跟随系统语言（中文系统为中文，其余为英文）。
- **无黑屏启动**：主窗口在前端首帧绘制完成后再显示（并有超时兜底），不再先露出深色空窗口。

### 当前限制

- FOMOD 不会执行其中的选项脚本：检测到 `fomod/` 时默认跳过，其余文件按顶层分类（可在向导中修改）；需要精细选项的 Mod 请先用其他工具处理，或把选项文件整理成普通目录结构再导入。
- 暂不支持 `.rar`；请转换为 `.zip` / `.7z`。
- 加载顺序使用“官方 master 优先 + 插件 master 依赖 + Mod 优先级”的确定性排序，尚未接入 LOOT 规则库，也没有冲突补丁生成。
- 暂未提供单独禁用某个插件的界面，也仍没有“一键恢复历史备份”的界面；需要恢复时，可从数据目录中该实例的 `backups\saves\` 手动复制备份。删除的存档本身无法撤销，只有备份里的副本可以找回。
- 根目录里已经存在的 ENB / ReShade / 游戏本体文件属于共享层；要让它们按实例隔离，请把这类文件作为根目录 Mod 导入实例，并保持共享本体干净。
- 游玩时长只统计**由启动器启动**的游戏会话：在游戏退出或被停止时结算。若启动器在游戏运行中被关闭，会在下次启动启动器时按最后心跳时间补记；直接在 Steam 启动游戏的时长不会计入。
- 游戏内错误弹窗捕获只针对由启动器启动、且弹窗由游戏进程树创建的 Windows 标准对话框（`#32770`）；不会捕获游戏内渲染界面（如 SkyUI 提示、RaceMenu 自绘的 “SKSE script version mismatch” 提示）或其他工具进程的弹窗。这类不写日志的自绘提示由“启动前兼容性预检”提前检查常见原因（SKSE 运行时/脚本版本、RaceMenu SE/AE、Address Library）。
- Papyrus 日志由游戏写入共享的“文档\My Games\Skyrim Special Edition\Logs\Script”目录，启动器在游戏会话结束时把它与 SKSE / CrashLogger 日志快照到对应实例的 `logs\skse-*/`；在启动器之外直接运行游戏产生的日志不会归入实例快照。
- 检查更新需要能访问 GitHub；若网络受限会给出失败提示，不影响其它功能。
- 一个实例绑定一个已登记的本体；如果同时管理 1.5.97 和 1.6.x，请分别登记两个本体。
- “沿用 Steam 云存档”只会在创建实例时把本机已有的云同步存档复制到实例；之后实例存档独立保存在本地，启动器不会把实例存档回写或同步到 Steam 云。
- **Mod 与 SKSE 插件必须匹配本体版本**：例如 1.5.97 本体应使用 SE 版 SKSE 2.0.20、SE 版 RaceMenu 和对应的 Address Library；RaceMenu Anniversary Edition 0.5.x、OpenRaceMenu 的 AE 构建和 SKSE64 2.3.1（`skse64_1_7_104.dll`）等 AE 构建不能用于 1.5.97，否则会出现 `skee64.dll ... failed to open address library file` 之类的插件错误。
- 游戏内插件弹出的错误提示（例如 `skee64.dll` 的报错）由游戏进程直接显示，启动器无法拦截；可以在实例页“导出诊断信息”，把 SKSE 与崩溃日志一起发出来排查。

## 使用

1. 通过 Steam 准备一份干净的 **Skyrim Special Edition** 本体，并安装与游戏版本匹配的 **SKSE**。
2. 启动 HSL（Hua Skyrim Launcher），点击“自动扫描游戏本体”；也可以手动选择包含 `SkyrimSE.exe` 与 `Data\Skyrim.esm` 的目录。
3. 新建实例，设置名称与主题色，并选择使用“新存档”或“沿用 Steam 云存档”。
4. 在实例的“Mod”页点击“导入 Mod”选择 `.zip` / `.7z`，在导入向导里确认预扫描的顶层分类（游戏 Data / 游戏根目录 / 实例配置 INI / 跳过）后开始导入；导入后可调整启用状态和优先级。在“存档”页可从其他实例导入存档、手动备份，或删除存档（删除前会自动备份当前存档，并同时删除同名 `.skse` 共存档）。
5. 点击“启动游戏”，启动器会准备 USVFS 映射并通过 `skse64_loader.exe` 启动；运行期间按钮会变为“停止游戏”，可随时结束该实例的游戏并自动结算游玩时长。若游戏弹出插件错误对话框，启动器会捕获并提示。
6. 在左侧“统计”页查看总游玩时长与各实例时长；在“设置”页可检查更新、更改或打开数据目录、切换界面语言，以及调整主题外观。

启动器数据默认位于：

```text
%LOCALAPPDATA%\hua-skyrim-launcher\
  config.json
  instances\<实例 ID>\
    instance.json
    mods\<Mod ID>\data|root
    saves\
    config\          # 虚拟的“文档\My Games\Skyrim Special Edition”
    localappdata\    # 虚拟的 %LOCALAPPDATA%\Skyrim Special Edition
    overwrite\data|root
    logs\
    backups\saves\
  runtime\           # 内置的 USVFS 启动助手与运行库
```

## 构建

### 环境

- Windows 10/11 x64
- [Rust](https://rustup.rs/) stable MSVC 工具链
- Node.js 20+ 与 pnpm
- Visual Studio（含 C++ 桌面开发工具与 CMake；用于构建 USVFS 启动助手）
- WebView2 Runtime（Windows 11 自带；Windows 10 通常已随 Edge 安装）

### 步骤

```powershell
# 1. 前端依赖
pnpm install

# 2. 构建 C++ USVFS 启动助手（会输出到 helper/bin）
.\scripts\build-helper.ps1

# 3. 开发运行
pnpm tauri dev

# 4. 只构建可执行文件
pnpm tauri build --no-bundle

# 5. 构建 Windows NSIS 安装包（setup.exe）
pnpm tauri build
```

NSIS 安装包输出在 `src-tauri\target\release\bundle\nsis\`，文件名形如
`Hua Skyrim Launcher_0.1.7_x64-setup.exe`。

> 应用内更新检查依赖 Windows 自带的 `curl.exe` 访问 GitHub API 与 Release 资源；`/UPDATE` 安装模式会保留数据目录、快捷方式与已记住的安装位置。

安装包会独立记住上次选择的安装目录（即使卸载注册信息丢失也能恢复），升级时不会重置到默认位置。

如果使用 VS 18 的 CMake 生成器遇到 v143 工具集问题，`scripts/build-helper.ps1` 会自动使用
Visual Studio 开发环境 + Ninja 构建；这是当前验证过的路径。

### 测试

```powershell
cd src-tauri
cargo test
cd ..
pnpm check
pnpm build
```

## 架构

```text
Svelte UI
   │ Tauri commands
Rust 内核（实例 / Mod / 插件 / 存档 / 启动配置）
   │ 生成 TSV 启动计划 + 内嵌启动助手
C++ USVFS 助手（只在游戏进程树内可见的虚拟文件系统）
   └─ skse64_loader.exe → SkyrimSE.exe
```

- 游戏本体本体只读地参与映射；Mod 目录和每实例覆盖目录按优先级叠加到 `Data` 与游戏根目录。
- 存档通过每实例唯一的 `sLocalSavePath=Saves\__HSL_<id>__\` 重定向，并把该虚拟目录映射到实例 `saves`。
- `Skyrim.ini`、`SkyrimPrefs.ini`、`plugins.txt`、`loadorder.txt` 使用文件级映射重定向到实例目录。
- 游戏或工具在 `Data` / 游戏根目录创建的新文件写入实例的 `overwrite`，不会污染共享本体。

## 许可证

本项目以 **GNU General Public License v3.0 or later**（GPL-3.0-or-later）发布：

- 完整条款：[LICENSE](LICENSE)（GNU GPL v3 标准文本，未作修改）
- Copyright (C) 2026 HuaGyuu
- 第三方组件与对应源码说明见 [NOTICE.md](NOTICE.md)

## 第三方与许可

本项目以 **GNU GPL v3 或更高版本** 发布；完整条款见 [LICENSE](LICENSE)，第三方声明见 [NOTICE.md](NOTICE.md)。

USVFS 归属声明（按 USVFS 许可证要求）：

> **usvfs - User-Space Virtual File System, Copyright (C) Sebastian Herbord**
>
> ModOrganizer2 Team · <https://github.com/ModOrganizer2/usvfs>

USVFS 以 GPLv3 及 GPLv3 第 7 条附加许可授权；对应源码位于 `third_party/usvfs/`（v0.5.7.2），
SDK 与运行库位于 `third_party/usvfs-sdk/`。`helper/bin/` 中还随附了 Microsoft Visual C++
运行库的可再分发文件，适用 Microsoft 的许可，详见 `NOTICE.md`。

## 致谢

- [Mod Organizer 2](https://github.com/ModOrganizer2/modorganizer) 与 USVFS 项目：虚拟文件系统与大量可参考的启动/映射实践。
- Svelte、Tauri、zip-rs、sevenz-rust2、rfd 及所有开源依赖的作者。
