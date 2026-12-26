---
title: 系统架构与源码导览
description: ShinkiEMU 跨仓库生态架构、21 个 Cargo Workspace Crate 分层地图与 Manager 核心子系统开发导览。
---

# 系统架构与源码导览

ShinkiEMU 将跨平台游戏库管理器（**Manager**）与各个**原生引擎核心（Core）**彻底解耦：Manager 负责游戏发现、核心分发、元数据同步、画质滤镜、商店下载、实时翻译与补丁事务；各个引擎核心在独立仓库中构建和发布，通过稳定的 **C ABI v4**（`shinki.emu.native.c.v4`）接入宿主，各自保留原引擎的脚本虚拟机、媒体调度与原生存档语义。

本文面向希望参与 Manager 或生态工具开发的工程师，提供全局仓库边界、工作区结构与五大核心子系统的代码导航。

---

## 一、跨仓库生态架构

```mermaid
flowchart TB
  subgraph Base["底层共享层"]
    Roukaku["RoukakuEngine<br/>byte-source · media-core · platform · headless-protocol"]
    CoreKit["ShinkiEMU-CoreKit<br/>shinki-emu-abi (C ABI v4) · shinki-emu-sdk · shinki-emu-build · core-ci"]
    Roukaku --> CoreKit
  end

  subgraph ManagerRepo["Project-Shinkirou/ShinkiEMU (本仓库)"]
    Manager["shinki-emu-manager<br/>Slint UI · Render/Filter · Probe · Core Host · Distribution · Store · Translation"]
    Tools["工具与验证程序<br/>shinki-emu-headless · shinki-emu-patch · shinki-pack · xtask"]
    Manager <--> Tools
  end

  subgraph CoreRepos["独立引擎核心仓库"]
    FirstParty["自研核心<br/>shinki-emu-musica · shinki-emu-cmvs · shinki-emu-adv32 · shinki-emu-lucifen"]
    ThirdParty["第三方适配 Fork<br/>rfvp · siglus_rs · art3m1s-core · sena-rs · kirikiroid2-web<br/>krkr2 · ethornell-rs · ReMinori · impacto · renpy · cmvs-rs · CrySirror 等"]
  end

  Meta["Project-Shinkirou/shinki-metadata<br/>v1 兼容性/补丁/预设快照 · v2 核心分发目录"]

  Roukaku --> Manager
  CoreKit --> Manager
  CoreKit --> FirstParty
  CoreKit --> ThirdParty

  Manager <-->|"C ABI v4 (shinki_emu_query)"| FirstParty
  Manager <-->|"C ABI v4 (shinki_emu_query)"| ThirdParty
  Meta -. "HTTPS ETag + SHA-256 快照同步" .-> Manager
  FirstParty -. "发布 v2 核心 ZIP + 核心索引 PR" .-> Meta
  ThirdParty -. "发布 v2 核心 ZIP + 核心索引 PR" .-> Meta
```

核心设计边界：

