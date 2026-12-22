---
title: CrySirror
description: 多引擎核心 CrySirror 的多核心架构、33 个逻辑子核心清单、配置项与使用说明。
---

# CrySirror

`plugin_id: CrySirror`（核心包 ID） · 多引擎核心（`family_id: crysirror`，涵盖 33 个逻辑子核心）

该外部核心基于 [xmoezzz/CrySirror](https://github.com/xmoezzz/CrySirror)，通过组织适配仓库 [Project-Shinkirou/CrySirror](https://github.com/Project-Shinkirou/CrySirror/tree/codex/shinkiemu-all-engines) 接入 ShinkiEMU，在单个核心包内为 33 个视觉小说与游戏引擎家族提供原生运行时。

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | 核心包 `plugin_id: CrySirror`（`family_id: crysirror`），运行时导出 33 个独立逻辑核心 ID |
| 源码与版本 | 上游 [xmoezzz/CrySirror](https://github.com/xmoezzz/CrySirror/tree/f838310b3951eebe49a072a7fe4813c2a8dcacec) (`main` @ `f838310b`) · [Project-Shinkirou/CrySirror](https://github.com/Project-Shinkirou/CrySirror/tree/25151a42dd4ef6a140b1904d72fdd34b118a01f1) (`Shinki` @ `25151a42`, `release_sequence = 13`)；固定提交见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `MPL-2.0`（保留 `LICENSE`、`crates/crysirror-shinkiemu/MODIFICATIONS.md`、`crates/crysirror-formats-arc/LICENSE.md`） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（独立动态核心，`android_dynamic`: `minimum_release = 2`，`requires_context = true`） |
| iOS | 暂不支持（无签名 iOS Framework） |
| OpenHarmony | 暂不支持（无 OpenHarmony 核心构建） |

## 多核心架构与配置说明

CrySirror 通过 C ABI v3 的 `shinki.emu.multi_core` v1 扩展，以**单个动态库**向 Manager 暴露 **33 个逻辑核心**。安装、升级或卸载均以 `CrySirror` 核心包为单位，而游戏绑定与引擎设置则精细到具体的逻辑子核心：

- **按子核心配置全局默认值（Manager 0.4.1+）**：在 Manager 的**核心**页展开 `CrySirror` 核心包后，可以为每个逻辑子核心单独配置和重置全局默认参数；若逻辑核心声明了路径类型筛选扩展（`shinki.emu.config_paths`），Manager 会在选择文件或目录时实时校验路径。
- **填写兼容性报告的核心 ID**：向社区提交兼容性报告或排障信息时，核心 ID 必须填写实际运行的**精确逻辑核心 ID**（例如 `crysirror-qlie`、`crysirror-ethornell`），**不要填写包名 `CrySirror`**。
- **与其他核心并存**：当某个引擎家族同时存在专用核心（如 `rfvp`、`siglus_rs`、`ethornell-rs`、`shinki.emu.cmvs` 等）与 CrySirror 逻辑子核心时，两者完全独立，用户可在游戏设置中自由切换实现。

## 33 个逻辑子核心清单

下表与 [`build/cores.toml`](../../../build/cores.toml) 声明保持一致：

| 逻辑核心 ID（`id`） | 引擎家族 ID（`family_id`） | 家族名称（`family_name`） |
| --- | --- | --- |
| `crysirror-qlie` | `qlie` | QLIE |
| `crysirror-avg32` | `avg32` | AVG32 |
| `crysirror-reallive` | `reallive` | RealLive |
| `crysirror-krkr` | `krkr` | KiriKiri |
| `crysirror-siglus` | `siglus` | Siglus |
| `crysirror-ethornell` | `ethornell` | BGI |
| `crysirror-softpal` | `softpal` | SoftPAL |
| `crysirror-fvp` | `fvp` | RFVP |
| `crysirror-onscripter` | `onscripter` | NScripter |
| `crysirror-adv32` | `adv32` | CIRCUS |
| `crysirror-catsystem2` | `catsystem2` | CatSystem2 |
| `crysirror-majiro` | `majiro` | Majiro |
| `crysirror-system4` | `system4` | System4 |
| `crysirror-system-nnn` | `system-nnn` | System-NNN |
| `crysirror-sugarpot` | `sugarpot` | SugarPot |
| `crysirror-rscript` | `rscript` | codeX RScript |
| `crysirror-n-system` | `n-system` | N-System |
| `crysirror-n2system` | `n2system` | N2System |
| `crysirror-malie` | `malie` | Malie |
| `crysirror-willplus` | `willplus` | WillPlus |
| `crysirror-cmvs` | `cmvs` | CMVS |
| `crysirror-cvns` | `cvns` | CVNS |
| `crysirror-exhibit` | `exhibit` | ExHibit |
| `crysirror-musica` | `musica` | minori |
| `crysirror-cm3d2` | `cm3d2` | CM3D2 |
| `crysirror-com3d2` | `com3d2` | COM3D2 |
| `crysirror-amanatsu` | `amanatsu` | AmanatsuLocation |
| `crysirror-renpy` | `renpy` | Ren'Py |
| `crysirror-cocos2d-x` | `cocos2d-x` | Cocos2d-x |
| `crysirror-tyranoscript` | `tyranoscript` | TyranoScript |
| `crysirror-unity` | `unity` | Unity |
| `crysirror-flash` | `flash` | Flash |
| `crysirror-naughty-dog` | `naughty-dog` | Naughty Dog (Uncharted 2) |

Manager 通过有界的文件头、目录布局和启动配置识别上述引擎家族（详见[核心 ABI — 目录识别](../core-abi.md#目录识别)）。逻辑核心列入清单仅代表核心包提供了对应前端与运行时入口，不表示该引擎家族的所有商业作品、加密变体或功能均已完成兼容验证。

## 常见引擎配置与测试说明

### QLIE（`crysirror-qlie`）

- **`skip_disc_check`**：是否跳过实体光盘验证，默认为 `false`（关闭）。若已将正版游戏安装至本地且需要跳过光盘检查，请显式开启此项。
- **`font_locale`**：指定字体语言偏好；运行简体中文汉化版时可设置为 `zh-Hans`。
- **`mixed_resource_names`**：混合编码资源名称开关。针对使用 Silvana GBK 汉化启动器等将非原版编码路径混入资源包的发行版，请开启此项。
- **离线覆盖补丁配方**：仓库提供内置 Luau 配方示例 [`Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau`](../../../Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau)，可将本地 `translation.pack` 或 Silvana 启动器中的汉化资源离线打包为独立覆盖卷，保持原始游戏数据完整。

### NScripter / ONScripter（`crysirror-onscripter`）

对于 Manager 识别为 NScripter 家族的作品，`crysirror-onscripter` 是当前可用的原生逻辑核心。请在游戏设置中选择 `CrySirror` 下的 `crysirror-onscripter` 进行加载与测试。

### 无窗口模式快进（Headless）

使用 `shinki-emu-headless` 进行自动化回归或长流程画面验收时，可通过核心配置项 `headless_steps_per_frame` 设置每帧推进步数（合法范围 `1..=8`），并配合 `--audio-device nullaudiodevice` 使用空音频设备加速推进。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
