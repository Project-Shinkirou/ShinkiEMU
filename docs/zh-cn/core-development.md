---
title: 核心开发与引擎移植指南
description: 使用 ShinkiEMU CoreKit 从零实现独立 C ABI v3 核心，或将现有开源视觉小说引擎适配并发布到 ShinkiEMU 生态的完整工程指南。
---

# 核心开发与引擎移植指南

新核心可先阅读[共享运行时选型与接入](shared-runtime.md)，按需使用 CoreKit 的纹理驻留、资源缓存和异步文本接口。

ShinkiEMU 的所有引擎核心均在各自独立仓库中开发、测试与打包，通过公开的 [ShinkiEMU CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) 提供的 **C ABI v3**（`shinki.emu.native.c.v3`）接入 Manager。核心不需要修改 Manager 代码即可在桌面端和 Android 上通过本地 ZIP 导入或在线目录直接运行。

在动手前，请先确认你的目标属于以下哪一条路径：

- **路径 A（自研新核心）**：为尚无开源跨平台实现的引擎从零编写独立核心（推荐使用 Rust + `shinki-emu-sdk`），配套工作流见 [shinkiemu-new-core](../../.agents/skills/shinkiemu-new-core/SKILL.md)。
- **路径 B（移植/适配现有开源引擎）**：将社区已有的 Rust / C / C++ / Python 等开源引擎接入 C ABI v3，配套工作流见 [shinkiemu-integrate-existing-core](../../.agents/skills/shinkiemu-integrate-existing-core/SKILL.md) 与 [shinkiemu-upstream](../../.agents/skills/shinkiemu-upstream/SKILL.md)。

完整的 ABI 语义与内存所有权约定请配合阅读 [核心 ABI 与 SDK](core-abi.md)。

## 共享机制，策略留在核心

新增辅助函数前，先查项目锁定的 [CoreKit SDK](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/Source/SDK/shinki-emu-sdk) 和 [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine/tree/main/Engine/Source/Runtime)。链接指向上游源码，实际能力以构建所用版本为准。

- **宿主与 SDK**。通过协商后的宿主服务访问设备和窗口、接收输入、输出 PCM 和提交帧。时间换算、输入归一化、字体排版与栅格化、图形、纹理、资源访问和媒体处理优先复用 SDK 与 RoukakuEngine。高频循环留在核心内，跨 ABI 批量提交 PCM 缓冲区、帧或命令列表。这些需求无需新增 ABI。
- **引擎行为**。时钟负责计时。语音播放时按下确认键，究竟是显示整句、跳过延迟还是推进脚本，由核心决定。逐字显示、选择、剧情推进、等待和调度规则由各引擎保留。RoukakuVN 保持独立，只共享不参与这些决策的基础设施。
- **引擎家族**。根据脚本结构和行为识别 VM。单凭 LNK 或 AFS 容器无法判定引擎世代。KID 可以在一个核心内保留 SC3 和 BIP 两套 VM。共享内部原语前，先核对操作数位宽、溢出、写回和可观察时序。程序计数器、调用栈、寄存器、随机序列和存档语义分别由各 VM 管理。例如，比较运算可以复用，跳转目标和标志位写入仍可各不相同。

只有独立引擎确实需要同一套稳定契约时，才提议新增可选的 SDK 功能。记录实际调用方、失败与取消行为、各平台支持情况和 WebAssembly 回退路径。通过默认关闭的 Cargo feature 提供该能力，避免增加默认依赖。为原生平台和 WebAssembly 提供可移植路径，并保留非 Rust 核心使用的宿主契约。

---

## 路径 A：使用 ShinkiEMU CoreKit 从零开发独立新核心

仓库内置了最小可运行教学核心 [`Source/Examples/shinki-emu-tilefix`](../../Source/Examples/shinki-emu-tilefix/)（解析自造的 12 字节 `TILE v1` 棋盘格文件并支持空格翻转颜色与暂停扩展），下面逐文件拆解一个标准 Rust 核心的完整骨架。

