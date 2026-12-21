# iOS 真机：IPA 装配、签名、安装

使用官方 ARM64 device-sideload 基础 IPA；核心须为 `aarch64-apple-ios`，不得混用模拟器目标。准备受信设备、与目标 Bundle ID / Team ID 和设备授权兼容的 Apple 开发签名身份及 provisioning profile。用 macOS 和 Xcode/Apple Configurator 处理苹果签名和安装；只构建/检查包不代表能在当前 Windows 主机完成 iOS 安装。

## 装配

在匹配的 Manager 源码版本目录：

~~~sh
cargo build --locked --release -p shinki-emu-pack
PACK=./target/release/shinki-pack
"$PACK" inspect ./manager-base.ipa
"$PACK" verify ./manager-base.ipa
"$PACK" assemble --base ./manager-base.ipa --core ./core-ios-arm64.zip --out ./manager-assembled.ipa
"$PACK" inspect ./manager-assembled.ipa
"$PACK" verify ./manager-assembled.ipa
~~~

多个核心在同一条命令中重复 `--core`。最终 `inspect` 的核心清单应按包实际对上，不凭文件名判断。不要用公开的测试标识或别人的 profile 安装到个人设备。

## 签名边界与安装

- 0.5.0 的装配器在 macOS 可选 `--codesign-identity "$IDENTITY"`。它签 Framework 和应用，先签核心 Framework 后记录其摘要。它**不配置**真机的 provisioning profile 或 entitlement；有代码签名不代表 IPA 已可安装。先查看相同版本源码和 `--help`，不要凭同名参数推断新旧行为一致。
- 通过用户已有的 Xcode / Apple 开发签名流程准备正式可侧载 IPA。核对签名身份、profile 的 App ID、Team、有效期、设备覆盖与 entitlements，验证最终应用及嵌套代码。需要 profile 时不能以关闭校验代替。安装前备份旧存档；不同 Team 或 Bundle ID 不能假定会原地覆盖旧应用或保留沙箱数据。
- **已知 0.5.0 包校验边界**：`shinki-pack verify` 拒绝带 `embedded.mobileprovision` 的 IPA，同时核对最终核心二进制摘要。用它核对未注入 profile 的装配产物；加入 profile 后分别做 Apple 平台检查，并对照装配回执核核心库摘要。如果后置签名工具改动核心二进制并造成摘要不符，停止，不能手改清单、跳过检查或宣称可用。优先在支持的平台流程中安排核心签名在摘要生成前，再验证最终核心未变；不能做到就报告打包器/签名链兼容性缺口。
- 在设备受信、配对并明确获准后，经 Xcode 的设备管理界面或 Apple Configurator 安装最终签名的 IPA。仅在系统要求且用户同意时开启 [Developer Mode](https://developer.apple.com/documentation/xcode/enabling-developer-mode-on-a-device)。安装后冷启动一次，核对预期核心是否出现在 Manager 并可加载；只有用户另行授权时才使用其游戏测试，否则可用自制样例或停在核心枚举验证。
- 若安装时拒绝，先保留安装错误和产物摘要，分查设备/架构、profile 授权、签名一致、bundle ID，再查核心摘要。不要自动卸载现有 App。

参考：[ShinkiEMU 移动端指南](https://project-shinkirou.github.io/zh-cn/shinkiemu/docs/mobile-guide/)、[0.5.0 打包源码](https://github.com/Project-Shinkirou/ShinkiEMU/blob/0.5.0/Source/Tools/shinki-emu-pack/main.rs)、[Apple Developer 文档](https://developer.apple.com/documentation/xcode/distributing-your-app-to-registered-devices)。
