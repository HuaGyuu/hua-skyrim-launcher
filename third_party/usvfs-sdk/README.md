# USVFS SDK (v0.5.7.2)

This directory contains the files needed to build and ship the launcher's USVFS
launch helper:

- `include/usvfs/*` — public headers
- `lib/usvfs_x64.lib` — MSVC x64 import library
- `bin/usvfs_x64.dll`, `bin/usvfs_proxy_x64.exe` — x64 runtime
- `LICENSE` — USVFS license, including GPLv3 section 7 additional permissions

They were extracted from the official `usvfs_v0.5.7.2.7z` release:
<https://github.com/ModOrganizer2/usvfs/releases/tag/v0.5.7.2>

The matching full source is vendored at `third_party/usvfs/` (tag `v0.5.7.2`).
USVFS is `Copyright (C) Sebastian Herbord, ModOrganizer2 Team` and is licensed
under GPL-3.0-or-later with additional permissions; see `LICENSE`.