- **Manager Cargo 依赖图不包含任何核心运行时**：[`Cargo.toml`](../../Cargo.toml) 仅将 ABI/SDK 固定在 [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) 的单一提交，底层平台与协议复用 [`RoukakuEngine`](https://github.com/Project-Shinkirou/RoukakuEngine) 的同一提交。
- **独立核心拥有独立发布节奏**：[`build/core-producers.toml`](../../build/core-producers.toml) 记录经审查的外部生产方提交，[`build/cores.toml`](../../build/cores.toml) 记录官方构建矩阵与移动端集成策略；桌面端与 Android 均可在不重新编译 Manager 的前提下导入任意符合 v2 规范的核心包。
- **单一元数据真相源**：[`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) 为官方门户与 Manager 共同提供 v1 兼容性/补丁快照和 v2 核心目录。

---

## 二、Cargo Workspace 21 Crate 与目录全景

本仓库使用 Rust `edition = "2024"`、`resolver = "3"`、`rust-version = "1.99"`，工作区默认许可证为 `GPL-3.0-only`（部分通用工具与示例 crate 采用 `MIT OR Apache-2.0`）。[`Cargo.toml`](../../Cargo.toml) 包含全部 **21 个 Workspace 成员**：

### Manager 主体与基础设施（9 个）

| Crate 名称 | 路径 | 职责概要 |
|---|---|---|
| `shinki-emu-manager` | `Source/Manager/shinki-emu-manager` | 桌面可执行程序与 Android/iOS/OHOS 原生库入口；编排控制器（`manager_app/`）、宿主窗口（`host*.rs`）、平台适配（`platform/`）、CLI 子命令与文本扩展服务。 |
| `shinki-emu-manager-core` | `Source/Manager/shinki-emu-manager-core` | Manager 持久化数据模型与 SQLite 游戏库（`library.rs`）、外观/滤镜/输入映射/作品配置、游戏时长记录与本地 Luau 文本扩展存储。 |
| `shinki-emu-manager-ui-slint` | `Source/Manager/shinki-emu-manager-ui-slint` | 基于 Slint Material 1.1.0 的跨平台界面（`ui/`）、ViewModel 适配器（`adapter.rs`）以及 `zh-CN` → `en`/`ja` 编译期 `.po` 国际化表。 |
| `shinki-emu-render` | `Source/Manager/shinki-emu-render` | `ManagerStageRenderer` 舞台渲染器、`FrameMailbox` 帧交换、主机共享 WGPU 场景服务（`GpuSceneServiceV1/V2/V3`）、GPU 资产缓存与 OHOS 软件呈递。 |
| `shinki-emu-filter` | `Source/Manager/shinki-emu-filter` | 纯 WGSL 超分/缩放/去色带滤镜管线、Real-ESRGAN SRVGG 推理、Magpie Format 4 HLSL 编译桥与 GPU 时间戳性能采样。 |
| `shinki-emu-core-host` | `Source/Manager/shinki-emu-core-host` | C ABI v4 动态/静态核心加载器、多核路由（`shinki.emu.multi_core`）、`NativeSession` 会话包装、模块 owner 生命周期与共享诊断转发桥。 |
| `shinki-emu-core-distribution` | `Source/Manager/shinki-emu-core-distribution` | v2 核心包（`core.json`）校验、在线下载任务管理以及 `cores/.pending/.promotion` 原子安装/卸载事务日志。 |
| `shinki-emu-self-update` | `Source/Manager/shinki-emu-self-update` | Manager 自身 GitHub Releases 版本检查、校验下载与可信发布 URL 白名单。 |
| `shinki-emu-probe` | `Source/Manager/shinki-emu-probe` | 101 个引擎家族的只读目录识别管道、`DetectionTree` 抽象与 `ProbeCache` v2 缓存。 |

### 外部服务与数据 Providers（7 个）

| Crate 名称 | 路径 | 职责概要 |
|---|---|---|
| `shinki-emu-metadata` | `Source/Providers/shinki-emu-metadata` | VNDB / Bangumi / NextMoe 作品元数据查询、自动匹配算法，以及 `shinki-metadata` v1/v2 快照协议、JSON Schema 导出与校验。 |
| `shinki-emu-store` | `Source/Providers/shinki-emu-store` | 编译期商店插件统一契约（`StoreProvider`、`SecretStore`、内嵌 Web 登录 `WebLogin`、防泄漏凭据与进度/取消原语）。 |
| `shinki-emu-steam` | `Source/Providers/shinki-emu-steam` | Steam 商店实现（支持二维码/账号登录、分支与 Depot 选择、分块下载校验，受 `store-steam` feature 控制）。 |
| `shinki-emu-dlsite` | `Source/Providers/shinki-emu-dlsite` | DLsite 商店实现（基于内嵌 WebView 会话 Cookie 获取库与下载计划，受 `store-dlsite` feature 控制）。 |
| `shinki-emu-dmm` | `Source/Providers/shinki-emu-dmm` | DMM 商店实现（基于内嵌 WebView 会话与协议下载，受 `store-dmm` feature 控制）。 |
| `shinki-emu-http` | `Source/Providers/shinki-emu-http` | 统一 `reqwest` + `rustls` 客户端构造器、代理策略与 Android 平台证书验证桥接。 |
| `shinki-emu-translation` | `Source/Providers/shinki-emu-translation` | OpenAI / Anthropic / Google Gemini 实时 LLM 翻译客户端、上下文提示词构造、异步调度与每会话 FIFO 内存缓存。 |

### 独立程序、工具、示例与构建编排（5 个）

| Crate 名称 | 路径 | 职责概要 |
|---|---|---|
| `shinki-emu-headless` | `Source/Programs/shinki-emu-headless` | 独立无窗口核心验收工具（`run`）、规范像素基线比对（`compare`）与 Manager 三语界面离屏截图（`ui`）。 |
| `shinki-emu-patch` | `Source/Tools/shinki-emu-patch` | 沙箱 Luau 离线文件补丁执行引擎、回执读写、受控 HTTPS 哈希下载、原生核心转换桥与原位备份还原。 |
| `shinki-emu-pack` | `Source/Tools/shinki-emu-pack` | 二进制名 `shinki-pack`，用于将独立核心包（Mach-O dylib / ELF `.so`）装配进 iOS 基础 IPA 或 OpenHarmony 基础 HAP 并执行重签与校验。 |
| `shinki-emu-tilefix` | `Source/Examples/shinki-emu-tilefix` | 最小可运行 C ABI v4 教学示例核心（`TILE v1` 棋盘格格式），用于展示 CoreKit 开发模式，不注册到生产核心清单。 |
| `xtask` | `xtask` | `cargo xtask` 工作流编排器：目标矩阵、桌面与移动端打包、发布计划与验证、`shinki-metadata` 运维工具、CI 报告及 Apple 交叉构建镜像制作。 |

### 非 Crate 关键顶层目录

- `Platforms/Android/`：Android Gradle（AGP 9.4.1 / Kotlin / `NativeActivity` / SAF `DocumentsContract` 桥 / `WebView` 登录 / AIDL）宿主工程。
- `Platforms/OHOS/`：OpenHarmony ArkTS + NAPI / `XComponent` 宿主工程（`EntryAbility` 通过 `shinki_ohos_start` 启动 Manager 线程）。
- **iOS 打包说明**：iOS 应用包与内嵌 Framework 目录结构直接由 `xtask/src/apple.rs` 与 `shinki-pack` 结合 Xcode 工具链和 [`Source/Manager/shinki-emu-manager/src/platform/ios.rs`](../../Source/Manager/shinki-emu-manager/src/platform/ios.rs) 组装生成，因此 `Platforms/` 下无需单独维护 Xcode 工程目录。
- `Assets/`：包含 `Branding/`（统一矢量图标与品牌规范）、`Effects/`（内置 WGSL、Anime4K v4.0.1 WGSL/HLSL、Real-ESRGAN SRVGG 着色器与 `dxc.lock.json`）、`Fonts/`（Git LFS 托管的 Noto Sans SC/JP 回退字体及 OFL 许可）。
- `build/`：仓库元数据与构建规则真相源，包括 [`cores.toml`](../../build/cores.toml)、[`core-producers.toml`](../../build/core-producers.toml)、[`engine-families.toml`](../../build/engine-families.toml)、[`targets.toml`](../../build/targets.toml)、[`dependencies.toml`](../../build/dependencies.toml) 以及共享的构建脚本辅助模块（`signed_bundle.rs`、`core_adapters.rs`、`android_dynamic.rs`、`linux-appimage.py`）。

---

## 三、核心子系统开发导览

### 1. Slint UI 与国际化（`shinki-emu-manager-ui-slint`）

界面基于 Slint 1.18.1 与本地封装的 `material-1.1.0` 组件库，主窗口定义在 [`ui/main.slint`](../../Source/Manager/shinki-emu-manager-ui-slint/ui/main.slint)，Rust 侧通过 `SlintManagerAdapter`（`src/adapter.rs`）单向同步 `ManagerViewModel` 并转发界面回调。

#### 响应式布局与导航结构

主窗口扣除系统安全区（`safe-area-insets`）后按可用尺寸划分三档布局：

| 布局档位 | 判断条件（`ui/main.slint`） | 导航形态 | 典型设备 |
|---|---|---|---|
| **Compact** | `usable-width < 600px` | 底部 `NavigationBar`（80px 高；游戏运行、引导页或全屏商店详情页时自动隐藏） | 手机竖屏 |
| **Medium** | `usable-width < 840px \|\| usable-height < 480px` | 左侧紧凑 `CompactRail`（80px 宽） | 手机横屏、小平板 |
| **Expanded** | `usable-width >= 840px && usable-height >= 480px` | 左侧展开式 `NavigationRail` | 桌面端、大平板 |

- **5 个顶级导航页**（`nav-pages`）：`library`（游戏库）、`patch`（补丁）、`cores`（核心）、`filters`（滤镜）、`settings`（设置）。附属页面（如作品详情、游戏设置、搜索 `library-search`、商店 `store`）在导航栏中保持「游戏库」高亮。
- **8 个设置分类**（`ui/pages/settings.slint`）：`appearance`（外观）、`system`（系统）、`library-roots`（库目录）、`network`（网络）、`translation`（实时翻译）、`input`（输入）、`updates`（更新）、`about`（关于，下挂 `about-credits` 等二级页）。

#### 简体中文源语言与编译期 `.po` 校验

Manager 以**简体中文（`zh-CN`）作为唯一源语言**，Slint 中的 `@tr("…")` 与 Rust 代码中的 `tr!("…")` 均直接使用中文原文作为 `msgid`。英文与日文翻译位于：

- `Source/Manager/shinki-emu-manager-ui-slint/translations/en/LC_MESSAGES/shinki-emu-manager-ui-slint.po`
- `Source/Manager/shinki-emu-manager-ui-slint/translations/ja/LC_MESSAGES/shinki-emu-manager-ui-slint.po`

构建期 `build.rs` 会解析两份 `.po` 文件并生成有序静态字符串表（`MSGIDS` / `TRANSLATIONS`）；Rust 侧 `tr!` 宏在编译期通过 `const fn index_of` 对 `MSGIDS` 做二分查找——**若新增的中文 `msgid` 遗漏在任意一份 `.po` 中，编译会直接因 `SHINKI_EMU_I18N_MISSING` 失败**。切勿在业务逻辑中用已翻译的字符串做条件分支判断。

#### 无窗口界面回归测试

修改界面布局、配色或翻译后，可通过 `headless-ui` 使用 Slint `MinimalSoftwareWindow` 软件离屏渲染真实 `ManagerWindow`，无需系统窗口或真实游戏库即可验收深浅主题与三语显示效果（详见[无窗口运行](headless.md)与 [CLI 参考](cli-reference.md#headless-ui)）：

```sh
cargo run --locked -p shinki-emu-manager -- headless-ui \
  --page settings --settings-category translation --language zh-CN --theme dark --output .work/ui-shot
```

---

### 2. 引擎目录识别管道（`shinki-emu-probe`）

`shinki-emu-probe` 负责在不加载任何原生核心、不执行任何游戏代码的前提下识别游戏目录所属的引擎家族。整个 `detection` 模块启用 `#![forbid(unsafe_code)]`，保证纯只读与内存安全。

#### 有界只读 `DetectionTree` 与预算控制

所有识别规则都运行在 `DetectionTree` trait 之上，而非直接调用 `std::fs`：

- **本地文件系统实现**（`LocalTree`）：使用 `symlink_metadata` 拒绝符号链接与特殊文件，仅枚举普通文件与目录。
- **Android SAF 实现**（[`platform/android_tree.rs`](../../Source/Manager/shinki-emu-manager/src/platform/android_tree.rs) 中的 `SafTree` / `SafSource`）：通过 JNI 调用 `MainActivity` 的 `DocumentsContract` 接口（`libraryTreeDocument` / `libraryTreeChildren`）打开只读可定位文件描述符，使 `content://` 授权树复用完全相同的格式解析逻辑与预算上限。
- **固定硬预算**（[`detection/mod.rs`](../../Source/Manager/shinki-emu-probe/src/detection/mod.rs)）：
  - 单次目录识别最多枚举 **`4096`** 个条目（`MAX_ENTRIES`）；
  - 最多读取 **`1024`** 个文件（`MAX_FILES`）；
  - 累计物理读取总量上限 **`32 MiB`**（`MAX_READ_BYTES`），单文件累计读取上限 **`16 MiB`**（`MAX_FILE_READ_BYTES`）；
  - 每个读取/解析检查点都响应 `NativeCancellation`；真实 I/O 失败、取消或超限会返回 `DetectionError`，绝不返回残缺结果或写入无匹配缓存。

#### 101 个引擎家族、缓存与候选排序

- **权威家族表**：[`build/engine-families.toml`](../../build/engine-families.toml)（schema `shinki.emu.engine_families.v1`）定义了全部 **101 个已知引擎家族**的 ID 与对齐 VNDB 的显示名称。核心包中未落入此表的实现不会在 Manager 中显示。
- **`ProbeCache` v2**（[`cache.rs`](../../Source/Manager/shinki-emu-probe/src/cache.rs)）：持久化格式 `VERSION = 2`，与规则版本常量 `detection::CACHE_VERSION = 18` 绑定。缓存按游戏根目录两层以内的文件大小、修改/创建时间戳生成指纹（跳过 `.shinki` 和 `.shinki-musica`），规则升级或目录结构变化时自动失效。
- **候选核心排序**（[`manager_app/recognition.rs`](../../Source/Manager/shinki-emu-manager/src/manager_app/recognition.rs) `choices()`）：识别产出按 `family_id` 排序的 `Vec<EngineDetection>` 后，Manager 将其与已安装的核心清单匹配并按三级优先级排序：
  1. **完整结构验证证据优先于仅候选证据**（例如验证了 `XP3` 之外启动引用的条目，高于仅作候选标记的条目）；
  2. **专用单家族核心优先于多家族合集核心**（例如同时装有专用 `rfvp` 与合集 `CrySirror` 时优先推荐专用核心）；
  3. **按 `plugin_id` 字典序稳定兜底**。

#### 步骤指南：如何新增一个引擎家族识别器

1. **登记家族 ID**：在 [`build/engine-families.toml`](../../build/engine-families.toml) 按字母序加入 `<family-id> = "<VNDB 显示名>"`。
2. **编写只读结构检测模块**：在 `Source/Manager/shinki-emu-probe/src/detection/` 下新建模块或在 `formats.rs` / `public_formats.rs` 中补充解析函数。必须通过 `Scan::bytes` / `Scan::read_at` 在预算内校验文件魔数、头结构与索引边界，切勿仅靠后缀名、作品名或 EXE 名称判断。
3. **接入扫描管线**：在 [`detection/builtin.rs`](../../Source/Manager/shinki-emu-probe/src/detection/builtin.rs) 的 `recognize()` 或 `inspect_file()` 中按扫描顺序挂载新检测器，命中后调用 `scan.matched("<family-id>", "<format>")`。
4. **递增缓存版本**：将 [`detection/mod.rs`](../../Source/Manager/shinki-emu-probe/src/detection/mod.rs) 中的 `pub const CACHE_VERSION: u32` 加 1，确保旧用户的 `ProbeCache` 立即重扫。
5. **补充单元测试**：在 `shinki-emu-probe` 内用纯代码构造的最小合法/截断/畸形字节夹具编写单元测试（严禁提交任何商业游戏文件），验证正向命中、坏数据忽略与预算超限行为。
6. **同步文档**：在 `docs/{zh-cn,en,ja}/core-abi.md` 记录识别依据与覆盖边界。

---

### 3. 渲染、滤镜与 GPU 后端（`shinki-emu-render` & `shinki-emu-filter`）

```mermaid
flowchart LR
  Core["原生核心"] -->|"CPU 帧租约 / GpuSceneService V1/V2/V3"| Mailbox["FrameMailbox"]
  Mailbox --> Stage["ManagerStageRenderer"]
  Stage -->|"可选 V3 资产级预滤镜<br/>(alpha-safe + LRU 缓存)"| Scene["WgpuSharedSceneRenderer<br/>(5 槽位纹理轮换)"]
  Scene --> Filter["FilterEngine<br/>纯 WGSL / Anime4K / SRVGG / Format4 HLSL"]
  Stage -->|"CPU 帧上传"| Filter
  Filter -->|"可选 Lanczos3 窗口缩放"| Present["Slint Stage Texture / OHOS 软件帧"]
  Filter -. "TIMESTAMP_QUERY" .-> Perf["FilterPerfCapture<br/>(120 帧滑动统计)"]
```

#### 舞台渲染与 GPU 场景服务（`GpuSceneServiceV1/V2/V3`）

- **`ManagerStageRenderer`**（[`stage_renderer.rs`](../../Source/Manager/shinki-emu-render/src/stage_renderer.rs)）实现 `ShinkiUnderlayRenderer` trait，负责在主渲染线程持有 WGPU `Device`/`Queue`，消费来自 `FrameMailbox` 的 CPU 帧或 GPU 场景命令，并在滤镜链构建成功并完成首帧调度后才提交替换（失败时自动保留上一条已生效滤镜链）。
- **`GpuSceneServiceV1`**（[`stage_gpu.rs`](../../Source/Manager/shinki-emu-render/src/stage_gpu.rs)）：核心通过不透明目标 ID 向宿主提交有序的 `SceneCommand`（贴图、精灵、字形等），宿主在内部 `WgpuSharedSceneRenderer` 的 5 槽位纹理池中渲染，常规出帧无需经 CPU 读回像素；仅存档缩略图或特效需要时按需调用 `capture`。
- **`GpuSceneServiceV2`**：在 V1 表尾追加 `present_raster`，允许已在 CPU 绘制好的特殊像素特效与 V1 场景命令共用同一目标 ID 与宿主帧代次直接上传呈递，而不降级回基础 CPU 帧租约。
- **`GpuSceneServiceV3` 与资产级预滤镜缓存**（[`stage_gpu_assets.rs`](../../Source/Manager/shinki-emu-render/src/stage_gpu_assets.rs)）：在 V2 表尾追加 `register_filtered_asset`，允许核心在合成前将独立解码的背景/立绘交给宿主提前过一遍滤镜并驻留在 LRU 缓存中：
  - 缓存显存预算：**移动端（Android/iOS/OHOS）`192 MiB`**，**桌面端 `512 MiB`**；淘汰时自动回退绑定原始未放大纹理。
  - 含 Anime4K 或 Real-ESRGAN 的链先向全透明区域扩张最多 4 像素的边缘颜色，再过滤不透明 RGB。宿主将原始 Alpha 双线性缩放到最终尺寸后合并。其他链仅在所有阶段都支持透明度时直接处理 RGBA，否则按需使用 Lanczos3。

#### 滤镜管线、Real-ESRGAN 与 Magpie Format 4

- **31 个内置 UI 预设**（[`manager_app/filters.rs`](../../Source/Manager/shinki-emu-manager/src/manager_app/filters.rs) `BUILTIN_IDS`）：涵盖纯 WGSL 计算着色器实现的 **Anime4K v4.0.1**（Restore / Upscale / UpscaleDenoise × `S`/`M`/`L`/`VL` 共 12 档、组合预设 Mode A/B/C 及原版小模型）、**Real-ESRGAN AnimeVideo v3**（2×/3×/4×）、**xBRZ**（2×/3×/4×）、**AMD FSR 1.0**（EASU + RCAS 两阶段）、**Deband**、**SharpBilinear**、**Lanczos3**、**Scale2x**，以及内置 HLSL 平滑放大、锐化与传统 Magpie Anime4K 组合。
- **Real-ESRGAN `SRVGGNetCompact`**（[`realesr_compact.rs`](../../Source/Manager/shinki-emu-filter/src/effects/realesr_compact.rs)）：读取 `<数据目录>/effects/models/realesr-animevideov3-x<scale>.shinki-srvgg` 权重文件（魔数 `SHINKISRVGG\0`、64 特征通道 × 16 层残差块、支持 FP16/FP32、内置载荷 SHA-256 校验），以 256×256 分块加 18 像素 halo 边界在纯 WGSL 中推理；当用户请求 2×/3× 且仅存在 4× 官方权重时，自动以 4× 推理后级联一段 `Lanczos3` 缩放。
- **Magpie Format 4 HLSL 编译链路**（[`format4.rs`](../../Source/Manager/shinki-emu-filter/src/effects/format4.rs)、[`compiler.rs`](../../Source/Manager/shinki-emu-filter/src/effects/compiler.rs)）：解析 Magpie Format 4 注释头与参数后，通过 `hassle-rs` 调用外部 DXC（`cs_6_6`、`-spirv -fspv-target-env=vulkan1.1 -fvk-use-dx-layout -HV 2021`）编译为 SPIR-V，再经 `wgpu::naga` 解析、校验并转译为 WGSL。此后端要求设备具备 `wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES` 且存在可用 DXC（可通过 `SHINKI_EMU_DXC_PATH` 指定）。

#### GPU 后端选择、看门狗与性能覆盖层

- **后端选择与启动看门狗**（[`graphics_backend.rs`](../../Source/Manager/shinki-emu-manager/src/graphics_backend.rs)）：
  - 各平台可选值：Windows `auto`（默认 DX12 带回退）/ `dx12` / `vulkan`；Linux `auto`（默认 Vulkan 带回退）/ `vulkan` / `gl`；Android `auto` / `vulkan`；OpenHarmony `auto` / `software`；macOS / iOS 仅 `auto`（Metal）。环境变量 `WGPU_BACKEND` 生效时会跳过持久化后端设置。
  - **防闪退看门狗**：当用户选择非 `auto` 后端时，启动阶段先在 SQLite `app_state` 写入 `graphics.pending_backend`，直到首帧成功呈递才清除。如果图形初始化导致进程崩溃，下次启动检测到残留的 `graphics.pending_backend`，会自动将 `graphics.backend` 复位为 `auto` 并弹出恢复提示。
- **滤镜性能覆盖层**（[`filter_perf.rs`](../../Source/Manager/shinki-emu-filter/src/filter_perf.rs)）：按会话/输出代次/尺寸维护 120 帧滑动窗口统计每阶段 CPU 编码耗时与帧间隔；当设备支持 `wgpu::Features::TIMESTAMP_QUERY` 且时间戳周期有效时，自动启用 4 槽位异步回读池采集各阶段真实 GPU 执行毫秒数。

---

### 4. 商店、元数据与实时翻译 Providers（`Source/Providers/*`）

#### 编译期商店插件（`shinki-emu-store`）

- 所有商店实现统一遵循 `shinki-emu-store` 中的异步 trait 与 `SecretStore` 凭据存储契约，密码与 Cookie 使用 `Zeroizing` 包装且刻意不实现 `Debug`，避免凭据误入诊断日志。
- Manager 的 [`Cargo.toml`](../../Source/Manager/shinki-emu-manager/Cargo.toml) 默认开启 `store-steam`、`store-dlsite`、`store-dmm` 三个 Cargo feature，可通过 `--no-default-features --features store-steam` 按需裁剪。
- 新增商店步骤：在 `Source/Providers/` 新增实现 `shinki-emu-store` trait 的 crate → 在 `shinki-emu-manager/Cargo.toml` 添加可选依赖与 feature → 在 `Source/Manager/shinki-emu-manager/src/manager_app/store.rs` 注册实例；登录网页态统一通过 `LoginKind::Web(&WebLogin)` 接入宿主内嵌系统 WebView（Windows WebView2 / macOS & iOS WKWebView / Linux WebKitGTK / Android WebView）。

#### 元数据与快照同步（`shinki-emu-metadata`）

- `MetadataSyncClient`（[`sync.rs`](../../Source/Providers/shinki-emu-metadata/src/sync.rs)）默认从 `https://project-shinkirou.github.io/data/shinkiemu/v1/` 使用 `If-None-Match` / `ETag` 增量拉取 `index.json` 及其声明的索引文件，并对每个文件核验字节大小上限（单文件 ≤ 8 MiB）与 SHA-256。
- 官方[核心目录](https://project-shinkirou.github.io/data/shinkiemu/v3/cores.json)采用 v3。原生 ZIP 的清单仍为 `shinki.emu.core_package.v2`，加载时还要匹配目标平台和 CoreKit ABI v4。
- 作品识别后，可通过 VNDB / Bangumi / NextMoe 客户端检索标题、发行版与封面并写入本地缓存。

#### 实时 LLM 翻译与 Luau 文本扩展（`shinki-emu-translation` & `text_service.rs`）

- `shinki-emu-translation` 实现 **OpenAI**（支持 Chat Completions 等协议）、**Anthropic** 与 **Google Gemini** 三种 HTTP 接口；URL 校验强制要求 `https://`，明文 `http://` 仅放行本机回环地址（`localhost`、`127.0.0.1`、`[::1]`），单次响应上限 1 MiB。
- `TranslationSessionCache`（[`cache.rs`](../../Source/Providers/shinki-emu-translation/src/cache.rs)）是**纯内存、按单次游玩会话隔离的 FIFO 缓存**（默认上限 128 条 / 256,000 字符），不落盘也不跨会话持久化，游戏关闭或上下文失效（读档/回溯）时自动丢弃。
- Manager 侧 [`text_service.rs`](../../Source/Manager/shinki-emu-manager/src/text_service.rs) 中的 `TextReplacementBridge` 在独立命名线程 `shinki-extensions-luau`（1 线程 Tokio 运行时 + 64 MiB 内存限制的 Luau VM）上顺序执行用户启用的本地 Luau 文本扩展与 `AsyncTranslationService`，对外同时向核心暴露 ABI v4 的同步 `HostServices.text` 回调与非阻塞 `AsyncTextServiceV1` 服务表。

---

### 5. 核心分发与宿主加载（`shinki-emu-core-distribution` & `shinki-emu-core-host`）

#### v2 核心包验证与安装来源隔离

`shinki-emu-core-distribution` 负责验证和暂存每个独立核心 ZIP（[`core_package_v2.rs`](../../Source/Manager/shinki-emu-core-distribution/src/core_package_v2.rs)）：

- 校验 `core.json`（`shinki.emu.core_package.v2`）中的 `plugin_id`、ABI 指纹、与编译期 `SHINKI_EMU_BUILD_TARGET` 完全一致的 `runtime.target`、至少包含一个[`build/engine-families.toml`](../../build/engine-families.toml) 已知家族实现、归档条目数（`< 8192`）与解压总量（`≤ 2 GiB`），并逐一核对载荷文件 SHA-256（自研核心同时校验 40 位小写十六进制 `source-commit.txt`）。
- 校验通过后在核心目录内写入宿主私有的 `install-receipt.json`（`shinki.emu.core_install.v1`），绑定安装来源（`Local` / `Official` / `ThirdParty(url)`），防止本地导入包冒充官方来源，更换来源或覆盖本地导入时需用户显式确认（`ReplacementConsent`）。

#### `.pending/.promotion` 原子安装日志

动态库一旦被进程加载就无法在运行期安全原地覆盖（Windows 还会锁定文件句柄）。因此：

1. 安装、更新或卸载请求会先在 `cores/.pending/` 下创建临时目录（`.partial-*`）解包验签，再落盘为待生效目录或 `<stem>.remove` 标记，**不触碰正在运行的已加载核心**。
2. 下次启动 Manager、在 owner 加载任何核心库之前，执行 `promote` 流程：通过 `cores/.pending/.promotion` 目录中的事务日志将旧核心移入备份槽、将新核心原子重命名至 `cores/<stem>/`，最后原子清理日志目录。
3. 若切换途中发生断电或崩溃，下次启动检测到残留 `.promotion` 日志时自动执行 `recover_promotion` 恢复或回滚，且任何新安装/删除操作在未清理日志前会被拒绝。

#### 零探测扫描与延迟 Owner 线程激活

- **扫描阶段零原生调用**：启动 Manager、扫描游戏库或浏览核心列表时，`manager_app/recognition.rs` 仅读取已通过校验的 `core.json` 与只读 `shinki-emu-probe` 结果，**绝不加载动态库或调用 `shinki_emu_query`**。
- **延迟激活**：仅当用户显式发起四类动作之一（`ConfigureGame`、`Defaults`、`Diagnose`、`Launch`）时，Manager 才向专用的原生 owner 线程（`FAMILY_OWNER_STACK_BYTES = 8 MiB` 栈预算）派发激活命令。
- **宿主加载与多核选择**（`shinki-emu-core-host`）：`LoadedFamilyPlugin` 负责 `dlopen`（或移动端签名包内绑定）、版本与函数表校验、可选协商 `shinki.emu.multi_core` v1（按逻辑 `plugin_id` 或游戏路径选取对应 `CoreApi` 表）、接入线程局部防重入诊断桥，并将所有普通 ABI 调用串行固定在 owner 线程上执行。

---

## 下一步阅读

- 打算编写或移植引擎核心？请继续阅读 [核心开发与引擎移植指南](core-development.md) 与 [核心 ABI 与 SDK](core-abi.md)。
- 打算编写汉化或资源补丁？请阅读 [Luau 补丁编写与沙箱 API 指南](patch-authoring.md)。
- 查找构建参数、CLI 开关与环境变量？请查阅 [命令行工具与环境变量参考](cli-reference.md) 与 [从源码构建](build-and-release.md)。
