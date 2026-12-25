<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-banner-dark.png">
  <img src="docs/assets/readme-banner-light.png" alt="ShinkiEMU —— 跨平台视觉小说游戏库管理器与原生引擎核心">
</picture>

# ShinkiEMU

**让每一部视觉小说，在今天的电脑与手机上原生重现。**

[![Release](https://img.shields.io/github/v/release/Project-Shinkirou/ShinkiEMU?include_prereleases&sort=date&label=release&color=0284c7)](https://github.com/Project-Shinkirou/ShinkiEMU/releases)
[![License](https://img.shields.io/badge/license-GPL--3.0--only-0f244d)](LICENSE-GPL-3.0)
[![Discussions](https://img.shields.io/github/discussions/Project-Shinkirou/ShinkiEMU?color=d97706)](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)

[English](README.md) · 简体中文 · [日本語](README.ja.md)

[官方门户](https://project-shinkirou.github.io/zh-cn/shinkiemu/) · [下载](https://project-shinkirou.github.io/zh-cn/shinkiemu/#download) · [兼容性](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/) · [核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/) · [补丁库](https://project-shinkirou.github.io/zh-cn/shinkiemu/patches/) · [文档](docs/zh-cn/index.md) · [社区讨论](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)

</div>

---

ShinkiEMU 是跨平台视觉小说游戏库管理器与模块化原生运行宿主。无需转区工具，即可在电脑与手机上一站式整理本地游戏、按需安装原生引擎核心、自动获取 NextMoe/VNDB 作品资料、直连下载正版 PC 作品、使用纯 WGSL 画质超分与 AI 实时翻译，并安全应用沙箱化的社区补丁。

> [!IMPORTANT]
> **免费开源声明 · 活跃测试阶段**
> - **ShinkiEMU 是完全免费的开源软件**，请仅从[官方门户](https://project-shinkirou.github.io/zh-cn/shinkiemu/#download)或 [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) 下载。如果你为本软件付了费，请申请退款并举报倒卖卖家。
> - 识别到引擎不代表游戏能完整通关。各版本、各平台的实测结果见[兼容性列表](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。

## 核心亮点

- **模块化原生核心** — 每个核心保留原引擎的虚拟机、渲染、音频、菜单与存档行为，原生处理 Shift-JIS/CP932 无需转区。桌面端与 Android 按需下载并校验核心包；iOS 与 OpenHarmony 发布 0 核心基础包，可通过 `shinki-pack` 或 GitHub Actions 按需装配核心。
- **统一游戏库与元数据** — 自动识别 **84 个视觉小说引擎家族**，支持实体光盘直读、五维组合筛选、NextMoe / VNDB 作品资料与 Bangumi 手动进度同步，内置简中 / 英文 / 日文三语界面、深浅主题与桌面手柄导航。
- **正版商店直连下载** — 在应用内登录 **Steam** 或 **DLsite**，直接下载你已拥有的 PC 游戏；Steam 支持增量更新与文件校验，登录凭据仅存于系统安全密钥库。*（DMM GAMES/FANZA 目前仅支持登录。）*
- **纯 WGSL 画质滤镜与 AI 实时翻译** — 内置全平台通用的 Anime4K v4.0.1、AMD FSR 1.0、xBRZ、Deband、SharpBilinear、Lanczos3 与 Real-ESRGAN AnimeVideo v3（需自备转换权重），桌面端亦支持 Magpie v4 HLSL；实时翻译内置 OpenAI / Anthropic / Gemini / DeepSeek / 阿里云百炼 / Kimi / Ollama / LM Studio 等 11 个预设，助力啃生肉。
- **沙箱化 Luau 补丁** — 支持从[在线补丁库](https://project-shinkirou.github.io/zh-cn/shinkiemu/patches/)选择已审核配方或加载本地 `.luau`/ZIP 脚本。默认输出到独立新目录，不改动原游戏；原位覆盖模式自动保留哈希校验备份，支持一键还原。

## 界面预览

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/shots/dark/library-zh-CN.webp">
        <img src="docs/assets/shots/light/library-zh-CN.webp" alt="ShinkiEMU Manager 游戏库界面">
      </picture>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/shots/dark/cores-zh-CN.webp">
        <img src="docs/assets/shots/light/cores-zh-CN.webp" alt="ShinkiEMU Manager 核心管理界面">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center"><sub>游戏库管理与启动</sub></td>
    <td align="center"><sub>模块化核心目录</sub></td>
  </tr>
</table>

更多界面截图（补丁页、设置页及深浅主题）见 [ShinkiEMU 官方门户](https://project-shinkirou.github.io/zh-cn/shinkiemu/)。

## 三步快速上手

1. **下载安装包** — 从[官方门户](https://project-shinkirou.github.io/zh-cn/shinkiemu/#download)或 [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) 获取对应平台的 Manager（Windows ZIP、Linux AppImage、macOS Universal DMG、Android 通用 APK、iOS/OHOS 基础包）。
2. **添加游戏** — 启动 Manager，从游戏库顶部点击「添加文件夹」，或在「下载」页登录正版商店获取已购 PC 游戏。Linux 用户请先安装[系统运行库](docs/zh-cn/troubleshooting.md#linux-桌面运行库与-appimage)。
3. **安装核心并启动** — 桌面端与 Android 在「核心」页按需安装匹配核心（iOS 与 OpenHarmony 按[移动端指南](docs/zh-cn/mobile-guide.md)装配），回到游戏库即可启动。

详细用法请查阅 [3 分钟快速上手](docs/zh-cn/quick-start.md)、[完整用户指南](docs/zh-cn/user-guide.md)与[移动端游玩与装配指南](docs/zh-cn/mobile-guide.md)。

## 支持的平台与引擎核心

ShinkiEMU 支持 **Windows x64**、**Linux x64**、**macOS（Apple Silicon / Intel）**、**Android 9+**、**iOS 16+** 与 **OpenHarmony**，可自动识别 **84 个视觉小说引擎家族**，当前登记 **18 个原生核心包**（覆盖 15 个独立引擎家族与 `CrySirror` 提供的 33 个逻辑子核心）。完整构建清单与准入策略见 [`build/cores.toml`](build/cores.toml)。

**[打开 Web 版 Manager](https://project-shinkirou.github.io/shinkiemu/manager/stable/)** · 使用桌面版 Chrome 或 Edge，从官方核心目录安装 Web 核心。 [Web](Platforms/Web/README.md) · [CoreKit v4](docs/zh-cn/corekit-v4.md)

<details>
<summary><strong>原生核心支持矩阵</strong></summary>

| 引擎家族 | 核心 | Windows | Linux | macOS | Android | iOS | OpenHarmony |
|---|---|---|---|---|---|---|---|
| FVP | [`rfvp`](docs/zh-cn/cores/rfvp.md) | ✓ | ✓ | ✓ | 动态安装 | Framework | — |
| SiglusEngine | [`siglus_rs`](docs/zh-cn/cores/siglus-rs.md) | ✓ | ✓ | ✓ | 动态安装 | Framework | — |
| Artemis | [`art3m1s-core`](docs/zh-cn/cores/art3m1s-core.md) | ✓ | ✓ | ✓ | 动态安装 | — | — |
| Musica | [`shinki.emu.musica`](docs/zh-cn/cores/shinki-emu-musica.md) | ✓ | ✓ | ✓ | 动态安装 | Framework | HAP |
| Musica | [`ReMinori`](docs/zh-cn/cores/reminori.md) | ✓ | ✓ | ✓ | — | Framework | — |
| CMVS | [`shinki.emu.cmvs`](docs/zh-cn/cores/shinki-emu-cmvs.md) | ✓ | ✓ | ✓ | 动态安装 | Framework | HAP（ARM64） |
| CMVS / CVNS | [`cmvs-rs`](docs/zh-cn/cores/cmvs-rs.md) | ✓ | ✓ | ✓ | — | — | — |
| KiriKiri | [`kirikiroid2-web`](docs/zh-cn/cores/kirikiroid2-web.md) | ✓ | ✓ | ✓ | 动态安装 | — | — |
| KiriKiri | [`krkr2`](docs/zh-cn/cores/krkr2.md) | — | — | — | 动态安装 | Framework | — |
| MAGES. | [`impacto`](docs/zh-cn/cores/impacto.md) | ✓ | ✓ | ✓ | 动态安装 | — | — |
| Ren'Py | [`renpy`](docs/zh-cn/cores/renpy.md) | ✓ | ✓ | ✓ | 动态安装 | — | — |
| SoftPAL | [`sena-rs`](docs/zh-cn/cores/sena-rs.md) | ✓ | ✓ | ✓ | — | Framework | — |
| BGI / Ethornell | [`ethornell-rs`](docs/zh-cn/cores/ethornell-rs.md) | ✓ | ✓ | ✓ | 动态安装 | Framework | — |
| ADV32 | [`shinki.emu.adv32`](docs/zh-cn/cores/shinki-emu-adv32.md) | ✓ | ✓ | ✓ | 动态安装（ARM64） | — | HAP（ARM64） |
| Lucifen | [`shinki.emu.lucifen`](docs/zh-cn/cores/shinki-emu-lucifen.md) | ✓ | ✓ | ✓ | 动态安装 | — | HAP（ARM64） |
| FlyingShine DSF | [`shinki.emu.flyingshine-dsf`](docs/zh-cn/cores/flyingshine-dsf.md) | ✓ | — | — | — | — | — |
| 多引擎（33 子核） | [`CrySirror`](docs/zh-cn/cores/crysirror.md) | ✓ | ✓ | ✓ | 动态安装 | — | — |
| Leaf | [`whitealbum2-Android`](docs/zh-cn/cores/whitealbum2-android.md) | ✓ | ✓ | ✓ | ✓（实验性） | — | — |

- **✓** 表示独立桌面/Android 构建目标；**动态安装**表示通过 Android Manager `android_dynamic` 策略校验的独立核心 ZIP；**Framework** 与 **HAP** 表示可通过 `shinki-pack` 或 `assemble-mobile.yml` 装配到 0 核心 iOS/OpenHarmony 基础包中的核心。

</details>

<details>
<summary><strong>展开查看全部 18 个核心的读取格式与存档约定</strong></summary>

| 核心 | 引擎家族 | 读取内容与适用范围 |
|---|---|---|
| [`rfvp`](docs/zh-cn/cores/rfvp.md) | FVP | HCB 字节码 |
| [`siglus_rs`](docs/zh-cn/cores/siglus-rs.md) | SiglusEngine | `Scene.pck` / Steam 场景包与 `Select.ini` |
| [`sena-rs`](docs/zh-cn/cores/sena-rs.md) | SoftPAL | `SCRIPT.SRC` 字节码及配套 `.DAT` 表（原版与 Steam 版 Koikake） |
| [`ethornell-rs`](docs/zh-cn/cores/ethornell-rs.md) | BGI / Ethornell | BCS 剧本、BP 系统程序和 DSC 压缩归档 |
| [`ReMinori`](docs/zh-cn/cores/reminori.md) | Musica | PAZ 归档（围绕 eden* 实现） |
| [`shinki.emu.musica`](docs/zh-cn/cores/shinki-emu-musica.md) | Musica | PAZ 归档和 SC 脚本；支持原版格式存档与游戏目录内通用存档 |
| [`art3m1s-core`](docs/zh-cn/cores/art3m1s-core.md) | Artemis | `system.ini`、PFS（PF6/PF8）归档和 `.pfs.NNN` 补丁卷 |
| [`renpy`](docs/zh-cn/cores/renpy.md) | Ren'Py | 运行官方 Ren'Py 8.5.3 运行时 |
| [`shinki.emu.cmvs`](docs/zh-cn/cores/shinki-emu-cmvs.md) | CMVS | CPZ5 归档和 PS2A 脚本 |
| [`cmvs-rs`](docs/zh-cn/cores/cmvs-rs.md) | CMVS / CVNS | 仅支持[上游登记的作品](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/crates/cmvs-profile-research/profiles/games.txt)，与自研 CMVS 并存 |
| [`kirikiroid2-web`](docs/zh-cn/cores/kirikiroid2-web.md) | KiriKiri | XP3 归档和 KAG/TJS 脚本 |
| [`krkr2`](docs/zh-cn/cores/krkr2.md) | KiriKiri | 独立原生 C++ 核心；XP3 归档和 KAG/TJS 脚本（Android / iOS） |
| [`impacto`](docs/zh-cn/cores/impacto.md) | MAGES. | MAGES. SC3 脚本、MPK/CPK 与逐游戏 profile 配置 |
| [`shinki.emu.adv32`](docs/zh-cn/cores/shinki-emu-adv32.md) | ADV32 | 自研原生 CIRCUS ADV32 引擎实现（`AdvData/MES/start.mes`） |
| [`shinki.emu.lucifen`](docs/zh-cn/cores/shinki-emu-lucifen.md) | Lucifen | 自研原生 Lucifen 实现（`SCRIPT.LPK` / `LPK1` / `gameinit.sob`） |
| [`shinki.emu.flyingshine-dsf`](docs/zh-cn/cores/flyingshine-dsf.md) | FlyingShine DSF | PackOnly/PackPlus `.pd` 封包、`.dsf` 文本脚本与原版 `player000`/`player001`–`player101` 存档 |
| [`CrySirror`](docs/zh-cn/cores/crysirror.md) | 多引擎（33 子核） | 单库多逻辑核心，覆盖 QLIE、AVG32、RealLive、CatSystem2、NScripter 等 33 个子引擎 |
| [`whitealbum2-Android`](docs/zh-cn/cores/whitealbum2-android.md) | Leaf | 实验性 Leaf 原生核心（`KCAP` / `LAC` 归档与 `BNR`/`TXT` 剧本） |

外部核心沿用上游项目的存档位置与格式；ShinkiEMU 自身写入游戏目录的文件统一存放在 `<game>/.shinki/` 下。备份或交换存档前请先关闭游戏。

</details>

## 项目生态与架构

ShinkiEMU 将 **Manager 与工具链** 和 **各引擎核心** 解耦，通过稳定的 C ABI v3 契约协作，使每个核心都能独立迭代与发布：

```mermaid
flowchart LR
  Manager["ShinkiEMU<br/>Manager · Headless · Patch · Pack"]
  Metadata["shinki-metadata<br/>兼容性 · 核心目录 · 补丁库"]
  CoreKit["ShinkiEMU-CoreKit<br/>C ABI v3 · Rust SDK · Core CI"]
  Cores["独立引擎核心仓库<br/>shinki-emu-* 与第三方适配 Fork"]
  Roukaku["RoukakuEngine<br/>共享底层运行时与媒体库"]

  Manager <-->|"动态加载 (C ABI v3)"| Cores
  Metadata -.->|"快照同步"| Manager
  Manager --> CoreKit
  Cores --> CoreKit
  Manager --> Roukaku
  Cores --> Roukaku
```

- **改进界面、商店下载、滤镜、实时翻译、引擎识别、补丁或打包流程？** 向**本仓库**（`ShinkiEMU`）提交 PR，参见[系统架构与源码导览](docs/zh-cn/architecture.md)。
- **提交游戏兼容性报告或 Luau 补丁配方？** 前往 [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata)。
- **开发新引擎核心或修复核心兼容性？** 从 [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) 或 [`Project-Shinkirou`](https://github.com/Project-Shinkirou) 下的对应核心仓库入手，参见[核心开发与引擎移植指南](docs/zh-cn/core-development.md)。

## 社区参与与支持方式

用支持仓库 Skill 的 AI 开发工具打开 ShinkiEMU 源码目录，直接说出你的需求。许愿和反馈无需先编译，也不用记命令。例如：

> 我想在安卓上玩《夏日口袋》。帮我查一下支持情况，如果有人已经许愿，告诉我能怎么帮忙。

ShinkiEMU 的成长离不开社区支持——**不会编程也能立刻参与**（详见[玩家社区参与指南](docs/zh-cn/community-guide.md)）：

- **提交游戏兼容性报告** — 测过某部作品？在 Manager 内点击「报告兼容性」或填写[兼容性报告表单](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml)，帮其他玩家快速确认可玩状态。
- **参与社区讨论** — 在 [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions) 提问、分享滤镜与翻译配置，或解答新人问题。
- **完善翻译与文档** — 在浏览器中即可润色简中、英文、日文三语文档或 Manager 界面翻译（`.po`）。
- **贡献 Luau 补丁** — 参阅 [Luau 补丁编写指南](docs/zh-cn/patch-authoring.md)，通过[补丁投稿表单](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml)提交汉化/兼容补丁配方。
- **参与代码与核心开发** — 阅读 [CONTRIBUTING.md](CONTRIBUTING.md)、[系统架构导览](docs/zh-cn/architecture.md)、[核心开发指南](docs/zh-cn/core-development.md)与 [`.agents/skills/`](.agents/skills/) 工作流。

> [!NOTE]
> **关于支持本项目**：Project-Shinkirou **暂不接受资金捐赠**。点亮 Star、提交真实详尽的兼容性报告、在 Discussions 帮助新人，以及贡献补丁、翻译或 PR，就是对我们最好的支持。

### 问题反馈

- 建议先查阅[常见问题（FAQ）](https://project-shinkirou.github.io/zh-cn/shinkiemu/faq/)与[故障排查](docs/zh-cn/troubleshooting.md)。
- [Bug 报告](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=bug.yml) · [兼容性报告](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) · [Luau 补丁投稿](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml) · [游戏许愿 / 引擎 / 功能建议](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml)
- **安全漏洞**：请勿在公开 Issue 披露，通过 [GitHub Security Advisories](https://github.com/Project-Shinkirou/ShinkiEMU/security/advisories/new) 私密报告（详见 [SECURITY.md](SECURITY.md)）。

## 文档导航

| 主题 | 简体中文 | English | 日本語 |
|---|---|---|---|
| 文档概览 | [概览](docs/zh-cn/index.md) | [index](docs/en/index.md) | [概要](docs/ja/index.md) |
| 快速上手 | [快速上手](docs/zh-cn/quick-start.md) | [quick-start](docs/en/quick-start.md) | [クイックスタート](docs/ja/quick-start.md) |
| 完整用户指南 | [用户指南](docs/zh-cn/user-guide.md) | [user-guide](docs/en/user-guide.md) | [ユーザーガイド](docs/ja/user-guide.md) |
| 移动端游玩与装配 | [移动端指南](docs/zh-cn/mobile-guide.md) | [mobile-guide](docs/en/mobile-guide.md) | [モバイルガイド](docs/ja/mobile-guide.md) |
| 故障排查与 FAQ | [故障排查](docs/zh-cn/troubleshooting.md) | [troubleshooting](docs/en/troubleshooting.md) | [トラブルシューティング](docs/ja/troubleshooting.md) |
| 玩家社区参与 | [玩家社区指南](docs/zh-cn/community-guide.md) | [community-guide](docs/en/community-guide.md) | [コミュニティ参加ガイド](docs/ja/community-guide.md) |
| 贡献指南 | [贡献指南](docs/zh-cn/contributing.md) | [contributing](docs/en/contributing.md) | [コントリビュート](docs/ja/contributing.md) |
| 元数据与补丁贡献 | [元数据与补丁](docs/zh-cn/metadata.md) | [metadata](docs/en/metadata.md) | [メタデータとパッチ](docs/ja/metadata.md) |
| 系统架构与源码 | [系统架构导览](docs/zh-cn/architecture.md) | [architecture](docs/en/architecture.md) | [アーキテクチャ案内](docs/ja/architecture.md) |
| 从源码构建 | [从源码构建](docs/zh-cn/build-and-release.md) | [build-and-release](docs/en/build-and-release.md) | [ソースからのビルド](docs/ja/build-and-release.md) |
| 核心开发与移植 | [核心开发指南](docs/zh-cn/core-development.md) | [core-development](docs/en/core-development.md) | [コア開発・移植ガイド](docs/ja/core-development.md) |
| 核心 ABI 与 SDK | [核心 ABI 与 SDK](docs/zh-cn/core-abi.md) | [core-abi](docs/en/core-abi.md) | [コア ABI と SDK](docs/ja/core-abi.md) |
| Luau 补丁编写 | [Luau 补丁指南](docs/zh-cn/patch-authoring.md) | [patch-authoring](docs/en/patch-authoring.md) | [Luau パッチ作成](docs/ja/patch-authoring.md) |
| 无窗口运行与截图 | [无窗口运行](docs/zh-cn/headless.md) | [headless](docs/en/headless.md) | [ヘッドレス実行](docs/ja/headless.md) |
| CLI 与环境变量 | [CLI 参考](docs/zh-cn/cli-reference.md) | [cli-reference](docs/en/cli-reference.md) | [CLI リファレンス](docs/ja/cli-reference.md) |
| 发布与维护手册 | [发布维护手册](docs/zh-cn/release-runbook.md) | [release-runbook](docs/en/release-runbook.md) | [リリース手順書](docs/ja/release-runbook.md) |

## 致谢

外部核心适配自以下开源引擎项目，谨向各位原作者与贡献者致谢。`shinki.emu.musica`、`shinki.emu.cmvs`、`shinki.emu.adv32` 与 `shinki.emu.lucifen` 为 ShinkiEMU 自研实现。

| 核心 | 引擎家族 | 上游项目 | 作者或组织 | 许可 |
|---|---|---|---|---|
| `rfvp` | FVP | [xmoezzz/rfvp](https://github.com/xmoezzz/rfvp) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/rfvp/blob/99435f22e94eaec27c0c1b9f22cc2a6b1910d7d1/LICENSE) |
| `siglus_rs` | SiglusEngine | [xmoezzz/siglus_rs](https://github.com/xmoezzz/siglus_rs) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/siglus_rs/blob/5f358ef1360b0439e92aed2b749e8f25d8721954/LICENSE-MPL-2.0) |
| `sena-rs` | SoftPAL | [xmoezzz/sena-rs](https://github.com/xmoezzz/sena-rs) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/sena-rs/blob/5ea58b0a02bd591b0267c8b48b6969147c76ccd3/LICENSE-MPL-2.0) |
| `ethornell-rs` | BGI / Ethornell | [xmoezzz/ethornell-rs](https://github.com/xmoezzz/ethornell-rs) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/ethornell-rs/blob/b1d5f3a0038fdcb272d1b307db9c63a4a76fadfa/LICENSE-MPL-2.0) |
| `CrySirror` | 多引擎（33 子核） | [xmoezzz/CrySirror](https://github.com/xmoezzz/CrySirror) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/CrySirror/blob/f15fe4f1d84a921350b6ede15b718c940c54f922/LICENSE) |
| `ReMinori` | Musica | [luoyily/ReMinori](https://github.com/luoyily/ReMinori) | [@luoyily](https://github.com/luoyily) | [AGPL-3.0-only](https://github.com/luoyily/ReMinori/blob/79b00990324404bfbd496e7fa76c690cf040f744/LICENSE) |
| `art3m1s-core` | Artemis | [Alphaly2K/art3m1s-core](https://github.com/Alphaly2K/art3m1s-core) | Alphaly（[@Alphaly2K](https://github.com/Alphaly2K)） | [MPL-2.0](https://github.com/Alphaly2K/art3m1s-core/blob/13bbc8bf2bc36556f9037a65a4fcc3a8c239d07a/LICENSE)；`crates/pf8` 为 [MIT](https://github.com/Alphaly2K/art3m1s-core/blob/13bbc8bf2bc36556f9037a65a4fcc3a8c239d07a/crates/pf8/LICENSE) |
| `renpy` | Ren'Py | [renpy/renpy](https://github.com/renpy/renpy) | The Ren'Py Visual Novel Engine Project（[@renpy](https://github.com/renpy)）；源码版权 Tom Rothamel | [MIT（含部分 LGPL-2.1+）](https://github.com/renpy/renpy/blob/39895c1e017f0b36ffea2447d97eccd69d76ee1c/sphinx/source/license.rst) |
| `cmvs-rs` | CMVS / CVNS | [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs) | [@Shizuku-in](https://github.com/Shizuku-in) 与贡献者 | [MIT](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/LICENSE-MIT) OR [Apache-2.0](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/LICENSE-APACHE)，保留上游第三方声明 |
| `kirikiroid2-web` | KiriKiri | [fenghengzhi/kirikiroid2-web](https://github.com/fenghengzhi/kirikiroid2-web)（基于 [2468785842/krkr2](https://github.com/2468785842/krkr2)） | [@fenghengzhi](https://github.com/fenghengzhi)；KiriKiri2 版权 W.Dee 及贡献者 | [KiriKiri2 及附带组件许可](https://github.com/fenghengzhi/kirikiroid2-web/blob/2028cbccaa91498bd36f270d349ae711d0e8fed3/LICENSE) |
| `krkr2` | KiriKiri | [2468785842/krkr2](https://github.com/2468785842/krkr2) | KiriKiri 版权 W.Dee 及贡献者；KrKr2 贡献者 | [KiriKiri 及附带组件许可](https://github.com/2468785842/krkr2/blob/dca7264572a63e753c1b07ca7053513d1751ce70/LICENSE) |
| `impacto` | MAGES. | [CommitteeOfZero/impacto](https://github.com/CommitteeOfZero/impacto) | Committee of Zero 及贡献者（[@CommitteeOfZero](https://github.com/CommitteeOfZero)）；含 Tyranor-Next-MAGES 补丁 | `GPL-2.0-only`（上游 [LICENSE](https://github.com/CommitteeOfZero/impacto/blob/a4288b61cea6ecdd2ecd83d5124c9a25659167fc/LICENSE) + `Tyranor-Next-MAGES-GPL-2.0.txt`） |
| `whitealbum2-Android` | Leaf | [dorakyuraduang/whitealbum2-Android](https://github.com/dorakyuraduang/whitealbum2-Android) | [@dorakyuraduang](https://github.com/dorakyuraduang) 及贡献者 | [WA2 Noncommercial + NO CLAUDE 1.1](https://github.com/dorakyuraduang/whitealbum2-Android/blob/5a1cd00b99ae79a6c9533912d56fa2d4b4aab587/LICENSE) |

[`build/cores.toml`](build/cores.toml) 记录了上游署名信息，[`build/core-producers.toml`](build/core-producers.toml) 记录了经审核的核心仓库来源提交。完整第三方声明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## 许可与品牌

Manager 整体采用 [GPL-3.0-only](LICENSE-GPL-3.0)。工具与示例以各包的 Cargo 声明为准。既有的 [MIT](LICENSE-MIT) 和 [Apache-2.0](LICENSE-APACHE) 授权仍有效。外部核心、依赖与资源各自保留原有许可（[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) · [ORIGINS.md](ORIGINS.md)）。再分发者须履行相应的对应源码与重链接义务。品牌视觉资产与使用规范见 [Assets/Branding/BRANDING.md](Assets/Branding/BRANDING.md)。

共享运行时底层库来自姊妹项目 [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine)。
