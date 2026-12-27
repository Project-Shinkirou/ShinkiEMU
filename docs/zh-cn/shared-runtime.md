---
title: 新核心共享运行时选型与接入
description: 在独立生产者仓库复用 CoreKit、RoukakuEngine 的现有功能，减少每个核心的宿主适配代码。
---

# 新核心如何使用共享运行时

第一次接入，先运行 CoreKit 仓库内的 `Source/SDK/shinki-emu-sdk/examples/shared_core.rs` 示例。它在内存中创建一个像素的纹理，检查首帧上传一次、次帧复用，并编译纹理准备与异步文本回调示例。运行它不需要游戏文件、窗口或 GPU 设备。

在 CoreKit 仓库根目录执行

```powershell
cargo +stable run --locked -p shinki-emu-sdk --no-default-features --features runtime,image,gpu-render,resources --example shared_core
```

这个示例只演示运行时复用。独立核心还需要描述符、ABI 入口和生产者自己的构建清单。使用与目标 Manager 匹配的 CoreKit 修订。不同 ABI 版本的动态库不能互换。先核对所用修订是否包含下面的接口。

## 1. 决定代码归属

| 需求 | 首选位置 | 核心保留的内容 |
|---|---|---|
| 会话取消、CPU 帧租约、宿主窗口与异步文本 | CoreKit SDK 的 native 和 runtime | VM 等待点、暂停后允许执行的操作、翻译失败策略 |
| 逻辑分辨率、纹理驻留和可选放大 | CoreKit 的 StageCanvas、SceneTextureResidency、SceneOutput | 绘制顺序、临时资源判定、裁剪与图层语义 |
| 内存缓存、通用图片解码、持久缓存 | ResourceCache、TextureCache、PlaintextCache | 资源键、来源版本、解码器、预算与持久化许可 |
| AFS、PSP 目录、只读程序数据、虚拟按键 | shinki-emu-formats，可通过 SDK 的 afs、psp 启用 | 游戏识别、地址表、按键语义 |
| 工作线程、Kira 通道、桌面 FFmpeg 管道 | shinki-emu-playback | 线程调度、通道号、淡出和解码回退 |
| 设备音频、解码任务、PCM 队列 | SDK 的 device-audio、video | 选择脚本时钟、跳过条件、重复帧规则 |
| 字形、图像、媒体和数学运算 | RoukakuEngine 的 roukaku-text、roukaku-media、roukaku-media-core、roukaku-legacy-media | 原引擎编码、取整模式选择、特效编号 |
| 游戏识别元数据、安装及宿主管理 | shinki-metadata 和 Manager | 生产者声明支持范围并生成自己的包 |

判断边界时，先看移除游戏名、资源编号和脚本指令后是否仍有可测试的输入输出。依赖宿主服务的部分放在 CoreKit。单独读取字节、图片或时间戳就能计算的部分放在 Roukaku。兼容行为由引擎选择，保留旧模式并为新增模式写对照用例。

## 在新核心中接入

1. 按[核心开发指南](core-development.md)选择生产者仓库和 ABI。按 [CoreKit v4 构建与迁移指南](corekit-v4.md)核对 ABI 布局。CoreKit 与生产者必须解析到同一套 Roukaku 类型。
2. 打开 [CoreKit 共享运行时指南](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/blob/de186c4dc8a4c6b5da31b986d3fd4b2b01783e7f/docs/shared-runtime.zh-CN.md)。那里维护 Cargo 配置、完整 API 示例、所有权与测试步骤。运行本页开头的示例，确认当前修订具备这些接口。
3. 按需开启 SDK 的 `resources`、`runtime`、`image`、`gpu-render`。宿主异步文本与原生命令循环只需 runtime。不要为了复用 CPU 缓存引入 GPU。
4. 先实现游戏识别、资源表、脚本推进和输入语义。其余能力按下表复用。完成后用[无界面测试指南](headless.md)验证实际产物。

