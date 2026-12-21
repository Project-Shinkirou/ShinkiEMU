---
name: shinkiemu-mobile-assembly
description: 装配、签名、验证或侧载 ShinkiEMU 的 iOS IPA 与 OpenHarmony HAP。用于把独立核心包装入 0-core Manager、更新已装配核心，以及诊断 ABI、架构、签名或安装失败；不用于 Android 动态核心、Web 发布或修改项目 CI。
---

# ShinkiEMU 移动端装配

1. 确认目标系统、设备架构、Manager 发布版本、核心插件 ID，以及任务止于说明、装配、签名还是安装。保留原安装包与旧签名下的存档；安装到设备前确认具体设备和用户授权。
2. 从 [ShinkiEMU Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) 选官方 0-core Manager 基础包，从核心发布仓库取得相应目标的原版 ZIP。以当前版本的正式资产、摘要、核心包清单为准；门户显示可构建，不证明对应可装配 ZIP 已发布。记下 URL、版本、SHA-256、插件 ID 和目标。仅做摘要完整性核验，不把摘要当成签名或真机证据。无同目标、同 ABI 的输入就停止并列出缺件；不能解锁、重标 ABI、改签名校验或手工把别的平台库塞进去。
3. 从与基础包匹配的 Manager 源码 tag 构建工具：`cargo build --locked --release -p shinki-emu-pack`。核对该版 `shinki-pack assemble --help`，不要把新主线打包工具默认用于旧版。用 `shinki-pack inspect <base>` 核目标、版本、`bundled_cores` 和核心清单，需为零核心；用 `shinki-pack verify <base>` 核项目清单。已知公开 0.5.0 基础 IPA/HAP 无预装核心；随装配包嵌入不等于运行时下载，也不等于真机可用。
4. 按目标读 [iOS](references/ios.md) 或 [OpenHarmony](references/openharmony.md)。`assemble` 可重复传 `--core`。输出新文件，不用 `--replace` 覆盖证据。换核心时从原零核心基础包重装配，保留合规签名身份与 bundle ID，不要求重编 Manager。
5. 分开报告：原件及摘要已核 → 装配清单通过 → 平台签名/配置描述文件已核 → 经授权真机侧载 → 首次启动及指定核心已识别/可用。缺设备、开发者配置或匹配输入时，报告最后完成的一步，不声称上机成功。

默认使用本机工具。只有用户明确授权该次正式发版才考虑仓库的 `assemble-mobile.yml`；不要创建 PR、触发或重跑 Actions、发布包、联网发送证书或打印凭据。
