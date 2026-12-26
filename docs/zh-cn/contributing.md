---
title: 贡献指南
description: 从玩家零代码参与、界面翻译、Luau 补丁到 Manager 与原生核心开发的完整社区贡献指南。
---

# 贡献指南

欢迎加入 **Project-Shinkirou / ShinkiEMU** 社区！无论你是第一次用 GitHub 的视觉小说玩家、翻译与文档爱好者、汉化补丁作者，还是 Rust / C++ / UI 系统工程师，都可以找到最适合自己的参与路径。

> [!NOTE]
> Project-Shinkirou **暂不接受资金捐赠**。点亮 Star、提交准确的实测兼容性报告、在 Discussions 帮助新人，以及贡献翻译、补丁或代码 PR，就是对项目最宝贵的支持。

> [!TIP]
> **不会编程、没用过 Git？** 请直接先看专为普通玩家准备的[玩家社区参与指南](community-guide.md)，1 分钟学会许愿作品、用 Manager 一键提交兼容性报告和在网页上协助翻译！

## 用 AI 助手快速参与（无需先编译）

用支持仓库 Skill 的 AI 开发工具打开 ShinkiEMU 源码目录，直接用自然语言说出需求即可，许愿、查兼容性与整理脱敏报告**无需先编译代码**，也不用记命令。例如：

> 「我想在安卓上玩《夏日口袋》。帮我查一下支持情况，如果有人已经许愿，告诉我能怎么帮忙。」

也可以这样提问：

- 「这个游戏启动黑屏。帮我查看本地日志，整理一份可公开的报告。」
- 「我不会编程，帮我找一个能用手头游戏验证的问题。」
- 「帮我修复这个 Issue，对比修复前后的画面，准备 PR 草稿。」

AI 会按需调用仓库内置技能并准备所需工具。请务必亲自核对游戏版本、实际运行体验与脱敏后的内容，再决定是否授权公开发布。

[游戏许愿 / 引擎 / 功能建议](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml) · [shinkiemu-community](../../.agents/skills/shinkiemu-community/SKILL.md)

## 四级贡献阶梯

