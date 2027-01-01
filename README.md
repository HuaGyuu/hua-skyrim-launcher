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

> 当前版本：`0.3.4` · 许可证：GPL-3.0-or-later · 平台：Windows 10/11 x64
>
> 发布页与安装包：[github.com/HuaGyuu/hua-skyrim-launcher/releases](https://github.com/HuaGyuu/hua-skyrim-launcher/releases)

## 界面预览

默认是白色主调 + 天际蓝强调色；设置页可以切换“晴空 / 夜幕”模式，以及蓝、青、紫、金、玫瑰五种强调色。界面支持简体中文与 English，切换后立即生效。

![浅色首页：最新存档](docs/screenshots/home-light.png)

![实例 Mod 页：Mod 面板与文件冲突](docs/screenshots/instance-mods-light.png)

![Mod 浏览（Nexus Mods）](docs/screenshots/mod-browser-light.png)

![AI 助手：对话与工具调用](docs/screenshots/ai-chat-light.png)

![游玩统计：每日游玩时长折线图](docs/screenshots/play-stats-light.png)

![存档详情：角色统计（Misc Stats）](docs/screenshots/save-stats-light.png)

![存储空间：磁盘占用与分类](docs/screenshots/storage-light.png)

## 功能

- **共享本体，实例隔离**：一份 Skyrim SE 本体可以挂载多个实例；每个实例单独保存 `mods`、`saves`、`config`、`plugins.txt` 与 `overwrite`。
- **独立主页**：左侧导航「主页」为默认页面，左侧显示当前角色的最新存档、实例选择、开始 / 停止游戏与进入实例，右侧展示最新存档摘要；默认选中最后运行的实例，可用「查看详情」进入存档详情页。全屏窗口下卡片自适应伸展，并用 8 项角色统计亮点（已发现地点、已完成任务、已清理地下城、技能提升、已读书籍、游戏内天数、获得金币、搜刮箱子）填补底部空白，矮窗口自动隐藏这些亮点。
- **存档详情页**：从主页「查看详情」或「实例 → 存档」中的存档卡片进入，左上角「返回」会回到进入前的页面（主页或实例的存档页）。页面展示存档封面、角色名、等级、种族、性别、经验、位置、文件大小、存档编号、文件名，以及从存档本体读取的真实游戏内日期与时间（如 `4E 201年 末种月 20日 01:57`）；主页「最新存档」与存档详情页中的存档截图均可点击放大查看。接入 Misc Stats 角色统计：展示 104 项可读统计，按常规、任务、战斗、魔法、制作、犯罪、DLC 七类分组，零值项弱化显示。插件区对比存档与当前实例的启用列表，未启用插件单行显示并在超出时右侧渐隐；点「显示全部」弹窗列出全部存档插件，并标明当前实例已启用 / 未启用状态。
- **自动扫描游戏本体**：自动检查 Steam 注册表、Steam 库目录、Bethesda 注册表项与常见安装位置，也可以随时手动指定目录。
- **新建实例时选择存档来源**：有三种方式：**新存档** 从空存档开始；**沿用 Steam 云存档** 在创建时把本机 `文档\My Games\Skyrim Special Edition\Saves` 中已与 Steam 云同步的存档复制进新实例（原存档不会被修改）；**使用 Steam 云同步** 让实例存档与这个 Steam 云存档目录双向镜像——启动前拉取 Steam 已下载的存档，退出后把新存档写回，交给 Steam 上传（较新文件优先，不删除）。这会改写 Steam 云存档（较新的实例存档会覆盖云端同名存档）；在实例中删除存档不会删除云存档，下次启动会重新拉回。
- **运行状态与停止游戏**：启动器通过 USVFS 助手和游戏进程 `SkyrimSE.exe` 的存活状态共同监视游戏会话（`SkyrimSE.exe` 一退出就视为游戏结束，即使 USVFS 里还有 NVIDIA `nvngx_update.exe` 之类的残留子进程）。游戏运行期间，主页卡片与实例页的“启动游戏”按钮会变为“停止游戏”并显示已运行时长；停止时会结束该实例的游戏进程树，不影响其他实例。关闭启动器后重新打开，也会尽量重新接管仍在运行的游戏会话（记录保存在数据目录的 `runtime/sessions/`）。
- **游戏内错误弹窗捕获**：监视游戏进程弹出的错误对话框（例如 `skee64.dll` 插件报错、版本不匹配、缺少 Address Library），在启动器内即时弹出错误提示，同时把弹窗内容写入实例 `logs/game-error-*.log`，并纳入“导出诊断信息”报告，不再“静默无日志”。如果游戏没有弹窗而是直接崩溃，CrashLogger 写出的 `crash-*.log` 也会在会话结束时被识别并弹出崩溃提示，同样可导出诊断报告。
- **启动前兼容性预检**：启动游戏前自动检查已启用的 Mod：SKSE 运行时 DLL 与本体版本是否匹配（例如 1.5.97 本体启用了 AE 版 SKSE 2.3.1）、是否有 SKSE 脚本包覆盖 `Data\Scripts`、RaceMenu SE / AE 是否混用、Address Library 是否提供与本体匹配的数据库等；发现问题时弹窗说明原因与建议，可选择处理后启动或“仍然启动”。预检会先看实例里是否有 Mod 在 `root` 提供 `SkyrimSE.exe`（例如 1.5.97 降级前置包），有则按这份实际运行的版本检查；多个 Mod 提供同名 `EngineFixes.dll` 时也会提醒按优先级确认生效版本。实例概览也会显示预检结果，可随时重新检查。
- **实例错误中心**：实例概览的“错误中心”汇总兼容性预检、系统弹窗记录、SKSE / RaceMenu（skee64）/ CrashLogger / Papyrus 日志中的错误摘要，并可展开查看日志原文。每次游戏会话结束时会把共享文档目录中的 SKSE / Papyrus / 崩溃日志按实例快照保存到 `logs/skse-*/`；还可在错误中心一键开启或关闭该实例的 Papyrus 脚本日志（写入实例 `config\Skyrim.ini` 的 `[Papyrus] bEnableLogging`）。
- **游玩时长统计**：自动累计每个实例的游玩时长（游戏退出或停止时结算），并按本地日期记录每日游玩时长（旧记录会从 `logs/launch-*.log` 自动回填）。在“统计”页可查看总游玩时长、每日游玩时长折线图、**月热力图**与每日明细、各实例时长排名；点某个实例可进入该实例的统计页，查看它的每日折线与最近游玩记录。
- **AI 助手**：左侧「AI」打开独立的 AI 页面，底部输入框右下角可选择模型并发送，下方显示上下文占用、Token 用量与缓存命中率（悬停查看明细），上方提供可横向滚动的快捷输入；右上角可新建对话并展开历史对话侧栏。供应商支持 OpenAI、Anthropic、Gemini 协议，可设置 Provider ID、显示名称、接口地址与密钥，既能自动获取可用模型，也能手动添加模型；对话以流式输出显示，支持 Markdown 渲染、思考过程展示和思考强度选择；在输入框中按 Ctrl+V 可直接粘贴图片（最多 4 张，单张不超过 8 MB，过大的图片会自动压缩），图片会以缩略图显示在输入框上方与消息气泡内，随消息一起发送给模型（支持 OpenAI、Anthropic、Gemini 协议）并保留在会话历史中；输入框上方与消息气泡内的图片均可点击放大预览。AI 可以读取启动器的实例、Mod、存档、游玩统计、存储占用、错误中心与启动日志，并在你明确要求时修改实例名称/主题色、存档备份设置、Mod 启用状态与顺序、Mod 浏览与翻译设置。报错弹窗还提供「询问 AI」按钮：一键把错误标题、实例与完整错误信息填入 AI 输入框，确认后即可发送（输入内容可继续编辑）。API Key 使用 Windows 凭据保护（DPAPI）加密保存在本机。
    - **AI 翻译与 AI Mod 推荐**：Mod 浏览设置的翻译引擎新增「AI 模型」，可选择 AI 助手已保存的模型进行 Mod 名称与简介翻译；Mod 浏览设置中可指定「AI 推荐模型」与思考强度。思考强度档位从供应商返回的模型信息读取（如 `reasoning_levels`、`supported_reasoning_levels`），旧配置会自动补拉模型信息；模型未声明档位时才使用通用档位，当前模型不支持的档位不会发送给供应商。Mod 浏览页的「AI 推荐」页签提供「自动分析」和需求输入框：点击自动分析会分析全部实例的已安装 Mod 与插件，并把收藏夹里的 Mod 一并纳入偏好分析（同时排除已安装与已收藏的 Mod）；按需求推荐只根据输入内容搜索真实的 Nexus Mods 候选，给出 Mod 与推荐理由。候选生成会补充经典 Mod 名称关键词并按点赞数排序，成人/NSFW 需求会放开 Nexus 的成人内容过滤并只从标注为成人的候选中挑选。
- **应用内检查与下载更新**：设置页“软件更新”可检查 GitHub 最新 Release；发现新版本后展示更新说明与安装包大小，在应用内下载（带进度条）并启动安装程序（以 `/UPDATE` 模式保留现有数据与安装位置）。
- **实例配置导出与导入**：在实例「设置 → 实例导入导出」里，可把当前实例的 Mod 列表与启用状态、Mod 顺序、插件顺序、预设以及 INI 设置导出成一个 JSON 文件（不含 Mod 文件和存档）。导入前会先显示预览：配置中的 Mod、与当前实例匹配的 Mod、未安装的 Mod、当前实例额外的 Mod、启用状态变化数与预设数；确认后才会应用。导入前会自动留一份排序快照；同名预设会自动追加“（导入）”后缀；未安装的 Mod 跳过，当前实例独有的 Mod 保留并排在列表末尾；可选择是否同时导入 INI，导入前会把原 INI 备份到实例的 `config/ini-backups/`，并把 `Skyrim.ini` 的存档路径改回当前实例。同一区域还提供**导出全部内容**与**导入全部内容**：导出会把实例目录中除存档与存档备份外的全部文件（Mod 文件、配置、覆盖层、工具、预设、排序快照、日志等）打包成 ZIP（根目录带 `hsl-package.json` 标记），显示文件数与字节进度；导入 ZIP 时先预览来源、Mod 数、文件数、解压后大小与包含的目录，确认后把包内全部内容还原到当前实例：当前实例原有的 Mod、配置、覆盖层、工具、预设、排序快照与日志会被包内内容替换，存档、存档备份与游玩统计会保留。`Skyrim.ini` 的存档路径与 `tools.json` 中的路径会自动改到当前实例，其他实例与共享本体不受影响。
- **空间占用与清理**：左侧「空间」页统计数据目录总占用，以及实例、运行时、翻译缓存、临时文件与其他文件的大小；每个实例按 Mod、存档、存档备份、日志、覆盖层、配置与其他拆分占用条，并列出占用最大的 Mod。可清理翻译缓存、`downloads-tmp` 临时文件、实例日志与 SKSE 日志快照、自动存档备份（保留手动备份）以及会按需重建的冲突扫描缓存；游戏运行中不会清理该实例的日志与备份。
- **可更改数据目录**：设置页可把数据目录迁移到任意空目录：自动复制已有实例、Mod、存档与设置（旧目录原样保留作为备份），并写入 `%APPDATA%\HuaSkyrimLauncher\data-root.txt` 记住位置；也可恢复默认目录。游戏运行期间禁止迁移。当前数据目录也可在设置页直接打开。
- **实例间导入存档**：在实例的“存档”页可以把另一个实例的存档导入当前实例；同名 `.ess` 不会覆盖。默认不会自动备份，需要时请先手动备份或开启自动备份。
- **删除单个或全部存档**：实例“存档”页的每张存档卡片都有删除按钮，工具栏还提供“删除全部存档”。确认后会删除对应的 `.ess` 存档以及同名的 `.skse` 共存档；默认不会自动备份，删除前请先手动备份或开启自动备份。“删除全部存档”只清理当前存档，不会动“备份”列表。游戏运行期间禁止删除存档。删除的存档本身无法撤销，只能从备份恢复。
- **备份管理**：存档页的“备份”列表会列出全部历史备份，可以重命名（自定义显示名称，底层目录与创建时间不变）、恢复（用该备份整体替换当前实例的全部存档）以及删除单个备份。自动备份默认关闭，可在存档页开启，并分别设置“启动游戏前 / 游戏运行中定时 / 退出游戏后”三种时机、定时备份间隔和自动备份保留数量；关闭自动备份后仍可随时手动备份。
- **缺失前置自动修复**：如果某个插件的缺失前置恰好由已导入（但未启用）的 Mod 提供，启动器会在导入 Mod 和启动游戏时自动启用该 Mod，并把它调整到依赖它的 Mod 之前；概览里也提供“自动修复前置”按钮。
- **错误详情与导出**：启动失败等错误会弹出完整错误信息，可复制或导出为诊断报告；报告包含实例 Mod/插件列表、缺失前置、最近启动日志、SKSE 日志和崩溃日志。实例页还提供“导出诊断信息”按钮，游戏内插件报错时也能导出排查材料。
- **通用 Mod 导入向导**：支持 `.zip` / `.7z`；导入前先预扫描压缩包，把条目按顶层自动归类为游戏 `Data`、游戏根目录、实例配置 INI（写入该实例 `config/`）或跳过，并在向导里展示文件数与示例路径，可逐组手动修改后再安装。含 `fomod/ModuleConfig.xml` 的整合包会进入 FOMOD 配置向导：按 installStep 逐步选择选项（选项带图片时会显示），只安装所选选项映射到 `Data` 的文件（`<requiredInstallFiles>` 里的必装文件始终安装）；只有说明页、没有任何文件映射的 FOMOD 会自动退回按目录分类安装。导入时显示按字节统计的真实进度条；切换步骤会回到内容顶部。借助 USVFS，一个整合包/前置包导入后只作为该实例的一个 Mod 生效，其它实例与共享本体不受影响。`.rar` 仍暂不支持。
- **启用、停用与优先级**：按列表顺序决定文件覆盖优先级；排在顶部的 Mod 文件优先。新导入的 Mod 默认排在列表底部（优先级数字最大、优先级最低），不会默认覆盖已有 Mod。列表支持直接拖动调整顺序（也可以继续用上下箭头逐格移动），松手后一次性保存新的完整顺序。 列表上方有 Mod 名称搜索框，可按名称筛选。
- **Mod 冲突检查**：Mod 页右侧的「Mod 面板」实时统计已启用 Mod 之间的同名文件冲突：每个冲突路径按优先级列出提供者链，标出生效与被覆盖的一方以及文件大小是否不同，可按路径或 Mod 名搜索、点 Mod 行上的「冲突 N」只看该 Mod。面板的「插件顺序」页签按加载顺序列出全部 ESP / ESL（来源 Mod、ESM/ESP/ESL 类型、master 数），并标出被多个 Mod 重复提供的同名插件（仅最高优先级生效）。 冲突扫描结果会缓存，面板上有「刷新冲突」按钮可手动重新扫描。点击 Mod 行会在右侧打开「Mod 详情」侧栏，显示优先级、来源压缩包、安装时间、冲突统计与插件列表（含加载顺序）。右侧栏的开合状态按实例记住：收起后再次进入该实例的 Mod 页会保持收起。
- **ESP / ESL 手动排序与插件禁用**：在 Mod 页右侧「插件顺序」页签拖动可调整插件加载顺序，松手即保存为手动排序（「恢复自动排序」清除手动顺序）；可单独禁用/启用某个插件（官方 master 不能禁用）；官方 master 始终在最前，master 依赖始终优先。
- **排序快照**：每次修改 Mod 顺序、启用状态或插件顺序后都会自动留一份快照（默认保留最近 30 份，可在设置页的「排序快照」和实例设置里调整，实例设置优先于全局设置），也可在「排序快照」页签手动命名保存；可一键恢复（还原 Mod 顺序、启用状态和插件顺序）或删除。 恢复快照本身不会再自动生成新的快照。
- **ENB / Community Shaders 预设一键切换**：在 Mod 页右侧「Mod 面板 → 预设」页签里，把当前的 Mod 启用状态、顺序和插件顺序保存成「预设」（可标为 ENB / Community Shaders / 自定义并写备注）；页签内可搜索、切换、重命名、用当前状态覆盖或删除预设（「使用中」标出当前预设）。点「切换」即可一键切换整套开关与排序；切换前会自动把原状态存成一份排序快照。
- **复制实例**：实例设置页的「复制这个实例」会把当前实例的 Mod、存档、配置与排序快照复制成一个新实例，名称在原名称后加「（复制）」。点击后会先弹出确认框。
- **外部工具与行为引擎（Pandora）**：实例页的「工具」页签可以登记外部程序（名称、可执行文件、参数、工作目录），点「运行」会用当前实例的 USVFS 环境启动它（看到的 Mod 与插件列表和启动游戏时一致），并显示运行状态、退出码与日志。点「一键下载并安装 Pandora」会从 GitHub 下载 Pandora Behaviour Engine 最新版到实例的 `tools\pandora` 目录，自动登记为工具并预填 `-o {overwrite} --tesv {base}`：在 Pandora 里勾选 SkyParkour 等补丁并点 Launch，生成的行为文件写入实例 `overwrite`，下次启动游戏生效。工具与游戏不能同时运行。
- **Mod 浏览（Nexus Mods）**：左侧导航「Mods」进入；顶部有「浏览 Mod / 随机 Mod / 已收藏 / 设置」四个标签页，当前页标题与高亮会随标签和详情变化。浏览支持关键词、排序、多选分类、多选标签、多选支持语言与成人内容过滤；详情显示完整标签、图集、前置列表、文件列表（含旧版与已下架分组）与依赖，并单独设有「语言」栏目，点击语言会在启动器内搜索该语言的翻译 Mod 候选列表，选中即可查看详情。随机 Mod 页每次抽取 12 个并可「换一批」；详情页翻译按钮左侧可收藏到多个收藏夹（至少选中一个才能保存），已收藏页支持新建、重命名、删除收藏夹、按收藏夹筛选，并可批量把 Mod 移出当前收藏夹或全部收藏夹。收藏夹保存在数据目录的 `mod-favorites.json`。搜索与详情无需 API Key；读取文件列表和解析前置依赖需要在「Mod 浏览 → 设置」填写 Nexus 个人 API Key（设置里有「前往申请 API Key」按钮，点击在浏览器打开 Nexus 的 API Keys 设置页（https://www.nexusmods.com/settings/api-keys））。Nexus 服务端偶尔会返回 HTTP 5xx（如 500），启动器会自动重试两次，仍失败时提示「Nexus 服务器暂时出错」并提供重试按钮。
- **下载与检测**：详情页「下载与检测」可选择实例，自动检测当前 Mod 与 Nexus 声明的前置 Mod 是否已导入（显示「已导入」/「未导入」）；点「前往下载」会在浏览器打开所选文件的 Nexus 下载页面（带 `file_id`），下载后在实例的 Mod 页导入。启动器不提供下载，也不再注册 `nxm://` 协议。
- **Mod 分类**：卡片和详情显示 Nexus 分类标签；浏览页的分类下拉包含 Nexus 全部 48 个分类及数量（中文界面显示中文分类名），选择后由 Nexus 返回该分类的真实分页结果，可与名称关键词、排序、成人内容筛选组合。
- **Mod 翻译**：Mod 名称保留原文并显示译文，简介和介绍可在原文与译文间切换。默认使用 Microsoft 翻译的免登录免费模式（Microsoft Edge 网页翻译端点，无需注册）；也可填写 Azure Translator 的 Key + Region 使用官方 F0 免费档（200 万字符/月），或改用 DeepL API Free（50 万字符/月）；目标语言默认跟随界面语言，也可手动选简体中文 / English / 日本語 / 한국어；自动翻译列表名称与简介、自动翻译详情介绍默认关闭（保存开关后立即对已加载的浏览、随机、已收藏列表生效）；文件说明可在文件列表逐项点「翻译文件介绍」。译文按引擎与目标语言缓存到本地，可查看本月用量并清除缓存；Key 用 Windows 凭据保护（DPAPI）加密保存。DeepL 未配置 Key 时翻译按钮会提示去「Mod 浏览 → 设置」。
- **Mod 浏览设置**：只保留 Nexus API Key 与翻译相关设置（翻译引擎 / 目标语言 / 自动翻译 / 用量 / 清除缓存），不再有下载位置、自动启用、nxm 协议注册等下载相关设置。
- **插件列表与前置检查**：读取 TES4 插件头部的 MAST 记录，按 master 依赖排序，发现缺失前置时阻止启动并给出说明。
- **独立存档**：使用每实例唯一的虚拟存档目录；默认不自动备份，可在存档页按需开启并配置触发时机、间隔与保留数量。存档列表默认只显示前两行，可“展开全部”或“收起”。
- **独立 INI**：每个实例一份 `Skyrim.ini` / `SkyrimPrefs.ini`，不会更改真实“文档”目录里的配置。每次启动前会自动在实例 `Skyrim.ini` 的 `[Archive]` 段写入 `bInvalidateOlderFiles=1`，确保 Mod 提供的松散文件（汉化包的 `Strings`、`Interface` 等）能覆盖本体 BSA 里的同名文件。
- **每个实例自己的 ENB / ReShade / DLSS 层**：这些不在 `Data` 下的文件可以作为根目录 Mod 导入，仅对当前实例生效。
- **实例优先的 SKSE 解析**：如果某个已启用的 Mod 在 `root` 层提供了 `skse64_loader.exe`（例如整合包/前置包），该实例就使用这份 SKSE，并自动把 loader 指向本体的 `SkyrimSE.exe`；只有实例没有提供时才回退到游戏根目录。这样同一个共享本体可以同时挂 1.5.97 与 1.7.104 两套 SKSE，概览页会标明当前 SKSE 来自“实例 Mod”还是“游戏根目录”。当实例 Mod 提供的 `SkyrimSE.exe` 被 USVFS 重定向时，启动器还会在其所在 `root` 目录下镜像同一套 `Data` 映射（`root\Data`），这样 Engine Fixes 7 的预加载器通过 `GetModuleFileName` 计算插件目录时也能找到 `SKSE\Plugins`。
- **好看的桌面体验**：自绘无边框标题栏、白色主调 + 蓝色强调色、可切换晴空/夜幕与五种强调色、实例卡片、页面/页签/弹窗/列表动效，并支持 `prefers-reduced-motion`。
- **可扩展的多语言界面**：设置页提供“界面语言 / Language”切换（简体中文 / English），切换立即生效并记住选择；整个界面、提示、后端报错、兼容性预检、错误中心和导出的诊断报告都会跟随语言。首次启动没有记录时跟随系统语言（中文系统为中文，其余为英文）。文案以中文原文为 key、每种语言一份词典，新增语言只需在 `locales/` 下加一个目录，详见[添加新语言](#添加新语言)。
- **无黑屏启动**：主窗口在前端首帧绘制完成后再显示（并有超时兜底），不再先露出深色空窗口。

### 当前限制

- FOMOD 向导支持 installStep、可选文件组与选项的 file/folder 映射；不执行 conditionalFileInstalls 与 flag 依赖，这类条件项按默认状态显示、可手动勾选。
- 暂不支持 `.rar`；请转换为 `.zip` / `.7z`。
- 未手动排序时，加载顺序使用“官方 master 优先 + 插件 master 依赖 + Mod 优先级”的确定性排序（可在「插件顺序」页签手动拖动）；尚未接入 LOOT 规则库，也没有冲突补丁生成；冲突检查只比较同名文件和插件名/加载顺序，不做 ESP 记录级冲突解析。
- ENB / Community Shaders 预设只记录当前实例的 Mod 启用状态、Mod 顺序与插件顺序，不复制文件；保存预设之后新增的 Mod 会留在列表末尾并保持它当前的启用状态。
- 删除的存档本身无法撤销，只能在“备份”列表里恢复；恢复会用该备份整体替换当前存档，恢复前如有需要请先手动备份。
- 根目录里已经存在的 ENB / ReShade / 游戏本体文件属于共享层；要让它们按实例隔离，请把这类文件作为根目录 Mod 导入实例，并保持共享本体干净。
- 游玩时长只统计**由启动器启动**的游戏会话：在游戏退出或被停止时结算。若启动器在游戏运行中被关闭，会在下次启动启动器时按最后心跳时间补记；直接在 Steam 启动游戏的时长不会计入。
- 游戏内错误弹窗捕获只针对由启动器启动、且弹窗由游戏进程树创建的 Windows 标准对话框（`#32770`）；不会捕获游戏内渲染界面（如 SkyUI 提示、RaceMenu 自绘的 “SKSE script version mismatch” 提示）或其他工具进程的弹窗。这类不写日志的自绘提示由“启动前兼容性预检”提前检查常见原因（SKSE 运行时/脚本版本、RaceMenu SE/AE、Address Library）。
- Papyrus 日志由游戏写入共享的“文档\My Games\Skyrim Special Edition\Logs\Script”目录，启动器在游戏会话结束时把它与 SKSE / CrashLogger 日志快照到对应实例的 `logs\skse-*/`；在启动器之外直接运行游戏产生的日志不会归入实例快照。
- 检查更新需要能访问 GitHub；若网络受限会给出失败提示，不影响其它功能。
- 一个实例绑定一个已登记的本体；如果同时管理 1.5.97 和 1.6.x，请分别登记两个本体。
- “沿用 Steam 云存档”只会在创建实例时把本机已有的云同步存档复制到实例；只有选择“使用 Steam 云同步”的实例才会与 Steam 云存档目录双向镜像（.ess / .skse，较新文件优先，不删除），并在启动前拉取、退出后回写。删除实例中的存档不会删除 Steam 云存档，下次启动会重新拉回。
- **Mod 与 SKSE 插件必须匹配本体版本**：例如 1.5.97 本体应使用 SE 版 SKSE 2.0.20、SE 版 RaceMenu 和对应的 Address Library；RaceMenu Anniversary Edition 0.5.x、OpenRaceMenu 的 AE 构建和 SKSE64 2.3.1（`skse64_1_7_104.dll`）等 AE 构建不能用于 1.5.97，否则会出现 `skee64.dll ... failed to open address library file` 之类的插件错误。
- 游戏内插件弹出的错误提示（例如 `skee64.dll` 的报错）由游戏进程直接显示，启动器无法拦截；可以在实例页“导出诊断信息”，把 SKSE 与崩溃日志一起发出来排查。

- Mod 浏览使用 Nexus 官方 API v3：搜索与详情无需 API Key；文件列表与前置解析需要 Nexus 个人 API Key（可在 N 网账号设置生成）。启动器不提供下载，点「前往下载」在浏览器打开 Nexus 下载页。
- 翻译默认使用 Microsoft Edge 的免登录网页翻译端点（非官方 Azure 配额，可能限流或变更）；也可填写 Azure Translator F0 或 DeepL 的 Key 使用官方 API。自动翻译默认关闭，译文缓存和用量只保存在本地。
- Mod 浏览仅支持《Skyrim Special Edition》的 Nexus 页面。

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
`Hua Skyrim Launcher_0.3.4_x64-setup.exe`。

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
