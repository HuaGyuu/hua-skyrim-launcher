# HSL · Hua Skyrim Launcher

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](https://www.gnu.org/licenses/gpl-3.0.html)
[![GitHub release](https://img.shields.io/github/v/release/HuaGyuu/hua-skyrim-launcher)](https://github.com/HuaGyuu/hua-skyrim-launcher/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-2f7ff0.svg)](#)
[![GitHub stars](https://img.shields.io/github/stars/HuaGyuu/hua-skyrim-launcher)](https://github.com/HuaGyuu/hua-skyrim-launcher)

[简体中文](README.md) | English

**HSL** (**Hua Skyrim Launcher**, Chinese name 花际启动器) is a lightweight instance launcher for *The Elder Scrolls V: Skyrim Special Edition*.

It does not provide game downloads; it uses a game base that you prepare yourself. On top of that shared base you can create
multiple instances that are isolated from one another. Each instance has its own Mods, saves, INI files, plugin list, and root layer.
At launch, SKSE enters the selected instance. The current instance's Mod files are never written back to the shared base, and saves
are never shared with other instances.

> Current version: `0.3.5` · License: GPL-3.0-or-later · Platform: Windows 10/11 x64
>
> Releases and installers: [github.com/HuaGyuu/hua-skyrim-launcher/releases](https://github.com/HuaGyuu/hua-skyrim-launcher/releases)

## Screenshots

The default look is a white base with a Skyrim blue accent. In Settings you can switch between the "Clear Sky" (light) and "Nightfall" (dark) themes, as well as five accent colors: blue, cyan, purple, gold, and rose. The interface is available in Simplified Chinese and English, and switching languages takes effect immediately.

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/home.png" width="100%" alt="Light home screen: latest save"><br><sub>Light home screen: latest save</sub></td>
    <td width="50%"><img src="docs/screenshots/instance-mods.png" width="100%" alt="Instance Mods page: Mod panel and file conflicts"><br><sub>Instance Mods page: Mod panel and file conflicts</sub></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/mod-browser.png" width="100%" alt="Mod browser (Nexus Mods)"><br><sub>Mod browser (Nexus Mods)</sub></td>
    <td><img src="docs/screenshots/ai-chat.png" width="100%" alt="AI assistant: conversation and tool calls"><br><sub>AI assistant: conversation and tool calls</sub></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/play-stats.png" width="100%" alt="Playtime statistics: daily playtime chart"><br><sub>Playtime statistics: daily playtime chart</sub></td>
    <td><img src="docs/screenshots/save-stats.png" width="100%" alt="Save details: character stats (Misc Stats)"><br><sub>Save details: character stats (Misc Stats)</sub></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/storage.png" width="100%" alt="Storage: disk usage and breakdown"><br><sub>Storage: disk usage and breakdown</sub></td>
    <td></td>
  </tr>
</table>

## Features

- **One shared base, isolated instances**: a single Skyrim SE game base can serve multiple instances, each with its own Mods, saves, INI files, plugin list, root layer, and overwrite, with no interference between them.
- **Home and save details**: Home shows the last-played instance and latest save, with direct start / stop and instance entry; the save details page shows character info, in-game date, a click-to-enlarge cover screenshot and grouped character stats, and compares the save's plugins with the instance's enabled list.
- **Base scanning and SKSE**: automatically scans the Steam / Bethesda registry keys and common install locations, or takes a manual folder; before launch it checks SKSE, Address Library, RaceMenu and other compatibility with the base version, and supports modpacks that ship their own `skse64_loader.exe` or `SkyrimSE.exe`.
- **Mod import**: supports `.zip` / `.7z`; entries are pre-classified by top-level folder into game Data, game root, instance configuration INI, or skip; FOMOD modpacks open a step-by-step wizard that installs only the files mapped by the selected options.
- **Mod management and sorting**: enable / disable, drag to reorder priority, search by name, live same-path file conflict checks marking the winner and overridden copies; view plugin order, sort manually or disable plugins, and auto-enable a Mod when it provides a missing master.
- **Sort snapshots and ENB / CS presets**: every change saves a snapshot automatically (retention adjustable), and you can also save named snapshots and restore with one click; save the current Mod states, order and plugin order as an ENB / Community Shaders / Custom preset and switch in one click.
- **External tools and Pandora**: register external programs and run them in the current instance's USVFS environment with run state, exit code and log; one-click download and install of Pandora Behaviour Engine, whose generated behaviour files go to the instance's `overwrite`.
- **Mod browser (Nexus Mods)**: keyword, category, tag, language and adult filters, details, image gallery, prerequisites and file lists, random picks and multiple favorites collections; search and details need no API key, while file lists and prerequisite lookups need a Nexus personal API key. The launcher does not download files; "Go to download" opens the download page in your browser.
- **Mod translation and AI recommendations**: Microsoft sign-in-free translation, Azure Translator, DeepL and AI model translation, switchable between original and translated text; AI recommendations analyze all instances and favorites, or return Nexus candidates and reasons for a request.
- **AI assistant**: supports OpenAI, Anthropic and Gemini protocols with streaming replies, Markdown rendering, visible thinking and thinking-effort selection; it can read instances, Mods, saves, stats, storage, the error center and launch logs, and change related settings when you ask; images can be pasted and clicked to enlarge, error dialogs offer an "Ask AI" button, and API keys are encrypted with DPAPI.
- **Save management**: each instance has its own save folder; at creation choose new saves, reuse Steam cloud saves, or two-way Steam Cloud sync; import saves between instances, delete one or all saves, and back up manually or automatically before launch / periodically / after exit, with backups that can be renamed, restored and deleted.
- **Playtime tracking**: automatically accumulates playtime per instance; the Stats page shows total playtime, a daily line chart, a monthly heatmap, daily details and the instance ranking, and you can open a single instance for its details.
- **Running status and troubleshooting**: stop the instance's game at any time; capture game process error dialogs and CrashLogger crash logs; the instance Error Center collects preflight results, dialog records and SKSE / RaceMenu / Papyrus logs, and supports exporting diagnostics and toggling the instance's Papyrus logging.
- **Storage and Data Directory**: the Storage page shows total Data Directory usage, breaks each instance down into Mods, saves, backups, logs and more, and lists the largest Mods; you can clear caches, temporary files, logs and automatic backups; Settings can migrate or open the Data Directory.
- **Export, import and duplicate**: instance settings can export the Mod list, order, presets and INI as JSON (with a preview before import); or pack everything in the instance except saves and playtime stats into a ZIP and restore it; you can also duplicate the whole instance with one click.
- **Interface, language and updates**: a custom frameless title bar, Clear Sky / Nightfall themes and five accent colors, Simplified Chinese / English switching that takes effect immediately; extensible languages (see [Adding a language](#adding-a-language)); Settings can check for and download updates in-app.

## Usage

1. Prepare a clean **Skyrim Special Edition** game base through Steam, and install **SKSE** matching the game version.
2. Launch HSL (Hua Skyrim Launcher) and click "Scan for game base"; you can also manually choose the folder containing `SkyrimSE.exe` and `Data\Skyrim.esm`.
3. Create an instance, set its name and accent color, and choose a save source (New saves / Reuse Steam cloud saves / Use Steam Cloud sync).
4. On the instance's "Mods" page, click "Import Mods" and select `.zip` / `.7z` archives. In the import wizard, confirm the pre-scanned top-level categories (game Data / game root / instance configuration INI / skip), then start the import; afterwards you can adjust each Mod's enabled state and priority. On the "Saves" page you can import saves from other instances, back up manually, enable automatic backups, or delete one or all saves (the same-named `.skse` co-save is removed too); every entry in the "Backups" list can be renamed, restored, or deleted.
5. Use the "Mod browser" page in the sidebar to search Nexus Mods and open a card for details and file selection; first fill in the Nexus API key and translation settings on that page's "Settings" sub-page. Use "Download & Check" to choose an instance and see whether the current mod and prerequisites are imported, or click "Go to download" to open the download page in your browser.
6. Click "Launch Game". The launcher prepares USVFS mappings and starts the game through `skse64_loader.exe`. While it is running, the button changes to "Stop Game"; you can end that instance's game at any time, and playtime is settled automatically. If the game shows a plugin error dialog, the launcher captures it and notifies you.
7. The "Stats" page in the sidebar shows total playtime and playtime for each instance. In "Settings" you can check for updates, change or open the Data Directory, switch the interface language, and adjust the theme and appearance.

By default, launcher data is stored in:

```text
%LOCALAPPDATA%\hua-skyrim-launcher\
  config.json
  instances\<Instance ID>\
    instance.json
    mods\<Mod ID>\data|root
    saves\
    config\          # virtual "Documents\My Games\Skyrim Special Edition"
    localappdata\    # virtual %LOCALAPPDATA%\Skyrim Special Edition
    overwrite\data|root
    logs\
    backups\saves\
  runtime\           # bundled USVFS launch helper and runtime
```

## Building

### Requirements

- Windows 10/11 x64
- [Rust](https://rustup.rs/) stable MSVC toolchain
- Node.js 20+ and pnpm
- Visual Studio (with Desktop development with C++ and CMake; used to build the USVFS launch helper)
- WebView2 Runtime (included with Windows 11; on Windows 10 it is usually installed with Edge)

### Steps

```powershell
# 1. Frontend dependencies
pnpm install

# 2. Build the C++ USVFS launch helper (outputs to helper/bin)
.\scripts\build-helper.ps1

# 3. Run in development
pnpm tauri dev

# 4. Build only the executable
pnpm tauri build --no-bundle

# 5. Build the Windows NSIS installer (setup.exe)
pnpm tauri build
```

The NSIS installer is written to `src-tauri\target\release\bundle\nsis\` with a filename like
`Hua Skyrim Launcher_0.3.5_x64-setup.exe`.

> In-app update checks rely on the `curl.exe` bundled with Windows to access the GitHub API and Release assets; `/UPDATE` install mode preserves the Data Directory, shortcuts, and the remembered installation location.

The installer remembers the installation directory you last selected independently (it can recover it even if the uninstall registration is lost), and upgrades do not reset it to the default location.

If the CMake generator for VS 18 runs into v143 toolset issues, `scripts/build-helper.ps1` automatically builds with
the Visual Studio developer environment + Ninja instead; this is the currently verified path.

### Tests

```powershell
cd src-tauri
cargo test
cd ..
pnpm check
pnpm build
```

### Adding a language

Every interface and backend message uses the Chinese source text as its key, and translations live in JSON under `locales/<code>/`:

```text
locales/
  languages.json     # registered languages: code / label / intl
  zh/ui.json         # Chinese (can stay empty; Chinese uses the key directly)
  zh/backend.json
  en/ui.json         # English interface messages
  en/backend.json    # English backend messages
```

To add a language:

```powershell
pnpm i18n:add ja 日本語 ja-JP
```

This copies the English dictionaries into `locales/ja/` and registers the language in `locales/languages.json`. Translate the JSON files and rebuild:
the frontend loads them through Vite and the backend embeds them in the binary via `build.rs`, so no code change is needed. Missing keys fall back to the Chinese source text.

## Architecture

```text
Svelte UI
   │ Tauri commands
Rust core (instances / Mods / plugins / saves / launch configuration)
   │ generates TSV launch plan + embedded launch helper
C++ USVFS helper (virtual filesystem visible only inside the game process tree)
   └─ skse64_loader.exe → SkyrimSE.exe
```

- The game base itself participates in the mapping read-only; Mod directories and each instance's overwrite directory are layered onto `Data` and the game root by priority.
- Saves are redirected through the per-instance `sLocalSavePath=Saves\__HSL_<id>__\`, and that virtual directory is mapped to the instance's `saves`.
- `Skyrim.ini`, `SkyrimPrefs.ini`, `plugins.txt`, and `loadorder.txt` are redirected to the instance directory through file-level mappings.
- New files created by the game or tools in `Data` / the game root are written to the instance's `overwrite` and never pollute the shared base.

## License

This project is released under the **GNU General Public License v3.0 or later** (GPL-3.0-or-later):

- Full terms: [LICENSE](LICENSE) (the standard GNU GPL v3 text, unmodified)
- Copyright (C) 2026 HuaGyuu
- Third-party components and corresponding source code: see [NOTICE.md](NOTICE.md)

## Third-Party and Licensing

This project is released under the **GNU GPL v3 or later**; see [LICENSE](LICENSE) for the full terms and [NOTICE.md](NOTICE.md) for third-party notices.

USVFS attribution notice (as required by the USVFS license):

> **usvfs - User-Space Virtual File System, Copyright (C) Sebastian Herbord**
>
> ModOrganizer2 Team · <https://github.com/ModOrganizer2/usvfs>

USVFS is licensed under GPLv3 with the additional permissions of GPLv3 Section 7; the corresponding source is in `third_party/usvfs/` (v0.5.7.2),
and the SDK and runtime are in `third_party/usvfs-sdk/`. `helper/bin/` also bundles redistributable files from the Microsoft Visual C++
runtime, which are subject to Microsoft's license; see `NOTICE.md` for details.

## Acknowledgments

- [Mod Organizer 2](https://github.com/ModOrganizer2/modorganizer) and the USVFS project: the virtual filesystem and a wealth of reference implementations for launching and mapping.
- The authors of Svelte, Tauri, zip-rs, sevenz-rust2, rfd, and all other open-source dependencies.
