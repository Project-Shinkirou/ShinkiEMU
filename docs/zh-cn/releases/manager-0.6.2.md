# ShinkiEMU Manager 0.6.2

**切换前请先备份存档和设置，并准备匹配的核心。** Manager 0.6.2 需要 CoreKit ABI v4 布局 2，无法加载早期实验版 v4 二进制。仍依赖 v3 核心的作品请保留 Manager 0.5.0 和原核心。

核心功能、扩展和宿主服务按名称与版本协商。请按平台单独安装核心。iOS 和 OpenHarmony 包不附带原生核心，需按各自的装配和签名流程处理。

自研 ShinkiEMU CMVS 0.1.0 与 [cmvs-rs 项目分支](https://github.com/Project-Shinkirou/cmvs-rs/releases/tag/snapshot-7887d98425ad-shinki-6) 分别管理配置和存档。后者使用未打标签的上游提交 `7887d98425ad15e22f993111d293fbc7a41ab54c`。[art3m1s-core 项目分支](https://github.com/Project-Shinkirou/art3m1s-core/releases/tag/snapshot-eead53799b3a-shinki-17) 使用未打标签的上游提交 `eead53799b3add392d8acd7a6f15a26e59147330`。两个发布标签均由 Project-Shinkirou 分配。

自研 CMVS 和 Musica 均升为正式版 0.1.0。构建检查和合成样本测试不代表新增作品已通过实机兼容验证。
