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

![Light home screen: latest save](docs/screenshots/home.png)

![Instance Mods page: Mod panel and file conflicts](docs/screenshots/instance-mods.png)

![Mod browser (Nexus Mods)](docs/screenshots/mod-browser.png)

![AI assistant: conversation and tool calls](docs/screenshots/ai-chat.png)

![Playtime statistics: daily playtime chart](docs/screenshots/play-stats.png)

![Save details: character stats (Misc Stats)](docs/screenshots/save-stats.png)

![Storage: disk usage and breakdown](docs/screenshots/storage.png)

## Features

- **One shared base, isolated instances**: A single Skyrim SE game base can serve multiple instances; each instance keeps its own `mods`, `saves`, `config`, `plugins.txt`, and `overwrite`.
- **Home dashboard**: "Home" in the sidebar is the default page. It shows the latest save and current character on the left with the instance picker, start / stop game, and enter instance, and the latest save summary on the right; the instance used last is selected by default, and "View details" opens the save details page. On a fullscreen window the panels stretch and show eight character-stat highlights (locations discovered, quests completed, dungeons cleared, skill increases, books read, days passed, gold found, chests looted) to fill the bottom space; on short windows these highlights are hidden automatically.
- **Save details page**: open it from "View details" on the Home page or by clicking a save card in "Instance → Saves"; the "Back" button in the top-left returns to where you came from (Home or the instance's Saves tab). It shows the cover, character name, level, race, sex, XP, location, file size, save number, and file name, plus the real in-game date and time read from the save body (e.g. `4E 201年 末种月 20日 01:57`); the save screenshot on both the Home page "Latest save" panel and this details page can be clicked to view it enlarged, and the cover brightness is corrected to match how it appears in the game's load menu. Misc Stats are parsed as well: 104 readable stats are grouped into General, Quest, Combat, Magic, Crafting, Crime, and DLC, with zero values dimmed. The plugin section compares the save against the instance's active list; inactive plugins are shown on one line with a fade when they overflow, and "Show all" opens a dialog listing every saved plugin with an Enabled / Disabled mark for the current instance.
- **Automatic game base detection**: Automatically checks the Steam registry, Steam library folders, Bethesda registry keys, and common installation locations. You can also point it to a folder manually at any time.
- **Choose a save source when creating an instance**: there are three choices: **New saves** starts empty; **Reuse Steam cloud saves** copies the saves already synced with Steam Cloud from `Documents\My Games\Skyrim Special Edition\Saves` into the new instance at creation (the originals are not modified); **Use Steam Cloud sync** keeps the instance saves and that Steam Cloud save folder mirrored both ways — cloud saves are pulled before launch and new saves are written back after exit for Steam to upload (newer file wins, nothing deleted). It changes Steam Cloud saves: a newer instance save overwrites the same-named cloud save; deleting an instance save never deletes the cloud copy and it is pulled back on the next launch.
- **Running status and stopping the game**: The launcher monitors a game session through both the USVFS helper and the `SkyrimSE.exe` game process (the session ends as soon as `SkyrimSE.exe` exits, even if leftover injected processes such as NVIDIA's `nvngx_update.exe` are still alive inside USVFS). While the game is running, the home card and the "Launch Game" button on the instance page change to "Stop Game" and show the elapsed time. Stopping ends the game process tree for that instance only and does not affect other instances. If you close and reopen the launcher, it does its best to reattach to game sessions that are still running (session records are kept in `runtime/sessions/` under the Data Directory).
- **In-game error dialog capture**: Watches for error dialogs raised by the game process (for example, `skee64.dll` plugin errors, version mismatches, or a missing Address Library), shows the error in the launcher immediately, and writes the dialog text to the instance's `logs/game-error-*.log`. These entries are also included in the "Export diagnostics" report, so failures are no longer silent and unlogged. If the game crashes without a dialog, the `crash-*.log` written by CrashLogger is also detected when the session ends and shown as a crash notice, and can be exported as a diagnostic report.
- **Pre-launch Compatibility Check**: Before launching the game, the launcher automatically checks enabled Mods: whether SKSE runtime DLLs match the game base version (for example, AE SKSE 2.3.1 enabled on a 1.5.97 base), whether an SKSE script package overwrites `Data\Scripts`, whether RaceMenu SE and AE builds are mixed, and whether Address Library provides a database that matches the game base. When an issue is found, a dialog explains the cause and suggests what to do; you can resolve it first or choose "Launch anyway". The check first uses the instance's own `root/SkyrimSE.exe` when a Mod provides one (for example a 1.5.97 downgrade prerequisite pack), and it also warns when several Mods provide the same `EngineFixes.dll` so you can confirm the effective version by priority. The instance overview also shows the preflight result, and you can re-run the check at any time.
- **Instance Error Center**: The "Error Center" in the instance overview collects Compatibility Check findings, system dialog records, and error summaries from SKSE, RaceMenu (skee64), CrashLogger, and Papyrus logs. Expand an entry to read the original log. At the end of every game session, SKSE, Papyrus, and crash logs from the shared Documents folder are saved as per-instance snapshots under `logs/skse-*/`. From the Error Center you can also turn Papyrus script logging for the instance on or off with one click (this writes `[Papyrus] bEnableLogging` to the instance's `config\Skyrim.ini`).
- **Playtime tracking**: Automatically accumulates playtime for each instance (settled when the game exits or is stopped) and records daily playtime by local date (older sessions are backfilled from `logs/launch-*.log`). The "Stats" page shows total playtime, a daily playtime line chart, a **monthly heatmap** and daily details, the instance ranking, and any game currently running. Click an instance to open its own stats page with its daily chart and recent sessions.
- **AI assistant**: the "AI" button in the left rail opens a dedicated AI page. The bottom input has model selection and send buttons at its lower right, with context usage, token usage, and cache hit rate underneath (hover for details) and horizontally scrollable quick prompts above. The top right offers a new-conversation button and a collapsible history sidebar. Providers support OpenAI, Anthropic, and Gemini protocols with Provider ID, display name, endpoint URL, and API key; models can be fetched automatically or added manually. Replies stream in, with Markdown rendering, a visible thinking process, and thinking-effort selection; press Ctrl+V in the input box to paste images directly (up to 4 images, 8 MB each; oversized images are compressed automatically), shown as thumbnails above the input and inside the message bubble, sent to the model with the message across OpenAI, Anthropic, and Gemini protocols, and kept in conversation history. Images above the input box and inside message bubbles can be clicked to preview at full size. The assistant can read the launcher's instances, Mods, saves, playtime stats, storage usage, error center, and launch logs, and can change instance name/accent, save-backup settings, Mod enabled states and order, and Mod-browser/translation settings when you ask. Error dialogs also have an "Ask AI" button that fills the error title, instance, and full message into the chat input for editing before sending. API keys are encrypted with Windows DPAPI.
- **AI translation and AI Mod recommendations**: the Mod browser translation engine now offers "AI model", using a model saved in the AI assistant; the Mod browser settings also let you choose the AI recommendation model and thinking effort. Thinking-effort levels are read from the model metadata returned by the provider (such as `reasoning_levels` and `supported_reasoning_levels`), and older settings fetch that metadata automatically; the generic levels are used only when a model declares none, and a level the current model does not support is never sent to the provider. The "AI recommend" tab provides an "Auto analyze" button and a request box: auto analysis inspects the installed Mods and plugins of every instance and also includes Mods from the favorites collections in the preference profile (excluding already installed or favorited Mods from results), while recommending by request follows only your text. Candidate generation adds keywords for classic Mod names and ranks by endorsements; adult/NSFW requests enable Nexus adult content and only select Mods flagged as adult.
- **In-app update checks and downloads**: "Software update" in Settings checks GitHub for the latest Release. When a new version is available, it shows the release notes and installer size, downloads the installer in-app with a progress bar, and starts it (in `/UPDATE` mode, which preserves existing data and the installation location).
- **Instance configuration export and import**: in "Instance → Settings → Instance import / export" you can export an instance's Mod list and enabled states, Mod order, plugin order, presets, and INI settings into one JSON file (Mod files and saves are not included). Before importing, a preview shows the Mods in the file, the Mods matched in this instance, Mods not installed here, extra Mods in this instance, enabled-state changes, and the preset count; nothing is applied until you confirm. A sort snapshot is saved automatically first; clashing preset names get an import suffix; Mods not installed here are skipped, and Mods unique to this instance are kept at the end of the list. You can choose whether to import INI too; existing INI files are backed up to `config/ini-backups/` in the instance, and `Skyrim.ini`'s save path is pointed back to this instance. The same section also offers **Export everything** and **Import everything**: Export everything packs every file in the instance folder except saves and save backups (Mod files, config, overwrite, tools, presets, sort snapshots, logs, etc.) into a ZIP archive marked with `hsl-package.json` at its root, showing file and byte progress while exporting. Import everything previews the source, Mod count, file count, extracted size, and included folders, then restores the package into the current instance when you confirm: its Mods, config, overwrite, tools, presets, sort snapshots, and logs are replaced by the package contents, while its saves, save backups, and play stats are kept. `Skyrim.ini`'s save path and the paths in `tools.json` are pointed at this instance, and other instances and the shared game base are left untouched.
- **Storage usage and cleanup**: the "Storage" page in the sidebar shows the total Data Directory usage, split into instances, runtime, translation cache, temporary files, and other files. Each instance breaks its usage down into Mods, saves, save backups, logs, overwrite, config, and other, and lists its largest Mods. You can clear the translation cache, `downloads-tmp` temporary files, instance logs and SKSE log snapshots, automatic save backups (manual backups are kept), and the conflict scan cache (rebuilt on demand); logs and backups of an instance are never cleaned while its game is running.
- **Changeable Data Directory**: Settings can migrate the Data Directory to any empty folder: existing instances, Mods, saves, and settings are copied automatically (the old directory is left in place as a backup), and `%APPDATA%\HuaSkyrimLauncher\data-root.txt` is written to remember the new location. You can also restore the default directory. Migration is not allowed while the game is running. The current Data Directory can also be opened directly from Settings.
- **Import saves between instances**: On an instance's "Saves" page you can import saves from another instance into the current one. A same-named `.ess` file is never overwritten. Nothing is backed up automatically by default; back up first, or enable automatic backups.
- **Delete one or all saves**: Every save card on the instance's "Saves" page has a delete button, and the toolbar offers "Delete all saves". After you confirm, the `.ess` save and its same-named `.skse` co-save are deleted. Nothing is backed up automatically by default, so back up first or enable automatic backups. "Delete all saves" only clears the current saves and never touches the "Backups" list. Deleting saves is not allowed while the game is running. A deleted save cannot be undone; it can only be restored from a backup.
- **Backup management**: The "Backups" list on the Saves page shows every backup and lets you rename one (a custom display name; the folder and creation time stay the same), restore one (replacing all current saves with that backup) or delete one. Automatic backups are off by default and can be enabled on the Saves page, with separate triggers for "before launch / periodically while the game runs / after exit", a periodic interval, and how many automatic backups to keep. Manual backups are always available.
- **Automatic repair of missing masters**: If a plugin's missing master happens to be provided by an imported (but disabled) Mod, the launcher automatically enables that Mod when importing Mods or launching the game, and moves it ahead of the Mod that depends on it. The overview also provides an "Auto-fix masters" button.
- **Error details and export**: Errors such as launch failures show full details that you can copy or export as a diagnostic report. The report includes the instance's Mod/plugin lists, missing masters, the latest launch log, SKSE logs, and crash logs. The instance page also has an "Export diagnostics" button, so you can export troubleshooting material after an in-game plugin error as well.
- **Universal Mod import wizard**: Supports `.zip` and `.7z`. Before importing, the archive is pre-scanned and its entries are automatically classified by top-level folder into game `Data`, game root, instance configuration INI (written to that instance's `config/`), or skip. The wizard shows file counts and sample paths for each group, and you can change each group's category manually before installing. Archives with `fomod/ModuleConfig.xml` open the FOMOD wizard: pick options step by step (option images are shown when present) and only the files mapped by the selected options are installed into `Data`. Files under `<requiredInstallFiles>` are always installed too. A FOMOD with only an info page and no file mappings falls back to regular folder classification. The import shows a real byte-based progress bar, and changing steps scrolls back to the top. With USVFS, an imported modpack or requirement bundle takes effect only as a single Mod in that instance; other instances and the shared base are unaffected. `.rar` is still not supported.
- **Enable, disable, and priority**: Override priority follows list order; Mods near the top of the list win. Newly imported Mods are placed at the bottom of the list by default (largest priority number, lowest priority), so they do not override existing Mods right away. Drag rows to reorder them (the up/down buttons still move one step at a time); the full order is saved once you drop the row. A Mod name search box above the list filters Mods by name.
- **Mod conflict inspector**: The "Mod panel" on the right of the Mods page counts same-path file conflicts among enabled Mods in real time: for each conflicting path it lists the provider chain in priority order, marks the winner and the overridden copies, and whether file sizes differ. Search by path or Mod name, or click a Mod's "Conflicts N" badge to filter to that Mod. The panel's "Plugin order" tab lists every ESP / ESL in load order (source Mod, ESM/ESP/ESL type, master count) and flags plugin names provided by multiple Mods (only the highest-priority copy takes effect). Conflict scan results are cached; use the "Refresh conflicts" button in the panel to rescan manually. Clicking a Mod row opens a "Mod details" sidebar on the right showing its priority, source archive, install time, conflict stats and plugin list (with load order). The sidebar's open/closed state is remembered per instance: once collapsed, it stays collapsed when you return to that instance's Mods page.
- **Manual ESP / ESL order and plugin disable**: In the "Plugin order" tab on the right of the Mods page, drag a plugin to change the load order — dropping saves it as a manual order ("Restore automatic order" clears it). You can also disable/enable an individual plugin (official masters cannot be disabled). Official masters always stay first and master dependencies always win.
- **Sort snapshots**: Every change to the Mod order, enabled state or plugin order automatically saves a snapshot (the last 30 by default; adjust it in Settings → Sort snapshots and in the instance settings, where the instance value wins); you can also save a named snapshot in the "Sort snapshots" tab. Restore one with one click (restoring the Mod order, enabled state and plugin order) or delete it. Restoring a snapshot does not create another auto snapshot.
- **One-click ENB / Community Shaders presets**: in the "Mod panel" → "Presets" tab on the right, save the current Mod enabled state, order and plugin order as a "preset" (tag it ENB / Community Shaders / Custom with an optional note). From there you can search, switch, rename, overwrite with the current state, or delete a preset ("In use" marks the current preset). Click "Switch" to apply the whole set of enabled states and the order in one click; the state before a switch is saved as a sort snapshot automatically.
- **Duplicate instance**: the "Duplicate this instance" button in the instance settings copies this instance's Mods, saves, configuration and order snapshots into a new instance named after the original plus a “（复制）” suffix. A confirmation dialog appears first.
- **External tools and behaviour engines (Pandora)**: The "Tools" tab on the instance page lets you register external programs (name, executable, arguments, working directory); clicking "Run" starts them in the current instance's USVFS environment (the same Mods and plugin list the game sees) and shows the run state, exit code and log. "Download and install Pandora" fetches the latest Pandora Behaviour Engine from GitHub into the instance's `tools\pandora` folder, registers it as a tool and prefills `-o {overwrite} --tesv {base}`: tick the patches such as SkyParkour in Pandora and click Launch — the generated behaviour files go to the instance's `overwrite` and apply on the next game launch. A tool and the game cannot run at the same time.
- **Mod browser (Nexus Mods)**: open it from "Mods" in the left sidebar; four tabs ("Browse mods / Random mods / Favorites / Settings") keep the current page title and highlight in sync, including mod details. Browse supports keyword search, sorting, multi-select categories, tags and supported languages, plus an adult-content toggle. Mod details show the full tag list, the image gallery, prerequisite list, file list (including legacy and inactive file groups) and dependencies, plus a dedicated Languages panel whose language buttons search that mod's translation mods for that language inside the launcher and open the candidates list. The random page picks 12 mods each time with a "Shuffle again" button. A favorite button to the left of Translate on the details page saves a mod to one or more collections (at least one must be selected to save); the Favorites page supports creating, renaming and deleting collections, filtering by collection, and bulk-removing mods from the current collection or from all favorites. Collections are stored in `mod-favorites.json` in the Data Directory. Search and details work without an API key; file lists and prerequisite lookups need a Nexus personal API key in "Mod browser → Settings" (the settings has an "Apply for an API Key" button that opens Nexus's API Keys settings page (https://www.nexusmods.com/settings/api-keys) in your browser). Nexus occasionally returns HTTP 5xx (such as 500); the launcher retries twice automatically, then shows a temporary server error with a Retry button.
- **Download & Check**: in the detail page choose an instance to automatically check whether the current mod and its Nexus-declared prerequisites are imported ("Imported" / "Not imported"); click "Go to download" to open the selected file's Nexus download page in your browser (with `file_id`). The launcher no longer downloads files and no longer registers the `nxm://` protocol.
- **Mod categories**: category tags are shown on cards and details. The browse page's category dropdown lists all 48 Nexus categories with counts (localized names in Chinese UI) and the chosen category returns real paged results from Nexus (combines with keywords, sort and adult filter).
- **Mod translation**: mod names keep the original text and show the translation below; summaries and descriptions can switch between original and translation. Uses the sign-in-free Microsoft translation mode by default (the Microsoft Edge web translation endpoint; no registration); you can also enter an Azure Translator Key + Region for the official F0 free tier (2M characters/month), or switch to DeepL API Free (500K characters/month). The target language follows the launcher language by default and can be set to Simplified Chinese / English / 日本語 / 한국어. Auto-translating list names and summaries and auto-translating detail descriptions are off by default; file descriptions can be translated per item with "Translate file description". Translations are cached locally per engine and target language; monthly usage can be seen and the cache cleared. Keys are encrypted with Windows Credential Protection (DPAPI). If DeepL has no key, the Translate button points to "Mod browser → Settings".
- **Mod browser settings**: only the Nexus API Key and translation settings remain (engine / target language / auto-translation / usage / cache); download folder, auto-enable and nxm protocol settings are gone.
- **Plugin list and master checks**: Reads MAST records from TES4 plugin headers, sorts plugins by master dependencies, and blocks launch with an explanation when a missing master is found.
- **Isolated saves**: Each instance uses its own virtual save directory. Nothing is backed up automatically by default; enable automatic backups on the Saves page and choose the triggers, interval, and retention. The save list shows the first two rows by default and can be expanded or collapsed.
- **Isolated INI files**: Each instance has its own `Skyrim.ini` and `SkyrimPrefs.ini`; the configuration in the real Documents folder is never changed. Before each launch the launcher writes `bInvalidateOlderFiles=1` into the `[Archive]` section of the instance's `Skyrim.ini`, so loose files shipped by Mods (translation `Strings`, `Interface`, etc.) override the same-named files packed in the base BSAs.
- **Per-instance ENB / ReShade / DLSS layers**: Files outside `Data` can be imported as root Mods and apply only to the current instance.
- **Instance-first SKSE resolution**: When an enabled Mod supplies `skse64_loader.exe` in its `root` layer (for example a modpack or requirement bundle), that instance uses it and points the loader at the base `SkyrimSE.exe`; the game root is only a fallback. One shared base can therefore serve both a 1.5.97 and a 1.7.104 SKSE setup, and the Overview page shows whether SKSE comes from an instance Mod or the game folder. When an instance Mod's `SkyrimSE.exe` is redirected by USVFS, the launcher also mirrors the same `Data` mapping stack under that Mod's `root` directory (`root\Data`), so Engine Fixes 7's preloader can find `SKSE\Plugins` through its `GetModuleFileName`-derived path.
- **Polished desktop experience**: A custom frameless title bar, a white base with a blue accent, switchable light/dark themes and five accent colors, instance cards, and animated pages, tabs, dialogs, and lists. `prefers-reduced-motion` is supported.
- **Extensible multilingual interface**: Settings offers an "Interface Language" switch (简体中文 / English). Changes take effect immediately and are remembered; the entire interface, messages, backend errors, Compatibility Check, Error Center, and exported diagnostic reports follow the selected language. On first launch, when no preference has been saved, the launcher follows the system language (Chinese on Chinese systems, English elsewhere). Messages use the Chinese source text as the key with one dictionary per language, so adding a language only needs a new folder under `locales/`; see [Adding a language](#adding-a-language).
- **No blank window at startup**: The main window is shown only after the frontend has painted its first frame (with a timeout fallback), so you no longer see an empty dark window first.

### Current Limitations

- The FOMOD wizard supports installStep, optional file groups and each option's file/folder mappings; it does not evaluate conditionalFileInstalls or flag dependencies — those entries are shown with their default state and can be ticked manually.
- `.rar` is not supported yet; convert it to `.zip` / `.7z`.
- Without a manual order, load order uses a deterministic sort of official masters first, then plugin master dependencies, then Mod priority (drag in the "Plugin order" tab to set a manual order). LOOT rule databases are not integrated yet, and conflict patches are not generated. The conflict check compares same-named files and plugin names / load order only; it does not parse record-level ESP conflicts.
- An ENB / Community Shaders preset records only the instance's Mod enabled state, Mod order and plugin order; it does not copy files. Mods added after the preset was saved stay at the end of the list with their current enabled state.
- A deleted save cannot be undone and can only be restored from the "Backups" list; restoring replaces all current saves with that backup, so back up manually first when in doubt.
- ENB / ReShade / game base files already present in the game root belong to the shared layer. To isolate them per instance, import them as root Mods into the instance and keep the shared base clean.
- Playtime only counts game sessions **started by the launcher**, and is settled when the game exits or is stopped. If the launcher is closed while the game is running, the time is credited on the next launcher start using the last heartbeat timestamp. Time from games started directly in Steam is not counted.
- In-game error dialog capture only covers Windows standard dialogs (`#32770`) that belong to games started by the launcher and are created by the game process tree; it does not capture in-game rendered UI (such as SkyUI notifications or RaceMenu's custom "SKSE script version mismatch" message) or dialogs from other tool processes. For such custom messages that leave no logs, the Compatibility Check before launch looks for common causes in advance (SKSE runtime/script version, RaceMenu SE/AE, Address Library).
- Papyrus logs are written by the game to the shared `Documents\My Games\Skyrim Special Edition\Logs\Script` folder. At the end of a game session, the launcher snapshots them, together with SKSE / CrashLogger logs, into `logs\skse-*/` for that instance; logs produced by running the game directly outside the launcher are not included in instance snapshots.
- Update checks need access to GitHub; if the network is restricted, the check reports a failure without affecting other features.
- An instance is bound to one registered game base; if you manage both 1.5.97 and 1.6.x, register two separate game bases.
- "Reuse Steam cloud saves" only copies locally available Steam Cloud saves into the instance when it is created; only an instance created with "Use Steam Cloud sync" mirrors the Steam Cloud save folder both ways (.ess / .skse, newer file wins, nothing deleted) and pulls before launch and writes back after exit. Deleting an instance save does not delete the Steam Cloud save; it is pulled back on the next launch.
- **Mods and SKSE plugins must match the game base version**: For example, a 1.5.97 base should use SE SKSE 2.0.20, SE RaceMenu, and the matching Address Library. AE builds such as RaceMenu Anniversary Edition 0.5.x, the AE build of OpenRaceMenu, and SKSE64 2.3.1 (`skse64_1_7_104.dll`) cannot be used with 1.5.97, or plugin errors such as `skee64.dll ... failed to open address library file` will occur.
- Error messages raised by in-game plugins (such as `skee64.dll` errors) are displayed directly by the game process and cannot be intercepted by the launcher. Use "Export diagnostics" on the instance page to collect SKSE and crash logs for troubleshooting.

- The Mod browser uses the official Nexus API v3: search and details need no API key, but file lists and prerequisite resolution need a Nexus personal API key (generated in your Nexus account settings). The launcher does not download files; "Go to download" opens the Nexus file page in your browser.
- Translation uses Microsoft Edge's sign-in-free web translation endpoint by default (not an official Azure quota and may be rate-limited or change); Azure Translator F0 or DeepL official APIs can be used with keys. Auto-translation is off by default and translation cache and usage stay local.
- The Mod browser only supports Skyrim Special Edition Nexus pages.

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
