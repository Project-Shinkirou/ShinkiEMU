---
title: 快速上手
description: 面向视觉小说 / Galgame 玩家的 3 分钟入门指南：下载 ShinkiEMU、导入游戏、安装核心并开始游玩。
---

# 快速上手

这份指南面向初次接触 ShinkiEMU 的视觉小说（Visual Novel / Galgame）玩家，带你从零开始完成安装、添加作品、安装核心并启动第一部游戏。

在桌面版 Chrome 或 Edge 打开 [Web Manager](https://project-shinkirou.github.io/shinkiemu/manager/stable/)，进入「核心」安装匹配的 Web 核心，再到「游戏库」选择游戏文件夹。网页版不预装核心，不能直接加载桌面版动态库。

> [!IMPORTANT]
> **免费开源声明**：ShinkiEMU 是完全免费的开源软件，请仅从[官方门户](https://project-shinkirou.github.io/zh-cn/shinkiemu/#download)或 [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) 下载。如果你曾为此软件付费，请向卖家申请退款并举报倒卖行为。

## 开始前先了解 4 件事

1. **ShinkiEMU 不自带游戏**：你需要先拥有合法取得的 PC 版游戏文件夹（来自 Steam、DLsite、实体光盘或官方数字安装包）。
2. **不需要改系统区或装转区软件**：原版日文 Galgame 在 Windows 上常需要 Locale Emulator（LE）或切换日文区域，但 ShinkiEMU 的原生引擎核心直接解析 Shift-JIS（CP932）等字符编码，**无需修改系统语言或使用转区工具**。
3. **不用自己猜引擎**：ShinkiEMU 内置 **100 个视觉小说引擎家族**的自动识别规则。把游戏目录添加进来，Manager 会自动告诉你它属于哪个引擎、该装哪个核心。
4. **“识别到引擎”不等于“保证完整通关”**：部分作品因脚本扩展、加密或影片格式差异，实际游玩状态各不相同。启动前可以先查阅[兼容性列表](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。

## 第一步：按平台下载并安装 Manager

从[官方下载页](https://project-shinkirou.github.io/zh-cn/shinkiemu/#download)或 [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) 下载适合你设备的版本：

| 平台 | 下载产物与启动方式 | 引擎核心安装方式 |
|---|---|---|
| **Windows x64** | 下载 `*-windows-x86_64.zip`，完整解压到可写目录（勿单独拷出 exe），运行 `shinki-emu-manager.exe` | 在应用内「核心」页按需安装 |
| **Linux x64** | 下载 `*-linux-x86_64.AppImage`，赋予执行权限（`chmod +x`）后运行；先确保已装[系统运行库](troubleshooting.md#linux-桌面运行库与-appimage) | 在应用内「核心」页按需安装 |
| **macOS（Apple Silicon / Intel）** | 下载 `*-macos-universal.dmg`，打开并将 `ShinkiEMU.app` 拖入「应用程序」文件夹（ad hoc 签名，未公证，首次打开可能需在系统设置中放行） | 在应用内「核心」页按需安装 |
| **Android（9+ / API 28+）** | 下载通用正式签名 APK（`*-android-universal.apk`，同时兼容 `arm64-v8a` 与 `x86_64`）并安装 | 在应用内「核心」页在线安装，或导入匹配 ABI 的核心 ZIP |
| **iOS（16+）** | 发行页提供 **0 核心基础 IPA**（`*-ios-aarch64-device-sideload.ipa`）；需先用 `assemble-mobile` 工作流或 `shinki-pack` 装配所需核心，再用个人签名身份重签侧载 | 装配进 IPA 后随应用加载（详见[移动端指南](mobile-guide.md#三ios-装配与侧载指南ios-16)） |
| **OpenHarmony** | 发行页提供 **0 核心测试签名 HAP**（`*-ohos-aarch64-debug-test-signed.hap`）；可通过 `assemble-mobile` 或 `shinki-pack` 装配已支持的 OHOS 核心 | 装配进 HAP 后随应用加载（详见[移动端指南](mobile-guide.md#四openharmony--harmonyos-指南)） |

> [!TIP]
> 手机和平板玩家（Android / iOS / OpenHarmony）建议同时阅读专门的[移动端游玩与装配指南](mobile-guide.md)，了解如何把 PC 游戏传到手机、处理压缩包日文乱码与存储权限。

## 第二步：完成首次启动引导

首次启动 Manager 会进入一个简短的两步引导（随时可点击「跳过」，之后也能在**设置 → 关于 → 重新运行首次设置**重新打开）：

1. **添加游戏目录**：选择你存放 PC 视觉小说的文件夹。
   - **Android 11+ 用户**：这里会看到「允许访问所有文件」入口。部分原生引擎核心需要直接访问文件路径，建议授权（也可以跳过，后续在**设置 → 库目录**再开启）。
2. **选择外观**：选择主题（跟随系统 / 浅色 / 深色）与封面大小（大 / 中 / 小）。

说明：
- **界面语言**默认跟随操作系统自动切换（支持简体中文、英文、日文），可随时在**设置 → 系统 → 界面语言**手动更改。
- **作品资料、核心目录与更新检查**默认联网工作：简体中文界面默认优先使用 **NextMoe**，英文与日文界面默认优先使用 **VNDB**，均可在**设置 → 联网与资料**切换。

## 第三步：把游戏放进游戏库

你可以通过以下任意一种方式添加已合法取得的游戏：

1. **添加本地游戏文件夹（最常用）**
   - 点击游戏库顶栏的**添加文件夹**，选中存放单个或多个游戏的目录（默认向下扫描 5 层，可在**设置 → 库目录**调整扫描深度 `0–16`）。
   - Manager 只在原位置读取，**不会复制或修改你的游戏文件与原版存档**。
   - 如果游戏是安装包（`setup.exe`）或压缩包（`.zip`/`.rar`/`.7z`），请先在电脑上完成安装或解压，再把最终包含游戏数据的目录加入 Manager。
2. **直接登录正版商店下载**
   - 点击游戏库顶栏的**下载**，登录 **Steam**（支持扫码、账号密码 + 令牌或导入桌面客户端登录）或 **DLsite**（内置网页登录），直接下载你已拥有的 PC 版游戏。
3. **直接读取游戏光盘（桌面端）**
   - Windows、macOS、Linux 用户可点击顶栏的**打开光驱**直接扫描并启动已挂载的实体游戏数据光盘（只读，不复制文件）。

## 第四步：安装对应的原生引擎核心

1. 如果某部作品在游戏库中显示缺少核心，点击进入作品详情页，直接点**前往核心**；或者点击左侧/底部导航栏的**核心**标签。
2. 找到该引擎对应的核心（例如 FVP 对应 `rfvp`，SiglusEngine 对应 `siglus_rs`，KiriKiri 对应 `kirikiroid2-web` / `krkr2`，多引擎合集核心为 `CrySirror`），点击**安装**。
3. Manager 会自动从官方目录下载核心包并校验 SHA-256。如果桌面端或 Android 提示**需要重启 Manager** 让新安装的核心生效，按提示重启一次即可。

> [!NOTE]
> 同一个引擎家族可能存在多个独立核心（例如 Musica 家族有自研 `shinki.emu.musica` 与外部核心 `ReMinori`，CMVS 家族有 `shinki.emu.cmvs` 与 `cmvs-rs`，KiriKiri 家族有 `kirikiroid2-web` 与 `krkr2`）。如果某个核心运行不理想，可以在作品详情页切换另一款核心尝试。

## 第五步：启动游玩与游戏内菜单

回到**游戏库**，点击作品卡片，确认引擎与核心无误后点击**开始游戏**！

进入游戏后，请先记住如何呼出 **ShinkiEMU 游戏内菜单**（可用于调整画质滤镜、开启性能叠加、全屏或安全退出）：

- **电脑端**：游戏运行期间，`Esc`、`Ctrl`、`Enter`、`Space`、方向键与 `F1–F12` 都会**直接发给游戏本身**（所以按 `Esc` 打开的是游戏自己的系统菜单）。要打开 ShinkiEMU 的叠加菜单，**移动鼠标点击右上角浮现的圆形菜单按钮**（3 秒无操作会自动隐藏）；使用手柄时可按未绑定的 **`R3`（右摇杆按下）**。
- **手机 / 平板端**：点击右上角半透明菜单按钮，或按系统**返回键**。
- **防止误关丢档**：无论从游戏内菜单点击「结束游戏并返回」，还是直接点电脑窗口右上角 `×`，Manager 都会先弹出二次确认，默认焦点在「继续游戏」，避免未保存进度意外丢失。

## 下一步做什么？

- **想体验全部功能**（画质超分滤镜 Anime4K / Real-ESRGAN / FSR、AI 实时翻译、手柄映射、Steam/DLsite 下载、汉化 Luau 补丁、原版存档互通）→ 阅读[完整用户指南](user-guide.md)。
- **想在安卓 / iPhone / 鸿蒙设备上畅玩** → 阅读[移动端游玩与装配指南](mobile-guide.md)。
- **遇到扫不出游戏、缺字乱码、黑屏或下载异常** → 查阅[故障排查与常见问题](troubleshooting.md)。
- **想帮 ShinkiEMU 变得更好（零编程也能参与！）** → 阅读[玩家社区参与指南](community-guide.md)，提交一部你刚测过的作品兼容性报告，或许愿你想玩的新作品！
