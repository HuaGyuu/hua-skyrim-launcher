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

> 当前版本：`0.3.5` · 许可证：GPL-3.0-or-later · 平台：Windows 10/11 x64
>
> 发布页与安装包：[github.com/HuaGyuu/hua-skyrim-launcher/releases](https://github.com/HuaGyuu/hua-skyrim-launcher/releases)

## 界面预览

默认是白色主调 + 天际蓝强调色；设置页可以切换“晴空 / 夜幕”模式，以及蓝、青、紫、金、玫瑰五种强调色。界面支持简体中文与 English，切换后立即生效。

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/home.png" width="100%" alt="浅色首页：最新存档"><br><sub>浅色首页：最新存档</sub></td>
    <td width="50%"><img src="docs/screenshots/instance-mods.png" width="100%" alt="实例 Mod 页：Mod 面板与文件冲突"><br><sub>实例 Mod 页：Mod 面板与文件冲突</sub></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/mod-browser.png" width="100%" alt="Mod 浏览（Nexus Mods）"><br><sub>Mod 浏览（Nexus Mods）</sub></td>
    <td><img src="docs/screenshots/ai-chat.png" width="100%" alt="AI 助手：对话与工具调用"><br><sub>AI 助手：对话与工具调用</sub></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/play-stats.png" width="100%" alt="游玩统计：每日游玩时长折线图"><br><sub>游玩统计：每日游玩时长折线图</sub></td>
    <td><img src="docs/screenshots/save-stats.png" width="100%" alt="存档详情：角色统计（Misc Stats）"><br><sub>存档详情：角色统计（Misc Stats）</sub></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/storage.png" width="100%" alt="存储空间：磁盘占用与分类"><br><sub>存储空间：磁盘占用与分类</sub></td>
    <td></td>
  </tr>
</table>

## 功能

- **共享本体，实例隔离**：一份 Skyrim SE 本体可挂载多个实例，每个实例拥有独立的 Mod、存档、INI、插件列表、根目录层与覆盖层，互不干扰。
- **主页与存档详情**：主页展示最后运行的实例与最新存档，可直接启动 / 停止游戏或进入实例；存档详情页展示角色信息、游戏内日期、可点击放大的封面截图与分类角色统计，并对比存档插件与当前实例的启用情况。
- **本体扫描与 SKSE**：自动扫描 Steam / Bethesda 注册表及常见安装位置，也可手动指定目录；启动前自动预检 SKSE、Address Library、RaceMenu 等与本体版本的兼容性，支持实例自带 `skse64_loader.exe` 或 `SkyrimSE.exe` 的整合包。
- **Mod 导入**：支持 `.zip` / `.7z`，导入前按顶层自动归类为游戏 Data、游戏根目录、实例配置 INI 或跳过；含 FOMOD 的整合包提供分步向导，只安装所选选项映射的文件。
- **Mod 管理与排序**：支持启用 / 停用、拖动调整优先级、按名称搜索，实时检查同名文件冲突并标出生效与被覆盖方；查看插件顺序，可手动排序或禁用插件，缺失前置时自动启用对应 Mod。
- **排序快照与 ENB / CS 预设**：每次修改自动保存快照（数量可调），也可手动命名保存与一键恢复；可将当前 Mod 开关、顺序与插件顺序保存为 ENB / Community Shaders / 自定义预设并一键切换。
- **外部工具与 Pandora**：可登记外部程序并用当前实例的 USVFS 环境运行，查看运行状态、退出码与日志；可一键下载安装 Pandora Behaviour Engine，生成的行为文件写入实例 `overwrite`。
- **Mod 浏览（Nexus Mods）**：支持关键词、分类、标签、语言与成人内容筛选，查看详情、图集、前置与文件列表，随机抽取与多收藏夹管理；搜索与详情无需 API Key，文件列表与前置解析需 Nexus 个人 API Key。启动器不提供下载，点「前往下载」在浏览器打开下载页。
- **Mod 翻译与 AI 推荐**：支持微软免登录翻译、Azure Translator、DeepL 与 AI 模型翻译，可在原文与译文间切换；AI 推荐可分析全部实例与收藏夹偏好，或按输入需求给出 Nexus 候选与推荐理由。
- **AI 助手**：支持 OpenAI、Anthropic、Gemini 协议，流式回复、Markdown 渲染、思考过程与思考强度选择；可读取实例、Mod、存档、统计、存储、错误中心与启动日志，并在明确要求时修改相关设置；支持粘贴图片并点击放大，报错弹窗可一键「询问 AI」，API Key 经 DPAPI 加密保存。
- **存档管理**：每个实例使用独立存档目录，创建时可选新存档、沿用 Steam 云存档或使用 Steam 云双向同步；支持实例间导入存档、删除单个或全部存档，以及手动备份与启动前 / 定时 / 退出后自动备份，备份可重命名、恢复与删除。
- **游玩统计**：自动累计每个实例的游玩时长，统计页展示总时长、每日折线、月热力图、每日明细与实例排名，可进入单个实例查看明细。
- **运行状态与错误排查**：运行中可随时停止该实例游戏；捕获游戏进程错误弹窗与 CrashLogger 崩溃日志，实例错误中心汇总预检结果、弹窗记录与 SKSE / RaceMenu / Papyrus 日志，支持导出诊断报告与开关该实例的 Papyrus 日志。
- **空间占用与数据目录**：存储页统计数据目录总占用，按实例拆分 Mod、存档、备份、日志等占用并列出最大 Mod，可清理缓存、临时文件、日志与自动备份；设置页可迁移或打开数据目录。
- **导出、导入与复制**：实例设置可将 Mod 列表、排序、预设与 INI 导出为 JSON（导入前预览）；也可把实例除存档与游玩统计外的全部内容打包为 ZIP 并还原；还可一键复制整个实例。
- **界面、语言与更新**：自绘无边框标题栏，晴空 / 夜幕主题与五种强调色，简体中文 / English 切换立即生效；可扩展多语言（见[添加新语言](#添加新语言)）；设置页可检查并在应用内下载安装更新。

## 使用

1. 通过 Steam 准备一份干净的 **Skyrim Special Edition** 本体，并安装与游戏版本匹配的 **SKSE**。
2. 启动 HSL（Hua Skyrim Launcher），点击“自动扫描游戏本体”；也可以手动选择包含 `SkyrimSE.exe` 与 `Data\Skyrim.esm` 的目录。
3. 新建实例，设置名称与主题色，并选择存档来源（新存档 / 沿用 Steam 云存档 / 使用 Steam 云同步）。
4. 在实例的“Mod”页点击“导入 Mod”选择 `.zip` / `.7z`，在导入向导里确认预扫描的顶层分类（游戏 Data / 游戏根目录 / 实例配置 INI / 跳过）后开始导入；导入后可调整启用状态和优先级。在“存档”页可从其他实例导入存档、手动备份、开启自动备份，或删除单个/全部存档（同时删除同名 `.skse` 共存档）；“备份”列表支持重命名、恢复和删除。
5. 在左侧「Mod 浏览」页搜索 Nexus Mods，点卡片看详情、选文件；先在该页「设置」里填好 Nexus API Key 和翻译设置。可在「下载与检测」里选择实例查看前置与当前 Mod 是否已导入，或点「前往下载」到浏览器下载页面。
6. 点击“启动游戏”，启动器会准备 USVFS 映射并通过 `skse64_loader.exe` 启动；运行期间按钮会变为“停止游戏”，可随时结束该实例的游戏并自动结算游玩时长。若游戏弹出插件错误对话框，启动器会捕获并提示。
7. 在左侧“统计”页查看总游玩时长与各实例时长；在“设置”页可检查更新、更改或打开数据目录、切换界面语言，以及调整主题外观。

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
`Hua Skyrim Launcher_0.3.5_x64-setup.exe`。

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

### 添加新语言

界面与后端文案都以中文原文作为 key，翻译放在 `locales/<语言代码>/` 下的 JSON 文件中：

```text
locales/
  languages.json     # 已注册语言：code / label / intl
  zh/ui.json         # 中文（可留空，中文直接使用 key）
  zh/backend.json
  en/ui.json         # 英文界面文案
  en/backend.json    # 英文后端文案
```

新增一门语言只需要：

```powershell
pnpm i18n:add ja 日本語 ja-JP
```

该命令会把英文词典复制到 `locales/ja/`，并在 `locales/languages.json` 里注册。翻译其中的 JSON 后重新构建即可：
前端由 Vite 自动加载，后端由 `build.rs` 自动嵌入二进制，不需要改任何代码。缺少的 key 会回退到中文原文。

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