### 1. 配置 `Cargo.toml`

参考 [`Source/Examples/shinki-emu-tilefix/Cargo.toml`](../../Source/Examples/shinki-emu-tilefix/Cargo.toml)：

```toml
[package]
name = "shinki-emu-tilefix"
version = "0.1.0"
edition = "2024"
license = "MIT OR Apache-2.0"

[lib]
crate-type = ["rlib", "cdylib"]

[features]
dynamic-plugin-export = []

[dependencies]
shinki-emu-abi = { git = "https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit", rev = "<pin-rev>" }
shinki-emu-sdk = { git = "https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit", rev = "<pin-rev>", default-features = false, features = ["runtime"] }

[build-dependencies]
shinki-emu-build = { git = "https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit", rev = "<pin-rev>" }
```

要点：

- 同时声明 `rlib`（便于单元测试和静态集成）与 `cdylib`（产出 `.dll`/`.so`/`.dylib` 动态核心）。
- 将 `shinki-emu-abi`、`shinki-emu-sdk`、`shinki-emu-build` 固定在 **CoreKit 的同一个提交**，并与当前目标 Manager 的 CoreKit 版本保持 ABI v3 兼容。
- 用 `dynamic-plugin-export` feature 控制是否导出全局 C 符号 `shinki_emu_query`，避免未来静态链接多个核心时发生符号冲突。

### 2. 编写 `build.rs` 输出构建清单

参考 [`Source/Examples/shinki-emu-tilefix/build.rs`](../../Source/Examples/shinki-emu-tilefix/build.rs)：

```rust
use shinki_emu_build::{BuildAsset, CoreBuildManifest, write_core_build_manifest};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for input in ["HOST", "TARGET", "PROFILE"] {
        println!("cargo:rerun-if-env-changed={input}");
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()?;
    let id = "shinki.example.tilefix";
    let mut manifest = CoreBuildManifest::new(id, "rust-cdylib")?;
    for file in ["LICENSE-MIT", "LICENSE-APACHE"] {
        println!("cargo:rerun-if-changed=../../../{file}");
        manifest.licenses.push(BuildAsset {
            source: root.join(file),
            dest: format!("licenses/{id}/{file}"),
        });
    }
    write_core_build_manifest(&manifest)?;
    Ok(())
}
```

`write_core_build_manifest` 会在构建期记录目标架构、库类型、随包资源与许可证文件，供 CoreKit `core-ci` 打包工具直接组装 v2 核心 ZIP。

### 3. 在 `src/lib.rs` 实现 C ABI v3 入口与 FFI 边界

参考 [`Source/Examples/shinki-emu-tilefix/src/lib.rs`](../../Source/Examples/shinki-emu-tilefix/src/lib.rs)，核心入口须严格遵守以下契约：

1. **导出 `shinki_emu_query`**：检查 `output` 非空后先写入 `null`，再校验 `version == abi::ABI_VERSION`（当前为 **`3`**）；版本不匹配返回 `abi::UNSUPPORTED`，匹配则写入指向静态 `abi::CoreApi` 表的指针。**`query` 内严禁做文件 I/O、起线程或安装全局 logger。**

```rust
#[cfg(feature = "dynamic-plugin-export")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shinki_emu_query(
    version: u32,
    output: *mut *const abi::CoreApi,
) -> abi::Status {
    if output.is_null() {
        return abi::INVALID_ARGUMENT;
    }
    unsafe { output.write(std::ptr::null()) };
    if version != abi::ABI_VERSION {
        return abi::UNSUPPORTED;
    }
    unsafe { output.write(&API) };
    abi::OK
}
```

