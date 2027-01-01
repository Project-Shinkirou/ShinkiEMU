# ShinkiEMU Manager 1.0.0

[English](../../en/releases/manager-1.0.0.md) · [日本語](../../ja/releases/manager-1.0.0.md)

## 给玩家

- 选择 VNDB 发行版时，可以按语言、平台、发行商或发行版 ID 查找，也可以用「官方」「补丁」「Steam」筛选。对于已安装完成的 Steam 游戏，Manager 可以用 AppID 匹配 VNDB 记录。
- 在原生 Manager 的补丁页，可为当前作品、发行版和核心安装匹配的 `config.toml`。Manager 会校验配置并请你确认，已有文件不会被覆盖。
- 如果核心支持虚拟文件系统，可以从游戏库直接浏览游戏资源。展开文件夹、调整预览区宽度，或切换文本预览编码。切换编码不会改动导出的文件。
- 启动游戏前，可以先用一段示例文本测试翻译设置。
- 扫描 Siglus 游戏时可以直接选择安装目录。Manager 还能识别更多 KID、Musica 目录结构，以及已解包的 STCM2L 游戏目录。能识别引擎并不代表游戏一定能运行。

## 给贡献者

Headless 现在可以操作实际的 Manager 界面并测试翻译设置。Headless 和 MCP 共用原生扩展、字幕和翻译服务，在核心和硬件支持时还可以呈现 GPU 场景。

欢迎[提交兼容性报告](../community-guide.md)，注明具体发行版、平台、核心版本和实际玩到的位置。即使游戏没能启动，能复现的失败记录也很有帮助。

升级前请备份存档和设置。Manager 与引擎核心独立发布。iOS 和 OpenHarmony 基础包需另行组装核心并签名。
