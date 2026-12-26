---
title: 故障排查与常见问题
description: 涵盖游戏识别、核心安装、缺字乱码、画质滤镜、AI 翻译、移动端权限、Linux 运行库、商店下载与日志脱敏的完整排错指南。
---

# 故障排查与常见问题

遇到扫不出游戏、启动失败、乱码缺字、黑屏、下载异常或存档问题时，请按以下分类快速定位；也可以同时查阅官网[常见问题（FAQ）](https://project-shinkirou.github.io/zh-cn/shinkiemu/faq/)。

---

## 一、扫描与识别不到游戏

### 添加文件夹后，我的游戏没有出现在游戏库里

请逐项排查以下 5 个常见原因：

1. **游戏还是压缩包或安装包**：ShinkiEMU 只识别已经解压/安装好的游戏运行目录，不识别 `.zip`/`.rar`/`.7z` 或未运行的 `setup.exe` 安装程序。请先在电脑上完成安装或解压。
2. **嵌套层数超过扫描深度**：默认扫描深度为 **5 层**。如果目录嵌套很深，进入**设置 → 库目录**将扫描深度调高（最高支持 `16` 层）后重新刷新。
3. **之前不小心移除了这部作品**：被移除的作品会进入忽略列表。打开**设置 → 库目录 → 已移除的作品**检查，点击**恢复**即可找回。
4. **存在部分扫描警告**：刷新后注意界面顶部或**设置 → 库目录**中的提示，确认是否有目录因权限不足、坏链接或超深度被跳过。
5. **引擎尚未支持识别，或数据位于子目录**：某些发行版（如 Key 社 SiglusEngine 作品）外层是 `Start.exe`，真正的引擎数据在 `StartData/GameData/` 下。如果确认属于尚未覆盖的引擎，欢迎通过[游戏许愿表单](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml)反馈。

### 识别出了引擎，但点启动提示“缺少核心”

“识别到引擎家族”和“已安装可运行的核心”是两回事：

- Manager 的家族表收录了 100 个引擎家族。请在[核心页](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)按平台确认是否有可安装的包，再查看具体作品的兼容性记录。
- 点击详情页的**前往核心**，安装该引擎对应的核心并按提示重启 Manager。
- 如果是 **NScripter / ONScripter** 作品，目前可通过 `CrySirror` 包内的 `crysirror-onscripter` 逻辑子核心尝试运行。
- 如果该引擎尚无对应核心，可以在[兼容性列表](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)查看进展，或在 [GitHub Issues](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml) 许愿。

---

## 二、游戏内画面、文字、声音与操控问题

### 游戏文字变成方块（`□□□`）、缺字或乱码

1. **压缩包解压乱码**：如果文件名本身就是乱码，请回到电脑端用 7-Zip / Bandizip 选择 `Shift-JIS (932)` 重新解压后再导入。
2. **核心字体或编码设置**：在**游戏设置 → 模拟器与渲染**中检查该核心的编码与字体项：
   - 例如 `cmvs-rs` 可显式切换 `encoding`（`shift-jis` / `gbk` / `utf-8`）与 `font`；
   - `shinki.emu.adv32` 可通过 `font_file` 指定游戏目录中的汉化字体；
   - `CrySirror` QLIE 汉化版可设置 `font_locale = zh-Hans`，Silvana 汉化启动器导入需开启 `mixed_resource_names = true`；
   - `rfvp` 与 `siglus_rs` 均提供字体配置与 CJK 回退字体。
3. **日文版打过民间汉化补丁**：部分旧式 Windows DLL Hook / 机器码修改启动器无法直接在原生核心里运行，请优先查找对应的[在线 Luau 补丁](https://project-shinkirou.github.io/zh-cn/shinkiemu/patches/)，或改用未修改 EXE 的原版文件配合实时翻译游玩。

### 电脑上按 `Esc` 没弹出 ShinkiEMU 菜单 / 不知道怎么退出或暂停

这是正常设计：在桌面端游玩时，`Esc`、`F1–F12`、`Ctrl`、`Enter`、`Space` 等所有按键都会直接发给游戏引擎（`Esc` 呼出游戏自带的系统菜单）。

- **呼出 ShinkiEMU 菜单**：移动鼠标点击窗口**右上角浮现的圆形菜单按钮**；使用手柄时按未绑定的 **`R3`**；在手机上点击右上角半透明按钮或按系统**返回键**。
- 点击窗口右上角 `×` 也会安全弹出退出确认，不会直接强退丢档。

### 游戏启动黑屏、OP 影片无画面或无声

- **Linux 上 RFVP 播放原生影片失败**：确认已安装 GStreamer 1.x 及解码插件（见下方 [Linux 桌面运行库](#linux-桌面运行库与-appimage)）。
- **部分核心需要额外配置**：例如 `impacto` 必须在游戏设置中选择匹配的 `profile`（如 `cc-steam`、`sg-pc`、`sg0-pc`）；`shinki.emu.musica` 的加密 PAZ 归档需要用户自备有效的私有 `key.toml`；`shinki.emu.adv32` 或 `CrySirror` QLIE 跳过实体光盘验证需显式开启 `skip_disc_check`。
- 先到[兼容性列表](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)核对同作品同发行版的已知限制。

### 切换图形后端或启用滤镜后崩溃 / 黑屏

- **自动启动看门狗**：如果你在**设置 → 系统**手动改了图形后端导致启动闪退，**直接再打开一次 Manager** 即可——看门狗检测到上次未能渲染出第一帧，会自动恢复为 `自动` 后端。
- **手动强制覆盖**：也可以通过环境变量临时指定，例如 Linux 试 `WGPU_BACKEND=gl`，Windows 试 `WGPU_BACKEND=vulkan`，OpenHarmony 试 `SHINKI_EMU_OHOS_SOFTWARE=1`。
- **滤镜问题回退**：在**滤镜**页点击**恢复上次生效的滤镜链**，或切换为**原画**排除单个滤镜的兼容性问题。
- **Real-ESRGAN 滤镜无法生效**：`realesr-animevideov3` 需要用户自行转换官方 `.pth` 权重并将 `.shinki-srvgg` 文件放到 `<数据目录>/effects/models/`（详见[用户指南 → 画质滤镜](user-guide.md#八画质滤镜超分与图形设置)）。
- **自定义 HLSL（Magpie v4）滤镜不可用**：检查是否缺少 DXC（`dxcompiler`），可通过 `SHINKI_EMU_DXC_PATH` 指定路径；OpenHarmony 不支持 HLSL DXC 编译，请改用内置纯 WGSL 滤镜。

---

## 三、AI 实时翻译常见问题

1. **开了总开关但游戏里没有翻译**：
   - 先在**核心**页检查当前游戏使用的核心是否具备「文本替换」或「异步文本替换」能力（目前并非所有核心都实现了文本 Hook ABI）。
   - 确认**设置 → 实时翻译**顶部的总开关已开启，且至少有一个服务处于「使用中」并已通过**测试连接**。
2. **连接测试报协议或地址错误**：
   - 远程服务器地址必须以 **`https://`** 开头；明文 `http://` 仅允许 `localhost`、`127.0.0.1`、`[::1]`。
   - 使用 **Ollama** 或 **LM Studio** 时，界面仍要求填写非空 API Key，随便填 `local` 或 `ollama` 即可，并确认本机服务端口已启动（Ollama 默认 `11434`，LM Studio 默认 `1234`）。
3. **游戏运行中改不了翻译配置**：为保证会话线程安全，游戏运行期间会锁定翻译设置编辑，关闭当前游戏即可修改。

---

## 四、平台专属排查

### Linux 桌面运行库与 AppImage

Linux x86_64 发行包为 **AppImage**，下载后先赋予执行权限：

```sh
chmod +x ShinkiEMU-Manager-*-linux-x86_64.AppImage
./ShinkiEMU-Manager-*-linux-x86_64.AppImage
```

- 如果系统未安装 FUSE（常见于容器或精简发行版），使用 `APPIMAGE_EXTRACT_AND_RUN=1 ./ShinkiEMU-Manager-*.AppImage` 启动。
- Linux 发行包复用系统的图形、音频与 WebView 运行库。在 Ubuntu 24.04 / Debian 系桌面运行前，建议安装以下运行包：

```sh
# Manager 图形界面与商店网页登录（WebKitGTK 4.1 + GTK 3）
sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0t64 libfontconfig1 libasound2t64

# 常用核心运行库（OpenGL / X11 / Pango / OpenMP / DRM）
sudo apt-get install -y libgl1 libglx0 libopengl0 libx11-6 libgomp1 libdrm2 libpangocairo-1.0-0 libpangoft2-1.0-0

# 使用 RFVP 核心播放原生影片时需要 GStreamer 1.x 及解码插件
sudo apt-get install -y libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 libglib2.0-0t64 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav
```

其他发行版请安装等价包（未切换到 `t64` 的旧 Debian/Ubuntu 用 `libglib2.0-0`、`libgtk-3-0`、`libasound2`），并确保处于带 GPU 驱动的 X11 或 Wayland 会话。每个核心包内的 `build.json`（`system_dependencies`）均列出了该核心所需的确切系统 SONAME。

### Android 常见问题

- **卡片上显示“划掉的文件夹”图标**：核心无法仅通过 SAF 权限直接读取该目录。Android 11+ 请在**设置 → 库目录 → 允许访问共享存储**授予所有文件访问权限。
- **安装离线核心 ZIP 报错**：确认 ZIP 的架构与设备一致（真机大多为 `aarch64-linux-android` / `arm64-v8a`，x86 模拟器为 `x86_64-linux-android`），且为 v2 格式核心包。
- **安装了核心但仍提示未安装**：Android 安装、更新或卸载核心后需要**彻底关闭并重启 Manager**。
- **Android 模拟器界面卡在首帧**：在模拟器使用软件渲染（SwiftShader）时，Slint 1.18.1 会出现仅渲染首帧、后续点击不刷新的现象。请启用硬件加速（`-gpu host`）或改用真机。
- **无法覆盖安装新版 APK**：若设备装有早期旧密钥测试包，请先备份数据后卸载旧版再安装正式签名 APK。

### macOS / iOS / OpenHarmony 常见问题

- **macOS 提示“无法验证开发者”或已损坏**：官方 Universal DMG 采用 ad hoc 签名、未做 Apple 公证。在「系统设置 → 隐私与安全性」点击仍要打开，或在确认文件来自官方 GitHub Releases 后执行 `xattr -dr com.apple.quarantine /Applications/ShinkiEMU.app`。
- **iOS 找不到可安装的核心**：官方发行页提供的是 **0 核心基础 IPA**，请按[移动端指南 → iOS 装配](mobile-guide.md#三ios-装配与侧载指南ios-16)先用云端工作流或 `shinki-pack` 装配核心并重签侧载。
- **OpenHarmony 画面异常或无法启动硬件渲染**：在**设置 → 系统**切换为 `软件渲染`，或设置 `SHINKI_EMU_OHOS_SOFTWARE=1`。

---

## 五、商店下载常见问题

### Windows / Linux 无法打开 DLsite 或 DMM 登录页

- **Windows**：需要 Microsoft Edge WebView2 运行时（Windows 11 默认自带，Windows 10 请安装官方 Evergreen WebView2 Runtime）。
- **Linux**：确认已安装 `libwebkit2gtk-4.1-0`（连带 GTK 3）。

### 下载完成后提示需要手动解压或运行安装程序

界面显示 **Downloaded archives need manual extraction or installer run** 时，说明商店分发的是 `.rar`、分卷压缩包或官方自解压安装程序。ShinkiEMU 不会自动执行下载的可执行文件：请点击**打开下载目录**自行解压或安装，再将最终可运行的游戏目录添加到游戏库。

### 更新状态显示 “Update status unavailable”

当商店接口未提供可靠的本地构建标识（例如当前 DLsite 接口）或网络暂时不可用时，Manager 会正常显示此状态。Steam 作品可刷新游戏库重新查询。

### 协助排查 DLsite 作品无法解析下载计划

若某部已购 DLsite PC 作品无法解析下载计划，可在已登录的浏览器中复现并导出含响应正文的 HAR：记录从 `https://play.dlsite.com/api/v3/download?workno=<作品编号>` 起至重定向及 `/home/download`、`/home/serial` 或分卷列表请求结束的链路。**分享前务必彻底删除 `Cookie`、`Set-Cookie`、序列号与签名 URL Token，切勿公开上传原始 HAR 文件。**

---

## 六、补丁与存档排查

### 补丁提示“需要更新核心”或“缺少所需能力”

部分原生转换配方需要特定核心能力（例如新 Musica 原生补丁要求能力位 `256` / `512`，RFVP 原生脚本补丁要求 `64 | 128`）：

1. 打开**核心**页刷新目录并更新对应核心；
2. 如有运行中的游戏先关闭，按提示重启 Manager；
3. 回到作品详情点击**加载配置**或重新应用补丁。

### 存档互通与早期 beta 数据

- **原版存档互通**：例如 `shinki.emu.musica` 可将 Windows 原版 `Documents\minori\<title>\` 下的兼容文件复制到 `<game>/.shinki/musica/minori/<title>/`（反向亦然）。操作前务必先关闭游戏。
- **早期 beta 的 `.asav` 文件**：Musica 早期测试版的 `.asav`（`AMUSSV06` 及更早）与当前原版兼容存档不兼容。ShinkiEMU 不会改动旧目录中的文件，请自行备份并新建存档。
- **旧版 `Manager 0.1.0-beta.7` Windows 版本号**：已知历史问题，官方 `beta.7` Windows 二进制内部自报 `0.1.0-beta.6`，自 `0.1.0-beta.8` 起已修复。

---

## 七、安全收集日志与求助渠道

1. **查看与导出脱敏日志**：
   - 桌面端：进入**设置 → 关于 → 查看日志**复制出错前后的关键几行，或通过**打开日志目录**查看 `diagnostics/shinkiemu.jsonl`（默认信息级别可在**设置 → 系统 → 诊断**动态调为 `debug`）。
   - Android：进入**设置 → 关于 → 分享诊断日志**，导出系统自动脱敏的诊断摘要。
   - **公开粘贴前务必删除**个人用户名路径、密钥、游戏文本与账号信息，切勿整份上传原始日志。
2. **提问与反馈**：
   - 使用提问、配置分享与讨论 → [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)
   - 可复现的软件缺陷 → [Bug 报告表单](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=bug.yml)
   - 外部引擎自身脚本或渲染问题 → 参考[各核心文档](index.md#引擎核心参考)中的上游仓库链接（也可参阅[玩家社区参与指南](community-guide.md)）。
