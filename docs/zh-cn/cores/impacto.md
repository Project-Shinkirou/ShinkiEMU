---
title: impacto
description: impacto（MAGES. 引擎）核心的格式、平台支持、profile 配置、原生行为与限制。
---

# impacto

`plugin_id: impacto` · 引擎家族：MAGES.（`mages`）

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: impacto` · 显示名称 `impacto` · 引擎家族 `mages` |
| 源码与版本 | 上游 [CommitteeOfZero/impacto](https://github.com/CommitteeOfZero/impacto/tree/4e2f8b4d948c1fd86a59d4bca591601a2a1f3cac) (`master` @ `4e2f8b4d`) · [Project-Shinkirou/impacto](https://github.com/Project-Shinkirou/impacto/tree/ba73423fede46693533b715f4d07280776a67a69) (`shinki` @ `ba73423f`, `release_sequence = 15`)；固定版本见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `GPL-2.0-only`（保留 `LICENSE`、`THIRDPARTY.md`、`licenses/Tyranor-Next-MAGES-GPL-2.0.txt`、`licenses/Tyranor-Next-MAGES-ATTRIBUTION.md`、`licenses/NotoSansCJK-OFL.txt` 与 `vendor/libbink2/LICENSE`） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（独立动态核心，`android_dynamic`: `minimum_release = 4`，`requires_context = false`） |
| iOS | 暂不支持（静态 CMake 适配器尚无经验证的 iOS 原生依赖与打包路径） |
| OpenHarmony | 暂不支持（尚未实现原生 OpenHarmony 宿主与核心适配） |

## 格式与执行

impacto 保留 MAGES SC3 VM、原生资源 reader 和游戏专用配置。C++ 接入仍位于 `src/shinki`，Cargo/CMake 构建入口位于 `shinki`。OpenGL 合成、OpenAL 音频、FFmpeg 影片、游戏 UI 和存档继续由原生引擎执行。

Manager 识别 MAGES. 作品目录时，除标准 MPK v2 归档外，也支持成对识别 PC / Steam 发行版的目录布局：`usrdir/script.mpk` 与 `usrdir/system.mpk`（MPK），以及 `data/script.cpk` 与 `data/mes00.cpk`（CRI CPK）。识别命中表示目录属于 MAGES. 引擎家族，具体能否启动仍取决于对应的游戏 profile 与资源完整性。

### Android 核心包

在 Manager 中从官方目录下载 Impacto，或导入与设备匹配的本地 ZIP（`arm64-v8a` 或 `x86_64`）。Android 接受发布序号 4 及以上的版本。游戏配置、着色器、资源、运行库和许可证都随核心打包。`resources_root` 留空时使用安装后的核心库旁边的 `Resources/` 目录；手动指定的路径优先。

Impacto 在会话线程上用 SDL 离屏事件队列和 EGL pbuffer。Android Activity、输入和应用生命周期仍由 Manager 管理，不需要 SDL Activity 或 Android context 扩展（`requires_context = false`）。核心的 Lua 和其他原生依赖符号不对进程中的其他模块公开。

## 选择游戏 profile

在游戏设置的引擎选项中选择 Impacto 随核心包提供的 profile，例如：

- Steam 版《混沌之子》：`cc-steam`
- Steam / PC 版《命运石之门》：`sg-pc`
- Steam / PC 版《命运石之门 0》：`sg0-pc`
- PC 版《秋之回忆 6：三角波澜》：`mo6tw-pc`

启动时未选择有效 profile 会报错。导入的目录应包含该 profile 要求的原版数据布局。Steam 补丁若保留可用的备份归档，可以启用 `use_backup_archives`。

## 存储

将 `save_root` 设为游戏数据和核心 `Resources/` 以外的独立可写目录。桌面和 Android 都使用 `<save_root>/userconfig.toml`。已使用独立目录的用户继续指向原路径，核心不会自动迁移配置。

当前《混沌之子》配置的 `SaveDataType` 为 `None`，没有原生槽位存档。能写配置或重新打开游戏，不能证明原生存读档通过。

## 原生行为与限制

适配层提供 C ABI v3 和 CPU 帧所有权，不在 Manager 重写 MAGES 脚本。fork 保留 DDS 并发读取状态与影片音频释放的所有权修复。Steam 字库从用户实际游戏的 DDS 读取，不作为替代资源分发。

开源依赖路径不打包或加载 Bink DLL。游戏系统数据错误和未运行路线仍须分别记录，query 成功不能证明系统页、影片或存档可用。核心整体以 `GPL-2.0-only` 发布，随包保留 Tyranor-Next-MAGES GPL-2.0 归属声明、`vendor/libbink2/LICENSE` 及各组件许可，二进制分发须核齐原生依赖与对应源码。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