2. **强制 `catch_unwind` FFI 边界**：所有回调通过统一包装函数 `boundary(error, || ...)` 执行 `catch_unwind(AssertUnwindSafe(run))`，将 panic 转换为 `abi::PANICKED` 状态码与结构化 `abi::Error`，绝不允许 Rust 异常展开跨越 C ABI。
3. **`describe` 返回不可变静态元数据**：填写 `family_id`、`plugin_id`、`version`、`formats`、`capabilities`（至少包含 `abi::CAP_CPU_SURFACE`）、`display_name`、`family_name`、配置字段表及 `RenderExtentSupport`。
4. **`probe` 借用存储策略**：找不到游戏特征时返回 `abi::NO_MATCH`（正常结果，不写入诊断错误）。动态生成的 `game_id` 可存放在 `thread_local! { static GAME_ID: RefCell<String> }` 中，宿主保证在下一次普通调用前完成复制。
5. **`open` 防泄漏**：在校验参数前先执行 `(*output).session = null_mut()`；校验 `request.header.accepts::<abi::OpenRequest>()`、`request.host.header.accepts::<abi::HostServices>()`、`session_epoch != 0` 与配置项后再启动工作线程；若启动后检测到已取消则立即停止线程并返回 `abi::CANCELLED`。
6. **`cancel` 与 `close`**：`cancel` 会被宿主并发调用，必须无锁或短锁置位并唤醒阻塞中的工作线程；`close` 无论成功与否都必须消耗并释放会话句柄，且返回前等待工作线程彻底退出。

### 4. 在 `src/session.rs` 实现工作线程、CPU 帧租约与协作取消

参考 [`Source/Examples/shinki-emu-tilefix/src/session.rs`](../../Source/Examples/shinki-emu-tilefix/src/session.rs)：

- **独立引擎线程模型**：C ABI v3 没有宿主驱动的 `advance` 回调。核心在 `open` 时启动自己的工作线程维护 VM、时钟、渲染与音频，宿主线程的 `input()` / `control()` 仅将拥有型命令推入有界通道（例如 `sync_channel(32)`），`state()` / `frame()` 只读取已发布快照，不推进 VM。
- **不可变 CPU 帧租约**：工作线程每渲染完一帧，将其打包为不可变 `Arc<Vec<u8>>` 并递增 `generation`。宿主调用 `frame(previous)` 时：
  - 始终填写完整的 `FrameIdentity { session_epoch, output_epoch, generation }`（即使是 `FRAME_PENDING` 也必须带真实 `session_epoch` 与非零 `output_epoch`，否则宿主 `FrameSurface::validate_cpu` 会以 `STALE_CONTEXT` / `INVALID_ARGUMENT` 拒收）。
  - 若 `identity == previous`，返回 `FRAME_UNCHANGED` 且不创建租约。
  - 否则调用 `shinki_emu_sdk::native::lease_cpu(&published.pixels, &self.leases, |p| p.as_slice())` 创建零拷贝不可变租约；当在途未归还租约达到上限（3 个）时 `lease_cpu` 返回 `None`，核心返回 `CAPACITY` 或 `FRAME_PENDING` 而不覆盖仍在借出的缓冲。
- **协作式 `CancellationService`**：通过 `shinki_emu_sdk::native::ServiceContext` 同时检查本地 `cancelled` 标志与宿主的 `host_cancel.is_cancelled` 回调；`Session::cancel()` 置位后向命令通道发送 `Command::Wake` 立即打断 `recv_timeout`。

### 5. 按需实现可选 ABI 扩展

