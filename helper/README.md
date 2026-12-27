# hua_launch_helper

A small C++20 x64 helper that loads USVFS, applies the mappings described in a
tab-separated launch plan, starts `skse64_loader.exe` inside that virtual file
system, and stays alive until every attached process has exited.

## Launch plan

The Rust launcher writes a UTF-8 TSV file and starts:

```text
hua_launch_helper.exe --config <plan.tsv>
```

Supported fields (tab separated):

- `exe <path>` — target executable (usually `skse64_loader.exe`)
- `cwd <path>` — working directory (the shared game root)
- `log <path>` — helper/USVFS log file
- `loglevel info|debug|warning|error`
- `arg <argument>` — optional target argument (passed as one argument)
- `mapd <virtual dir> <real dir> [ct]` — overlay a directory; `ct` makes it the
  write target for new files under that directory
- `mapf <virtual file> <real file>` — overlay a single file (used for
  `Skyrim.ini`, `SkyrimPrefs.ini`, `plugins.txt`, `loadorder.txt`)

## Building

Requires Visual Studio C++ tools and CMake. On this machine the Visual Studio 18
CMake generator does not expose a v143 toolset, so the working recipe is
Visual Studio developer environment + Ninja:

```powershell
$vsdev = 'C:\Program Files\Microsoft Visual Studio\18\Community\Common7\Tools\VsDevCmd.bat'
$cmake = 'C:\Program Files\Microsoft Visual Studio\18\Community\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe'
cmd /c "`"$vsdev`" -arch=x64 -host_arch=x64 -no_logo && `"$cmake`" -S helper -B helper\build-ninja -G Ninja -DCMAKE_BUILD_TYPE=Release && `"$cmake`" --build helper\build-ninja"
Copy-Item third_party\usvfs-sdk\bin\usvfs_x64.dll helper\bin\
Copy-Item third_party\usvfs-sdk\bin\usvfs_proxy_x64.exe helper\bin\
```

The output lands in `helper/bin/`, is committed to the repository and embedded
into the Rust launcher binary with `include_bytes!`; it is extracted to
`%LOCALAPPDATA%\hua-skyrim-launcher\runtime\` on first launch.

## Test probe

`test/vfs_probe.cpp` is a standalone probe used during development to verify
overlay priority, write redirection, INI redirection and virtual save folders.
See the repository history for the fixture script; it is not shipped.

USVFS attribution: **usvfs - User-Space Virtual File System, Copyright (C)
Sebastian Herbord**; <https://github.com/ModOrganizer2/usvfs>.
