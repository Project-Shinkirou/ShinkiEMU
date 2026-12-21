# OpenHarmony：HAP 装配、签名、安装

以 0-core Manager HAP 的 `inspect` 目标为准。公开 0.5.0 是 ARM64 test-signed HAP；选择 `aarch64-unknown-linux-ohos` 核心，不把模拟器包或 Android ARM64 ZIP 当成真机包。原有测试签名不会自动覆盖新组装内容。准备与设备 SDK 匹配的 DevEco / OpenHarmony 工具链、Java、`hap-sign-tool.jar`、用户自己的 keystore / key alias、应用证书和匹配 bundle name、设备信任范围的 debug/release profile。先从用户指定的 SDK 确认具体版本，不假定所有 HarmonyOS 设备支持同一 HAP。

## 本地装配与签名

从 Manager 匹配版本构建 `shinki-pack`。先 `inspect`、`verify` 基础包。以下为 Bash 变量示例；PowerShell 对应使用 `$env:变量名`，或按本机实际 shell 转写。运行前确认当前工具帮助存在这八个签名参数。本机通过受控凭据输入提供变量值；不把真实口令加入脚本、命令文本、聊天、日志或 Git，避免 shell trace；当前 CLI 会在本机进程参数传递口令，只在信任的机器运行，不能给出安全输入渠道就停下让用户本地输入。

~~~sh
"$PACK" assemble --base ./manager-base.hap --core ./core-ohos-arm64.zip \
  --out ./manager-signed.hap --ohos-sign-tool "$HAP_SIGN_TOOL" \
  --ohos-java "$JAVA_BIN" --ohos-keystore "$OH_KEYSTORE" \
  --ohos-keystore-pwd "$OH_KEYSTORE_PWD" --ohos-key-alias "$OH_KEY_ALIAS" \
  --ohos-key-pwd "$OH_KEY_PWD" --ohos-cert "$OH_CERT" --ohos-profile "$OH_PROFILE"
"$PACK" inspect ./manager-signed.hap
"$PACK" verify ./manager-signed.hap
~~~

用本版签名工具验证最终 HAP；0.5.0 的集成装配签名路径内已运行 `hap-sign-tool verify-app`。`shinki-pack verify` 自身是项目包清单、归档路径与哈希验证，不能证明真机接受。不带签名参数导出的只是装配产物，不能作为可安装交付。

## 侧载与验收

~~~sh
hdc list targets
hdc -t "$AUTHORIZED_DEVICE" install ./manager-signed.hap
~~~

先确认是用户选定的设备，并核 profile、设备调试授权和 SDK/API。更新时核 bundle name 与旧签名能否兼容；失败不自动卸载、不清数据或更改信任配置。安装后冷启动核对 Manager 中的核心清单、实际加载及初始日志。仅在用户允许时用不受保护的自制样例进一步测试；未测试的游戏保留「未验证」。

参考：[ShinkiEMU 移动端指南](https://project-shinkirou.github.io/zh-cn/shinkiemu/docs/mobile-guide/)、[0.5.0 签名参数源码](https://github.com/Project-Shinkirou/ShinkiEMU/blob/0.5.0/Source/Tools/shinki-emu-pack/signing.rs)、[官方 hdc 文档](https://developer.huawei.com/consumer/en/doc/harmonyos-guides/hdc/)。