| 扩展 / 能力 | 协商方式 | 用途与实现要点 |
|---|---|---|
| **`SessionPauseV1`** | `extension("shinki.emu.session_pause", 1)` | 响应 Manager 菜单打开/移动端切后台的暂停与恢复；`tilefix` 已完整示范（须校验 `paused <= 1`）。 |
| **`GpuSceneServiceV1/V2/V3`** | 检查 `OpenRequest.header.size` 覆盖 `OpenRequestGpuV1` | 借用宿主 WGPU 设备提交 `SceneCommand`（通过 `shinki_emu_sdk::gpu_scene::SceneOutput`）；旧宿主或 headless 下自动回退至 CPU 帧租约。 |
| **`AsyncTextServiceV1`** | `capabilities` 声明 `CAP_TEXT_HOOK \| CAP_ASYNC_TEXT` + `OpenRequestTextV1` | 非阻塞实时翻译与 Luau 文本扩展接入，等待翻译期间动画与音频继续运行。 |
| **`PatchTransformV1`** | `extension("shinki.emu.patch_transform", 1)` | 为沙箱 Luau 补丁的 `ctx.transform(op, buf, args)` 提供引擎专用原生编解码转换；只收发字节与 JSON，不接触文件路径。 |
| **`ConfigPathsV1`** | `extension("shinki.emu.config_paths", 1)` | 为核心字符串路径配置项声明文件后缀筛选器，并在 owner 线程上对用户选择的文件执行只读校验。 |
| **`AndroidContextV1`** | `extension("shinki.emu.android_context", 1)` | 仅 Android 动态核心在 `initialize` 前接收 `JavaVM*` 与进程级 Application JNI 全局引用（绝非 `Activity` 或局部 `JNIEnv*`）。 |
| **`OpenRequestDirectoriesV1`** | 检查 `OpenRequest.header.size` 覆盖扩展头 | 仅 OpenHarmony 传入 Ability 的 `cacheDir`（临时解码文件）与 `filesDir`（持久化数据），核心须在 `open` 期间自行复制路径。 |

### 6. 构建、无窗口回放验收与本地打包导入

#### 步骤 1：编译动态核心

```sh
cargo build --locked --release -p shinki-emu-tilefix --features dynamic-plugin-export
```

产物位于 `target/release/shinki_emu_tilefix.dll`（Windows）、`libshinki_emu_tilefix.so`（Linux）或 `libshinki_emu_tilefix.dylib`（macOS）。

#### 步骤 2：使用 `shinki-emu-headless` 与 `replay.json` 做真实出帧与输入回放验证

先生成一份 12 字节的合法 `tilefix.dat` 夹具（魔数 `TILE` + 版本 `1` + 小端宽高 `64×64` + RGB 颜色），再使用 [`Source/Examples/shinki-emu-tilefix/replay.json`](../../Source/Examples/shinki-emu-tilefix/replay.json) 运行无窗口验收：

```json
[
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":1,"tick":1,"event":{"type":"checkpoint","id":"initial"}},
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":2,"tick":10,"event":{"type":"keyboard","physical_key":"Space","logical_key":" ","state":"pressed","repeat":false}},
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":3,"tick":11,"event":{"type":"keyboard","physical_key":"Space","logical_key":" ","state":"released","repeat":false}},
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":4,"tick":30,"event":{"type":"checkpoint","id":"after-space"}}
]
```

```sh
cargo run --locked -p shinki-emu-headless -- run \
  --core target/release/shinki_emu_tilefix.dll \
  --game-dir .work/tilefix-fixture \
  --script Source/Examples/shinki-emu-tilefix/replay.json \
  --frames 60 \
  --output .work/tilefix-run
```

运行成功后在 `.work/tilefix-run/` 下可核对 `initial.png`、`after-space.png`（空格按下后棋盘格颜色翻转）以及包含像素哈希的 `run.json`。

#### 步骤 3：打包为 v2 核心 ZIP 并在 Manager 中本地导入

