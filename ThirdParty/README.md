# Third-Party Sources & Core Repositories / 第三方源码与核心仓库

ShinkiEMU 主仓库仅包含 **Manager、Headless、Patch 工具、Providers、Metadata 注册表与示例核心**，不再通过 Git 子模块或本地源码树内嵌第三方引擎核心。

This repository contains **Manager, Headless, Patch tooling, Providers, the Metadata registry, and the example core**. Third-party engine cores are no longer embedded as Git submodules or checked into this workspace.

## 核心维护与分发方式 / Core Ownership & Distribution

- **独立仓库维护 / Standalone repositories**：每个原生核心均在各自的组织 fork 或独立仓库中维护适配层与原生实现，保留完整的上游历史、署名与许可（详见 [`build/cores.toml`](../build/cores.toml) 与 [`build/core-producers.toml`](../build/core-producers.toml)）。
- **统一 ABI 契约 / Shared ABI contract**：所有核心均实现 `shinki-emu-abi`（C ABI v3，C/C++ 侧使用同源生成的 `shinki_emu.h`），底层公共能力复用固定版本的 [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine) 与 [ShinkiEMU-CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit)。
- **动态加载 / Dynamic loading**：
  - **桌面端与 Android**：由各自核心仓库按 CoreKit 契约独立构建并打包 ZIP；Android 端依据 `android_dynamic` 策略与哈希校验进行安装准入。
  - **iOS**：Manager 将 `ios_framework` 核心作为独立签名的 Framework 打入应用包。
  - **OHOS**：从签名 HAP 中加载对应 ABI 的独立动态库。
- **独立核心边界 / Independent KiriKiri cores**：[Project-Shinkirou/krkr2](https://github.com/Project-Shinkirou/krkr2) 与 `kirikiroid2-web` 相互独立，各自维护独立的 `shinki/` 适配层与符号闭包，不互相链接或转发。

## 参考文档 / References

- **构建与发布 / Build & Release**：[简体中文](../docs/zh-cn/build-and-release.md) · [English](../docs/en/build-and-release.md) · [日本語](../docs/ja/build-and-release.md)
- **核心资料 / Core Docs**：[简体中文](../docs/zh-cn/index.md) · [English](../docs/en/index.md) · [日本語](../docs/ja/index.md)
- **许可与溯源 / Licensing & Origins**：[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) · [ORIGINS.md](../ORIGINS.md)

> 构建成功不代表附件已获分发许可，也不代表商业游戏已验证可玩。  
> A successful build does not imply redistribution rights for attachments or verified gameplay compatibility.
