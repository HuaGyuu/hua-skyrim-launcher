# 第三方声明 / Third-party notices

## 项目许可

Hua Skyrim Launcher（花际启动器）
Copyright (C) 2026 HuaGyuu

本项目以 **GNU GPL v3 或更高版本** 发布；完整条款见仓库根目录 `LICENSE`（GNU GPL v3 标准文本）。  
本程序是自由软件：你可以依据自由软件基金会发布的 GNU 通用公共许可证（第 3 版或你选择的任何更新版本）条款重新分发和/或修改它。本程序按“现状”提供，不附带任何明示或暗示的担保。

## USVFS

**usvfs - User-Space Virtual File System, Copyright (C) Sebastian Herbord**

Copyright (C) 2015-2024 Sebastian Herbord, ModOrganizer2 Team.

Hua Skyrim Launcher（花际启动器）使用 USVFS 在启动游戏时提供进程级虚拟文件系统。随项目分发的
`third_party/usvfs-sdk/` 内容提取自 USVFS 官方 `v0.5.7.2` 发布包；完整对应源码位于
`third_party/usvfs/`（同一标签），也可以从
<https://github.com/ModOrganizer2/usvfs> 获取。

USVFS 以 GNU GPL v3 或更高版本授权，并附带 GPLv3 第 7 条的额外许可（允许与自由软件
链接、允许分发未修改的二进制副本）。完整条款见 `third_party/usvfs/LICENSE`。
我们的使用方式为：在 GPLv3 项目内链接 USVFS，并在界面“关于”与本文档中保留上述
版权声明、许可证副本和源码链接。

## 其他组件

- Tauri / Wry / Tao — Apache-2.0 或 MIT
- Svelte / SvelteKit / Vite — MIT
- zip-rs — MIT
- sevenz-rust2 — Apache-2.0
- rfd — MIT 或 Apache-2.0
- chrono — MIT 或 Apache-2.0
- dirs — MIT 或 Apache-2.0
- uuid — Apache-2.0 或 MIT
- thiserror — MIT 或 Apache-2.0

各依赖的完整许可证文本随其源代码包分发，可通过 `cargo metadata` / `pnpm licenses list`
查看。

## Microsoft Visual C++ 运行库

`helper/bin/` 中随附的 `msvcp140.dll`、`vcruntime140.dll`、`vcruntime140_1.dll` 是
Microsoft Visual C++ Redistributable 的可再分发文件，用于让 USVFS 在没有单独安装运行库的
机器上也能工作；它们按 Microsoft 的可再分发条款随本程序一同分发，适用 Microsoft 的许可，
不适用本项目的 GPLv3。
