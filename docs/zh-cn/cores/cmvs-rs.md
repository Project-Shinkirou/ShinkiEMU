---
title: cmvs-rs
description: 外部 CMVS/CVNS 核心的上游覆盖范围、平台支持、配置与宿主限制。
---

# cmvs-rs

项目分支标签 `snapshot-7887d98425ad-shinki-5` 使用未打标签的上游快照。v0.2.2 仅为上游基线。配置与存档和自研 CMVS 分开管理。

`plugin_id: cmvs-rs` · 引擎家族：CMVS / CVNS（`cmvs`）

这个外部核心通过组织适配仓库 [Project-Shinkirou/cmvs-rs](https://github.com/Project-Shinkirou/cmvs-rs/tree/shinki) 接入 [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs)。它与 ShinkiEMU 自研的 [`shinki.emu.cmvs`](shinki-emu-cmvs.md) 并存，选择其中一个不会替换或配置另一个。两者的 VM、渲染器、兼容范围和存档策略各自独立。

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: cmvs-rs` · 显示名称 `cmvs-rs` · 引擎家族 `cmvs` |
| 源码与版本 | 上游 [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs/tree/7887d98425ad15e22f993111d293fbc7a41ab54c)（`main` @ `7887d984`） · 适配仓库 [Project-Shinkirou/cmvs-rs](https://github.com/Project-Shinkirou/cmvs-rs/tree/b6b8e76a154f2e4d1681eef6d98732e6d7f9b599)（`shinki` @ `b6b8e76a`，`release_sequence = 5`）；固定提交见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `MIT OR Apache-2.0`（保留 `LICENSE-MIT`、`LICENSE-APACHE`、`THIRD_PARTY_NOTICES.txt`、`MODIFICATIONS.md`） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | 暂不支持（`cmvs-desktop` 与 `cmvs-audio` 原生后端缺少 Android Activity 与音频生命周期支持） |
| iOS | 暂不支持（`cmvs-native` 缺少 iOS 字体宿主、原生音频与会话生命周期支持） |
| OpenHarmony | 暂不支持（`cmvs-audio` 缺少 OHAudio 后端，适配器缺少 OpenHarmony 生命周期支持） |

独立适配包直接固定上游引擎依赖。Windows 无界面测试已打开《天津罪》并捕获非黑画面。完整路线和其他平台尚未验证。

## 覆盖范围

仅支持上游登记的 CMVS/CVNS 作品。具体发行版本、格式分支和运行限制见[上游登记清单](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/crates/cmvs-profile-research/profiles/games.txt)和[上游状态报告](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/docs/games/README.md)。PS2A 格式探测命中只表示找到了引擎数据，不代表对应发行版本受支持或可玩。未登记的数据或可执行文件会被上游在 open 时拒绝；adapter 保留这项检查，不另加作品白名单。

上游的 `UnknownGame` 和 `UnknownBinary` 在打开时映射为 `NO_MATCH`。文件读写、资源缺失和解码失败仍返回 `CORE_ERROR`。

工作线程复用上游运行时、CPU 合成和原生音频。已发布的画面在核心关闭后仍保持有效，直到宿主释放。

## 配置与存档

- `encoding`：默认使用 `auto`，依次检查 `encoding.txt`、`conversion.json` 和脚本，无法判断时使用 Shift-JIS。也可指定 `shift-jis`、`gbk` 或 `utf-8`。
- `profile`：可选的上游引擎 profile 覆盖，供研究使用；留空时按上游规则识别。
- `font` 与 `font-face`：指定字体文件和面索引。留空时从系统字体中选择，GBK 优先简体中文，其余优先日语。没有可用字体时记录警告并继续运行。
- `user-data-dir`：上游可选用户数据目录，必须在游戏目录外，默认留空。值原样传给上游，不增加托管存档根，也不重定向到 `.shinki`。不配置时保留上游写档屏障。adapter 不迁移或覆盖既有存档。
- `block-unreviewed` / `block-presumed`：上游命令闸门，默认均为 `false`。放行命令不等于确认兼容。

## 宿主 ABI 限制

C ABI v3 没有自定义光标位图、显示器枚举/选择或画面比例/滤镜策略字段。纯外观光标请求保留 Host 默认光标，并输出一次诊断；其他无法表达的请求返回 `UNSUPPORTED`，错误说明缺失能力。对话框走宿主窗口服务并支持取消；headless 宿主不会编造用户选择。核心不创建原生游戏窗口。

适配包保留上游存档格式和许可声明。[`build/core-producers.toml`](../../../build/core-producers.toml) 固定适配器提交，[适配器锁文件](https://github.com/Project-Shinkirou/cmvs-rs/blob/shinki/Cargo.lock)固定引擎源码。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
