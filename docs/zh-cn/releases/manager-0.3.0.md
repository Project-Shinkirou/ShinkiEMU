---
title: ShinkiEMU Manager 0.3.0
description: 多关键词组合检索与五维筛选、新增 45 款经典引擎识别与稳定性修复。
---

# ShinkiEMU Manager 0.3.0

- 全面升级游戏库、核心管理页与补丁页的搜索和筛选：支持跨标题、别名、本地化标题、开发商、标签、目录名、引擎、核心与 VNDB/版本 ID 的多关键词组合检索；游戏库新增按引擎、运行状态、兼容性、资料关联状态与游玩状态筛选，并提供启用计数角标、结果统计栏与一键清除。
- 核心管理页新增关键词搜索与「可更新」状态筛选；补丁页第一步同步升级全字段多关键词搜索，并新增 VNDB 关联状态筛选。
- 新增 45 款经典视觉小说引擎识别规则，Manager 已识别引擎家族总数扩展至 86 个。
- 游戏画面默认自适应窗口显示。
- 修复 Windows 运行游戏后退出 Manager 时触发 `nvoglv64.dll` 访问冲突（`0xc0000005`）的问题；恢复桌面 Release 版本的控制台 stdout 日志输出；修复兼容性反馈链接部分字段无法自动填充的问题，并修复凭据与自动更新检测。

本次发布包含 Windows x64、Linux x64、macOS Universal、Android、iOS 自签侧载与 OpenHarmony 包。Android APK 使用正式发布证书；iOS 与 OpenHarmony 包默认不内置原生核心。
