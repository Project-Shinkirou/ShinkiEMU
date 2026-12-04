# Contributing to ShinkiEMU / 参与贡献

**各语言完整指南 / Localized Guides:** [简体中文](docs/zh-cn/contributing.md) · [English](docs/en/contributing.md) · [日本語](docs/ja/contributing.md)

---

## 仓库范围 / Repository Scope

本仓库维护 **ShinkiEMU Manager、Headless 运行器、Patch 工具、元数据 Providers、元数据校验构建工具（`xtask metadata`）与示例核心**（`Source/Examples/shinki-emu-tilefix`）。兼容性列表、核心发布目录、预设与 Luau 补丁数据独立维护在 [`Project-Shinkirou/shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata)。各游戏引擎核心（含自研核心与第三方引擎适配）在各自独立仓库中开发、构建与打包，本仓库通过 [`build/cores.toml`](build/cores.toml) 与 [`build/core-producers.toml`](build/core-producers.toml) 登记其元数据和来源提交。

This repository contains **ShinkiEMU Manager, the Headless runner, Patch tooling, metadata Providers, metadata validation/build tooling (`xtask metadata`), and the example core** (`Source/Examples/shinki-emu-tilefix`). Compatibility reports, the core catalog, presets, and Luau patch recipes are maintained separately in [`Project-Shinkirou/shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata). Native engine cores (both first-party and third-party adapters) are developed, built, and packaged in their own repositories; this repository tracks their inventory and reviewed producer commits in [`build/cores.toml`](build/cores.toml) and [`build/core-producers.toml`](build/core-producers.toml).

---

## 1. 环境准备 / Setup

克隆仓库（无需子模块）：  
Clone the repository (no Git submodules are used):

```sh
git clone https://github.com/Project-Shinkirou/ShinkiEMU
```

外部贡献者默认关注 **Windows x64** 与 **Android ARM64**：

