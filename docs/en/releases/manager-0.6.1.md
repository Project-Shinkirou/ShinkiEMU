# ShinkiEMU Manager 0.6.1

**Check your cores before upgrading.** Manager now requires CoreKit ABI v4. Keep Manager 0.5.0 available for games that still depend on v3 cores. Install a matching v4 build for your platform separately. Legacy text plugins need to migrate to the Luau service API.

- On Windows, macOS and Linux, choose **Import PSP ISO** in the library to extract `PSP_GAME/USRDIR` into a new folder and scan it. The original ISO stays intact. This imports data for compatible engines and does not guarantee that every PSP game can run.
- Translation providers can handle in-place text and captions through separate services. Enable only extensions you trust.
- Remap keyboard and mouse inputs globally or per game. Bind virtual buttons to plugin actions.
- Customize portrait and landscape layouts separately. Android and Web track simultaneous button presses independently. Touches starting outside controls remain available to the game.

## 升级提示

本版只加载 CoreKit ABI v4 核心。升级前请确认所用核心已有对应平台的 v4 构建，仍依赖 v3 的游戏请保留 Manager 0.5.0。核心单独分发，旧文本插件需迁移到 Luau 服务 API。

Windows、macOS 和 Linux 游戏库新增「导入 PSP ISO」，将 `PSP_GAME/USRDIR` 解包到新目录并扫描，保留原镜像。游戏能否运行取决于引擎支持。

字幕与原位翻译可分别接入。键鼠映射支持全局设置和按游戏覆盖，虚拟按钮可绑定插件操作。横竖屏可以分别保存布局，Android 和 Web 支持多指同时按键。请只启用可信插件。