桌面端和 Android 的标准 v2 核心 ZIP 结构如下（详见 [CoreKit 自描述核心包规范](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/blob/main/tools/core-ci/README.md#self-describing-core-packages)）：

```text
core.json                        # schema = "shinki.emu.core_package.v2"
source-commit.txt                # 40 位小写十六进制提交哈希（仅官方自研核心必需）
shinki_emu_<core>.dll            # 或 libshinki_emu_<core>.so / .dylib
Resources/                       # 可选：核心随包资源
licenses/<plugin_id>/...         # 完整许可证与第三方声明
```

一份最小 `core.json`（`shinki.emu.core_package.v2`）示例：

```json
{
  "schema": "shinki.emu.core_package.v2",
  "plugin_id": "community.example.mycore",
  "library": "shinki_emu_mycore.dll",
  "version": "0.1.0",
  "abi": "shinki.emu.native.c.v3",
  "runtime": {
    "display_name": "My Example Core",
    "target": "x86_64-pc-windows-msvc",
    "android_context": "optional",
    "implementations": [
      { "plugin_id": "community.example.mycore", "family_id": "fvp" }
    ]
  },
  "files": [
    { "path": "shinki_emu_mycore.dll", "sha256": "<64-hex>" },
    { "path": "licenses/community.example.mycore/LICENSE", "sha256": "<64-hex>" }
  ]
}
```

> [!IMPORTANT]
> 1. `runtime.implementations` 中的 `family_id` 必须存在于 Manager 的 [`build/engine-families.toml`](../../build/engine-families.toml) 中，否则 Manager 会以 `SHINKI_EMU_CORE_PACKAGE_UNKNOWN_FAMILY` 拒绝安装。如果为全新引擎家族开发核心，需先向 Manager 提交对应的家族登记与只读识别规则（见[架构指南 → 新增引擎家族识别器](architecture.md#步骤指南如何新增一个引擎家族识别器)）。
> 2. [`Source/Examples/shinki-emu-tilefix/core.toml`](../../Source/Examples/shinki-emu-tilefix/core.toml) 仅用于临时本地实验，**严禁**将 `shinki.example.tilefix` 注册进生产 `build/cores.toml` 或 Manager。

打开 Manager，进入**核心 → 本地导入 ZIP** 选中打包好的 ZIP，重启 Manager 后即可对真实游戏目录执行配置、诊断与启动验收。

---

## 路径 B：移植或适配现有开源引擎

如果目标引擎已有成熟的开源实现（如 `rfvp`、`siglus_rs`、`art3m1s-core`、`impacto`、`renpy`、`cmvs-rs`、`CrySirror` 等），优先遵循「最小侵入、清晰分层、尊重上游」的原则进行适配。

### 1. 独立适配器仓 vs 组织 Fork

- **优先独立适配器仓**：若上游提供稳定的公共库 API（Rust crate 或 C/C++ 库），优先新建独立仓库直接依赖上游指定提交，仅在适配器中编写 CoreKit 胶水、线程桥接与打包工作流。
- **确需 Fork 时的分支约定**：若上游仅提供可执行程序或需要修改渲染/音频/I/O 入口才能嵌入：
  - 将可回馈上游的通用修复保持在干净的 `main` / `master` 历史之上，**不要混入 CoreKit 胶水或 ShinkiEMU CI 配置**；
  - 将宿主适配与打包代码隔离在专用适配分支（常规命名为 `shinki` 或具体特性分支），并在 `MODIFICATIONS.md` 中如实记录不可避免的分叉原因；
  - 定期跟踪上游提交并排查可向上游提交 PR 的通用改动。

### 2. 跨仓库问题与改动归属表

依据仓库规范 [`.agents/skills/shinkiemu-upstream/SKILL.md`](../../.agents/skills/shinkiemu-upstream/SKILL.md)，不同层面的改动必须路由到正确的仓库，避免把混合改动塞进单个 PR：

| 改动类型 | 归属仓库 | 说明 |
|---|---|---|
| 通用引擎脚本解释、资源解包、渲染缺陷、原生存档修复 | **上游原项目** | 先用独立上游程序对照复现，确属上游缺陷则优先回馈上游；不可跳过上游讨论做破坏性重构。 |
| CoreKit 胶水、宿主音频/帧/暂停适配、跨平台依赖与 v2 打包 | **独立核心生产仓库** | 仓库地址见 [`build/core-producers.toml`](../../build/core-producers.toml)。 |
| C ABI v3 协议、扩展结构、`shinki_emu.h`、共享 SDK/构建器 | [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) | 修改 ABI 后需用 `cbindgen 0.29.2` 同步重新生成 `shinki_emu.h`。 |
| 84 家族只读识别、核心排序、Manager UI/滤镜/商店/补丁宿主 | **`ShinkiEMU`（本仓库）** | 不包含任何引擎核心运行时代码。 |
| 作品级配置预设、兼容性报告、Luau 补丁配方、核心发布索引 | [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) | 按发行指纹精确绑定，严禁把硬编码作品特判塞进通用引擎扫描逻辑。 |

### 3. 存档语义、许可证合规与署名要求

- **保持原生存档语义**：尽可能与上游原版引擎或 Windows 原版保持存档格式与目录兼容；严禁改写或破坏原版游戏资源文件。每部作品的专属数据须从原版文件探测，或由绑定发行版的元数据和 Luau 补丁提供，禁止按作品名或 EXE 名硬编码白名单。
- **许可与源码对应义务**：
  - 完整随包附带上游许可证、`THIRD_PARTY_NOTICES.md`、`MODIFICATIONS.md` 及所有内嵌字体/第三方原生库许可；
  - **GPL / AGPL / LGPL / MPL 合规**：GPL-3.0 自研核心随包提供 40 位 `source-commit.txt` 绑定公开源码提交；外部 Fork 通过 `core.json` 的 `identity` 精确标注上游仓库、引用、提交以及适配仓库提交；AGPL-3.0 核心（如 `ReMinori`）与 GPL-2.0 核心（如 `impacto`）严格保持独立包分发隔离，避免许可证冲突污染 Manager 或其他核心。
- **保留贡献者署名**：优先由贡献者本人向上游提交 PR；维护者代为转发可移植提交时，优先使用 `git cherry-pick -x`，保持原始 Git Author 与 Committer 区分，核对 Co-author 与上游 AI 政策，绝不伪造署名或 DCO 认证。

### 4. 单库多引擎支持（`shinki.emu.multi_core` v1）

若一个引擎项目同时支持多种视觉小说引擎家族（如 `CrySirror` 在单个动态库中提供 33 个逻辑引擎），无需拆成数十个独立动态库，只需：

1. 在 `CoreApi::extension` 中响应名称 `"shinki.emu.multi_core"`、版本 `1`，返回以下 C 表（布局定义见 [`Source/Manager/shinki-emu-core-host/src/family_loader.rs`](../../Source/Manager/shinki-emu-core-host/src/family_loader.rs)）：

```c
typedef struct MultiCoreV1 {
    uint32_t size;
    ShinkiStatus (*select_game)(ShinkiBytes game_path, const ShinkiCoreApi **out_api, ShinkiError *out_error);
    ShinkiStatus (*select_plugin)(ShinkiBytes plugin_id, const ShinkiCoreApi **out_api, ShinkiError *out_error);
} MultiCoreV1;
```

2. `select_plugin` 根据传入的逻辑 `plugin_id`（例如 `crysirror-qlie`）返回对应子引擎的常驻 `CoreApi` 表指针；`select_game` 供无指定逻辑 ID 的直接路径调用回退。
3. 在 `core.json` 的 `runtime.implementations` 中按 `plugin_id` 排序列出全部逻辑实现（每项包含 `plugin_id` 与 `family_id`）。外层包 `plugin_id` 仅代表这次安装单元，只有列入 `implementations` 的逻辑 ID 才会在 Manager 中可选。

---

## 三、官方清单登记与发布验收检查清单

社区核心完全可以直接通过本地 ZIP 或第三方核心源分发，**不需要**修改 Manager 仓库。只有在将核心纳入 Project-Shinkirou 官方构建矩阵或移动端签名装配流时，维护者才需要更新以下两份清单：

### 1. `build/cores.toml`（`shinki.emu.build_cores.v2`）

[`build/cores.toml`](../../build/cores.toml) 是官方核心目标覆盖与移动端打包策略的单一清单，主要字段说明如下：

```toml
[[cores]]
id = "rfvp"                              # 外层核心包 ID（区分大小写）
family_id = "fvp"                        # 对应 build/engine-families.toml 中的家族 ID
display_name = "RFVP"
family_name = "FVP"
license = "MPL-2.0"                      # SPDX 表达式
resources = []
licenses = []                            # 相对于 ShinkiEMU 仓库根的许可路径
adapter_licenses = ["LICENSE", "crates/shinki-emu-rfvp/MODIFICATIONS.md"] # 相对于核心仓根的许可路径
supported_targets = [                    # 独立核心 ZIP 支持的 Rust target 列表
  "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu",
  "aarch64-apple-darwin", "x86_64-apple-darwin",
  "aarch64-linux-android", "x86_64-linux-android"
]
ios_framework = true                     # 是否支持装配为签名 iOS Framework（可选 ios_resource_subdir）
# ohos_hap = { library = "libshinki_emu_core_musica.so", abis = ["arm64-v8a"] } # 可选：OHOS HAP 内置库声明
android_dynamic = { minimum_release = 4, requires_context = true } # Android 动态加载版本下限与 AndroidContextV1 需求

# 多引擎核心通过 logical_cores 声明全部逻辑子核心（如 CrySirror）：
# logical_cores = [{ id = "crysirror-qlie", family_id = "qlie", family_name = "QLIE" }, ...]

[cores.attribution]                      # 第三方适配 Fork 必填；自研核心省略
adapter_branch = "fix/sakura-font"       # 用于展示归属的适配分支名
release_sequence = 4                     # 官方发布序号
upstream_identity = { repo = "https://github.com/xmoezzz/rfvp", ref_kind = "tag", ref_name = "0.7.0", commit = "99435f22e94eaec27c0c1b9f22cc2a6b1910d7d1" }

[[cores.blocked]]                        # 所有未列入 supported_targets 的矩阵目标均须显式记录真实阻塞原因
target = "aarch64-unknown-linux-ohos"
reason = "..."
```

### 2. `build/core-producers.toml`

[`build/core-producers.toml`](../../build/core-producers.toml) 记录每个官方外部核心仓库的 URL 与经审查的发布提交（以及如 `kirikiroid2-web` / `krkr2` 所需的 Android 宿主桥接提交 `host_commit`）。它用于身份展示与移动端签名输入校验，**不会将核心加入 Manager 的 Cargo 依赖图**。

### 3. 核心发布验收检查清单

编译通过或目录识别成功**不等于**达到发布标准。在发布核心版本或提交官方核心索引 PR 前，须对每个声明支持的目标平台逐项核对：

- [ ] **零探测与延迟激活**：启动 Manager、打开核心列表并扫描游戏库时，目标核心动态库**未被加载**（可通过调试器模块列表或诊断日志确认）。
- [ ] **真实作品启动与连续出帧**：通过实际交付的 v2 核心 ZIP（经 Manager 导入，而非仅靠 `cargo test`）打开至少一部合法持有的真实游戏，验证画面正常渲染、中文/日文字体清晰可读，且通过 `shinki-emu-headless` 或实机截帧留证。
- [ ] **原生音频与同步**：在真实音频设备上确认 BGM、语音与音效正常播放、无爆音或卡死，媒体时钟推进稳定（`nullaudiodevice` 仅限无窗口自动化逻辑回归，不能替代真实音频验收）。
- [ ] **暂停、恢复与生命周期**：验证打开 Manager 悬浮菜单、窗口失焦/最小化以及移动端切后台再返回后，画面与音频正确暂停并无缝恢复。
- [ ] **原生存档与读档持久化**：完成真实存档、退出游戏、重新进入并读档，确认进度、立绘、BGM 与全局既读状态准确恢复，且原版游戏资源文件未被改写。
- [ ] **同进程关闭与重开**：在不退出 Manager 进程的前提下，关闭游戏后再次打开同一作品（以及切换打开另一部作品），确认无二次加载冲突、线程泄漏、全局状态残留或崩溃。
- [ ] **协议合规与制品校验**：确认 `core.json` 通过 Manager 安装与校验、`licenses/` 与 `MODIFICATIONS.md` 齐全、自研核心含精确 40 位 `source-commit.txt`、外部 Fork 提交已在对应公开仓库可访问，且未受支持的目标已在 `[[cores.blocked]]` 中如实写明原因。