| 场景 | 公共入口 | 首批接入示例 |
|---|---|---|
| 缓存带原点、调色板或其他元数据的图片 | ResourceCache::new、get、insert | ADV32 graphics.rs |
| 普通 RGBA 图片缓存 | TextureCache::new、decode、insert | SDK TextureCache 复用资源预算 |
| 不可变精灵上传与可选放大 | SceneOutput::prepare_sprites | Musica scene.rs、ADV32 render.rs |
| 带自定义临时纹理排除策略的图集 | register_scaled_assets | Lucifen graphics/presentation/gpu.rs |
| 异步文本服务 | AsyncTextClient::submit、poll、cancel | Musica native/text.rs、Lucifen host/translation.rs |
| 原生输入与定时推进 | CommandPump::next_tick、reset_clock | CMVS、Musica native/worker.rs、ADV32 native.rs |

## D3D12 纹理互操作与 Kira 空音频

Windows Manager 在使用 D3D12 时提供可选的 GPU Interop v1 和帧身份服务。核心可直接绘制到宿主纹理，或提交核心自有纹理供宿主在 GPU 上复制。协商失败时保留 CPU 出帧路径。输入应引用实际显示帧的输出周期和代数。共享最终画面不代表支持分层场景、内部渲染分辨率调整或逐素材放大。

RFVP 和 Sena 的原生适配器使用 CoreKit 的 Kira 输出后端。隔离测试须显式指定 `--audio-device nullaudiodevice`。后端以 48 kHz 双声道驱动混音器，每次拉取 480 帧。可通过退出日志中的 `frames` 和 `nonzero_samples` 检查混音进度。此测试无法验证实际设备播放。

## GPU 显示帧关联与逐条 Sprite 采样