| 阶梯 | 适合人群 | 可以做什么 | 推荐入口 |
|---|---|---|---|
| **Level 1 · 零代码参与** | 所有 VN / Galgame 玩家 | 许愿想玩的作品；实测手头游戏并提交兼容性报告；在 Discussions 帮助新人；反馈清晰的 Bug 复现步骤与脱敏日志。 | [玩家社区参与指南](community-guide.md) · [兼容性报告](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) |
| **Level 2 · 文档与翻译** | 语言与文档爱好者 | 润色 `docs/{zh-cn,en,ja}/` 三语文档；补充或改进 Manager 的英/日文界面翻译（`.po`）。 | [界面翻译（`.po`）](#界面翻译po) |
| **Level 3 · 补丁与元数据** | 汉化组与脚本作者 | 编写绑定 VNDB 发行指纹的沙箱 Luau 补丁配方，或补充引擎发行版 preset，提交至 `shinki-metadata` 审核。 | [Luau 补丁编写指南](patch-authoring.md) · [元数据与补丁贡献](metadata.md) |
| **Level 4 · 代码与核心** | Rust / C++ / Slint 开发者 | 改进 Manager UI、新增引擎识别规则（`shinki-emu-probe`）、完善滤镜/翻译/商店 Provider、修复 CoreKit ABI/SDK，或开发/移植原生引擎核心。 | [系统架构导览](architecture.md) · [核心开发指南](core-development.md) |

## 仓库架构速览

```mermaid
flowchart LR
  UI["Source/Manager<br/>Slint 界面 · 游戏库 · 滤镜 · 核心宿主"] --> Probe["shinki-emu-probe<br/>100 家族只读引擎识别"]
  UI --> Prov["Source/Providers<br/>Metadata · Steam · DLsite · 实时翻译"]
  UI --> Tools["Source/Tools & Programs<br/>Patch · Pack · Headless"]
  UI <-->|"C ABI v4 (shinki_emu_query)"| Cores["独立引擎核心仓库<br/>shinki-emu-* 与第三方适配 Fork"]
  CoreKit["ShinkiEMU-CoreKit<br/>C ABI v4 · Rust SDK · Core CI"] --> UI
  CoreKit --> Cores
  Meta["shinki-metadata"] -. "v1/v2 快照同步" .-> UI
```

各子系统与全部 21 个 Cargo workspace crate 的职责说明见[系统架构与源码导览](architecture.md)。

## 快速本地开发检查

在仓库根目录执行。只运行与本次改动相关的 Manager 或工具检查，避免引入无关原生依赖：

```sh
cargo xtask matrix
cargo check --locked -p shinki-emu-manager
cargo test --locked -p xtask
cargo xtask metadata validate
```

各平台构建依赖与打包环境见[从源码构建](build-and-release.md)，完整的命令行与环境变量参考见 [CLI 参考](cli-reference.md)，Windows 与 Android PR 门禁要求见根目录 [CONTRIBUTING.md](../../CONTRIBUTING.md)。

## 界面翻译（`.po`）

Manager 以简体中文为源语言（Slint `@tr("…")` 与 Rust `tr!("…")` 均以中文原文为 `msgid`），英文和日文译文位于：

- `Source/Manager/shinki-emu-manager-ui-slint/translations/en/LC_MESSAGES/shinki-emu-manager-ui-slint.po`
- `Source/Manager/shinki-emu-manager-ui-slint/translations/ja/LC_MESSAGES/shinki-emu-manager-ui-slint.po`

修改或新增界面文字时请同步补齐两份 `.po` 文件（缺失或空译文会触发 `SHINKI_EMU_I18N_MISSING` 构建失败）。请保持一条 `msgid` 为完整句子、保留 `{}` 或 `{0}`/`{1}` 占位符，并使术语与 `docs/en/` 和 `docs/ja/` 保持一致。业务逻辑严禁直接比较已翻译的显示文本。

## 分支、PR 与外部核心规则

- **主仓 PR（Manager / 工具 / 文档）**：从 `main` 切出聚焦的功能分支，在 PR 描述中写清**行为变化、复现步骤与实际运行过的检查命令**；源码、行为回归测试与三语文档同步更新。不要把临时截图、日志、哈希或运行产物提交进仓库。
- **跨仓库路由与上游协作（[shinkiemu-upstream](../../.agents/skills/shinkiemu-upstream/SKILL.md)）**：
  - 通用引擎脚本/渲染/存档修复 → 优先提交给**上游原项目**；
  - ShinkiEMU 宿主适配与打包 → 提交给对应的**独立核心仓库**（见 [`build/core-producers.toml`](../../build/core-producers.toml)）；
  - 共享 C ABI / Rust SDK / 构建工具 → 提交给 [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit)；
  - 目录识别、Manager UI、商店、翻译、滤镜与补丁引擎 → 提交给**本仓库（`ShinkiEMU`）**；
  - 兼容性报告、核心目录与 Luau 补丁配方 → 提交给 [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata)。
- **贡献署名**：优先由贡献者本人提交，也可请维护者代交。保留原作者、有效署名和原始链接，明确区分实现、测试与报告。遵循上游 AI 政策，合并或压缩提交前再次核对署名。
- **开发新核心或接入外部引擎**：阅读[核心开发与引擎移植指南](core-development.md)（配套仓库技能 [shinkiemu-new-core](../../.agents/skills/shinkiemu-new-core/SKILL.md) 与 [shinkiemu-integrate-existing-core](../../.agents/skills/shinkiemu-integrate-existing-core/SKILL.md)）。

## AI / Agent 辅助贡献说明

我们欢迎合理借助 AI 编程助手提升开发效率，并在仓库内置了全套工作流技能 [`.agents/skills/`](../../.agents/skills/)。所有 PR 均遵循统一的工程审查标准：

1. 提交者充分理解改动逻辑并能回应审查意见；
2. 所有声称通过的构建、检查与回归测试均为真实运行结果，不跳过真实后端或伪造通过记录；
3. 严守许可合规、上游署名与敏感数据边界。

## 许可与敏感数据红线

- 保留完整的原作者署名、上游来源与许可证；引入任何新依赖或随包素材前核实分发授权。
- **严禁提交**商业游戏资源、剧本正文、商业存档、解密密钥、私有配置、解码导出文件或未脱敏日志。自动化测试一律使用公开授权或自造夹具。
- 兼容性报告与 Luau 补丁审核流程详见[元数据与补丁贡献](metadata.md)。