| 目标平台 / Target | 环境要求 / Prerequisites |
| :--- | :--- |
| **Windows x64**<br>`x86_64-pc-windows-msvc` | Visual Studio x64 C++ 工具链、CMake、Ninja、Git、[`rust-toolchain.toml`](rust-toolchain.toml) 指定的 Rust。请在 x64 开发者终端中运行命令（`vcvars64.bat` 或 `Launch-VsDevShell.ps1 -Arch amd64`）；打包从 `%VCToolsRedistDir%\x64` 获取 MSVC 运行库。 |
| **Android ARM64**<br>`aarch64-linux-android` | `rustup target add aarch64-linux-android`、`cargo install cargo-ndk --locked --version 4.1.2`，将 `ANDROID_NDK_HOME` 指向 NDK `30.0.16248370`。构建 Manager APK 还需 JDK 27、SDK Platform 37.2 和 Build-Tools 37.0.0。 |
| **Linux x64**（PR CI） | 依赖包清单见 [构建文档（中文）](docs/zh-cn/build-and-release.md#linux-桌面) / [Build Guide (EN)](docs/en/build-and-release.md#linux-desktop)。 |

> macOS、iOS 与 Android Manager 正式包由维护者通过完整 `ci.yml` 与发布流程构建；OHOS 由维护者本机 DevEco 打包。  
> 切勿为通过检查而删除 `build/cores.toml` 中已声明的 `supported_targets`；新增目标仅在真实构建成功后写入，否则记录带具体原因的 `[[cores.blocked]]`。

---

## 2. 常用命令 / Common Commands

在仓库根目录执行（`cargo xtask` 为 `cargo run --locked --package xtask` 的别名）：

```sh
# 查看构建矩阵 / Inspect build matrix
cargo xtask matrix

# 构建 Manager 与工具 / Build Manager and tools
cargo build --locked --release -p shinki-emu-manager
cargo build --locked --release -p shinki-emu-headless
cargo build --locked --release -p shinki-emu-patch

# 构建与测试示例核心 / Build & test the example SDK core
cargo build --locked --release -p shinki-emu-tilefix --features dynamic-plugin-export
cargo test --locked -p shinki-emu-tilefix

# 打包 Manager（需要同级 ../shinki-metadata 目录或设置 SHINKI_EMU_METADATA_DIR，以及 cargo-about 0.9.3）
# Package Manager (requires sibling ../shinki-metadata or SHINKI_EMU_METADATA_DIR, plus cargo-about 0.9.3)
cargo xtask package --target <triple> --manager --version <semver> --out <new-directory>

# 校验元数据与预览发布 / Validate metadata and preview release
cargo xtask metadata validate --root ../shinki-metadata
cargo xtask release --component shinki-emu-manager --dry-run
```

- 首次打包前请安装：`cargo install cargo-about --locked --version 0.9.3 --features cli --bin cargo-about`。
- **`Cargo.lock` 纪律**：`xtask` 始终携带 `--locked`。增减 workspace 成员或依赖后，先执行一次 `cargo metadata --format-version 1 > /dev/null` 刷新锁文件，并确认 `git diff -- Cargo.lock` 仅包含本次改动引入的条目；**不要运行 `cargo update`**。

---

## 3. 分支、PR 与门禁 / Branches, PRs & Gates

- 从 `main` 切出聚焦的功能分支，PR 说明需写清**行为变化、复现方式及实际执行过的检查**；代码、调用方、行为回归测试与文档同步更新。
- **PR 门禁（构建与打包）**：
  - 修改 Manager 时，完成 Windows x64 的 release 构建和 `package --manager` 打包。Android 测试 APK 与发行 APK 都使用生产签名。没有生产签名材料时，运行 Android Manager 原生库构建，把 APK 打包留给维护者。
  - PR CI 会运行 tools 任务与受影响组件的 Windows / Linux 检查。
  - `cargo test -p <package>`、ABI 探针与 headless 回放作为补充验证，执行后请在 PR 描述中列出命令与结果；**不要把截图、日志、hash 或运行产物提交进仓库**。
- **引擎 Fork 分支约定**（详见[组织宪章](https://github.com/Project-Shinkirou/.github/blob/main/CHARTER.md)）：`shinki` 分支用于适配层与独立核心打包，`master` 仅用于可回馈上游的修复。

---

## 4. 核心开发指引 / Core Development

- **基于 SDK 开发新核心**：参阅 [shinkiemu-new-core](.agents/skills/shinkiemu-new-core/SKILL.md)。[`Source/Examples/shinki-emu-tilefix`](Source/Examples/shinki-emu-tilefix)（ID `shinki.example.tilefix`）使用自造数据演示 SDK API，可直接用 Cargo 构建测试，不纳入官方目录。
- **移植现有第三方引擎**：参阅 [shinkiemu-integrate-existing-core](.agents/skills/shinkiemu-integrate-existing-core/SKILL.md)。先在个人 fork 开发并验证，向组织 fork 的 `shinki` 分支提交 PR；核心在所属仓库独立打包，本仓库在 `build/core-producers.toml` 固定来源提交并在 `build/cores.toml` 记录 `upstream_identity` 与 `release_sequence`。
- **许可义务**：贡献者须确保有权按上游许可再分发代码与二进制，完整保留上游 `LICENSE`、署名与 notice，并在 fork 中维护 `MODIFICATIONS.md`。GPL/AGPL 核心默认以独立核心包分发。

---

## 5. 测试与国际化 / Testing & Localization

- **测试原则**：保留覆盖格式边界、损坏/超限输入、存档保护、取消/背压、线程退出、CPU 租约与真实消费者的行为回归；避免仅锁定文案、常量或 mock 调用的脆弱测试，不得通过删除失败测试或关闭真实后端来绕过检查。
- **Manager 界面翻译（i18n）**：
  - 以简体中文为源语言（Slint `@tr("…")` 与 Rust `tr!("…")` 均以中文原文为 `msgid`）。
  - 英文与日文译文位于 `Source/Manager/shinki-emu-manager-ui-slint/translations/{en,ja}/LC_MESSAGES/shinki-emu-manager-ui-slint.po`。
  - 新增或修改界面文案时需同步更新两份 `.po` 文件（缺失或空译文会触发 `SHINKI_EMU_I18N_MISSING` 构建失败）。每条 `msgid` 保持为完整句子，占位符使用 `{}` 或 `{0}`/`{1}`；业务逻辑严禁比较显示文本。

---

## 6. 合规、敏感数据与 AI 辅助 / Compliance & AI Assistance

- **禁止提交**：商业游戏资源、文本、密钥、私有配置、商业存档、解码导出或含敏感信息的日志；测试一律使用公开授权或自造夹具。兼容性与补丁提交请走 Issue 表单与维护者审查流程（详见 [Metadata 文档](docs/zh-cn/metadata.md) / [EN](docs/en/metadata.md)）。
- **AI 辅助贡献**：欢迎使用 AI 编程助手，但提交者须能清晰解释改动、仅如实报告实际跑过的检查，并遵守同等的许可、署名与敏感数据规范。