Manager 在支持 GPU Scene 时提供两项独立可选的 v1 服务。旧核心继续用原来的提交接口。Rust 生产者需统一 Roukaku 依赖修订，并在穷举匹配中处理新增的 `SceneCommand::SampledSprite`。详见 [SDK 示例](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/blob/de186c4dc8a4c6b5da31b986d3fd4b2b01783e7f/docs/shared-runtime.zh-CN.md#按显示帧处理输入与图集采样)。

| 服务名 | 用法 |
|---|---|
| `shinki.emu.presentation_feedback` | 通过 `SceneOutput::hosted_target()` 获取客户端。用 `latest_displayed()` 查询当前交互画面，用 `resolve_displayed(input.displayed)` 解析点击发生时的画面。 |
| `shinki.emu.sprite_sampling` | 用 `supports_sprite_sampling()` 检查支持情况。UI 可选择 `Nearest`，背景可选择 `Linear`。图集建议启用 `clamp_to_source`，将插值后的 UV 限制在源矩形内的物理像素中心范围。 |

例如，先后提交 101、105、109，宿主只采用 101 和 109。点击发生于 101 时，使用事件的完整帧身份查询，返回的仍是 101。用会话、目标和序号查找当时的命中区域，再核对当前读档代次。没有匹配记录时忽略该点击，不能用最新提交代替。

反馈以渲染器更新交互画面为准，不等待 GPU，也不承诺物理屏幕已完成扫描。Manager 保留最近 256 条已采用记录，普通场景与原生光栅帧共享顺序。未采用或记录已被淘汰时返回 `PENDING`，会话过期时返回 `STALE_CONTEXT`。旧宿主缺少服务时仍可提交普通 Sprite。

## 读档、回滚与音频跳转

原生 ABI v4 的核心继续通过 `CoreApi.extension` 声明 `shinki.emu.audio_output` 版本 1。宿主在 `OpenRequest.services` 中提供 V1 混音输出，并可额外提供 `shinki.emu.audio_output.control` 版本 2。两个服务都在打开时复制，关闭前停止并回收所有调用线程。已使用宿主音频的核心无需再打开 WASAPI 等设备。

Rust 核心启用 SDK 的 `runtime`，打开时用 `HostAudioSink::from_request` 获取输出。C/C++ 核心按名称和版本查找 `ShinkiEmuAudioOutputV2`，校验表长度、对齐、头部、上下文和回调后复制。见 [CoreKit 接入示例](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/blob/3334b27d79aa8f87e2b0ce8814b48c5d5c998038/host-audio.md)。

1. 暂停旧剧情的提交，令旧解码任务失效，并清空核心侧混音队列。保留单一写入线程。
2. 控制线程调用 `sink.discard_pending()?`，或调用 `control.discard_pending(control.context)`。不要持有写入线程退出所需的锁。阻塞中的旧写入可能返回 `CANCELLED`，SDK 对应 `Ok(None)`。不要重试这批 PCM。
3. 清空成功并确认旧任务停止后，重新建立媒体时钟基准，通过原 V1 输出提交新剧情的音频。硬件已经接收的缓冲可能产生短暂尾音。
4. 旧宿主缺少控制表时，SDK 返回 `Ok(false)`，队列保持不变。允许队尾自然播完或延后切换。`flush` 用于正常排空，`cancel` 只用于终止输出。

用 `progress_v2()` 读取同一快照中的累计计数。每次成功清空，`generation` 增加 1。待播放帧数等于 `accepted_frames - played_frames - discarded_frames`，以 48 kHz 源帧为单位。不要把丢弃帧算入剧情播放时间。

## 验收时保留的行为

- 纹理首次上传、跨帧复用、裁剪、释放和宿主拒绝后的原始上传路径。
- 文本等待期间不重复提交，过期结果不进入下一场景，确认或取消请求只发生一次。
- 暂停不推进游戏时钟，队列断开能正常关闭，已发出的帧租约在宿主归还前有效。
- 检查实际游戏首帧、选择与文本推进、音视频进度、存档隔离以及各声明目标的构建。未验证项单独注明。

## 轻量适配器

新接入的 Rust 适配器可以只引用 shinki-emu-abi。在包含生产者辅助函数的 CoreKit 修订中运行下面的示例，检查同一帧重复查询、生产者释放后宿主保活和最终归还。

```powershell
cargo +stable run --locked -p shinki-emu-abi --example cpu_snapshot
```

- 由生产者管理回读槽时，使用 CpuLease::share 保持已有的不可变 Arc。多个消费者可以借用同一帧。
- 用独立计数器限制三份并发借出时，使用 lease_cpu。FrameSurface::snapshot 会在没有新画面或借出已满时避免产生无效租约。
- C++ 适配器可使用 CoreKit 的 Source/SDK/include/shinki_cpu_pool.hpp 管理不可变槽，或用 ABI include 目录中的 shinki_cpu_bytes.hpp 复制带行距的像素。原生层仍负责上锁、选择读回时机及处理错误。
- 有界缓存、同目录存档替换、字体绑定和批次预读分别启用 resources、storage、text 和 video。构建时同时核对真实产物启用的功能。脚本时钟、资源映射、存档格式与游戏专属策略留在核心。

本文示例使用 [CoreKit de186c4d](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/commit/de186c4dc8a4c6b5da31b986d3fd4b2b01783e7f) 和 [RoukakuEngine 0ab1e4b5](https://github.com/Project-Shinkirou/RoukakuEngine/commit/0ab1e4b5dbee880bc13bc37de6c20844b2688534)。独立生产者可按需引入下列不暴露其他 Roukaku 类型的媒体工具包。

```toml
[dependencies]
roukaku-legacy-media = { git = "https://github.com/Project-Shinkirou/RoukakuEngine", rev = "0ab1e4b5dbee880bc13bc37de6c20844b2688534" }
```

在干净的同级目录 CoreKit、RoukakuEngine 与生产者仓库中验证每个变更。记录源修订及本地补丁，避免引用未发布接口。跨目标编译、设备实测和发行验收分别记录。
