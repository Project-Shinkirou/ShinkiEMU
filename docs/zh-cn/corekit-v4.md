# ShinkiEMU CoreKit v4 构建与迁移指南

新核心可先阅读[共享运行时选型与接入](shared-runtime.md)，按需使用 CoreKit 的纹理驻留、资源缓存和异步文本接口。

Manager、CoreKit 和各核心生产者分别维护独立仓库。当前 Manager 使用 CoreKit ABI v4 布局 2（`53484b4900040002`）。使用 v3 或早期 v4 布局的核心需要重新构建。请使用单独的数据目录测试，保留原游戏和存档。

## 本地构建

Manager 通过 Cargo.lock 固定 CoreKit 和 RoukakuEngine。单独构建核心时，按生产者要求准备同级 CoreKit 目录，版本与 Manager 的 Cargo.toml 一致。

~~~powershell
$repos = (Resolve-Path ..).Path
cargo build --locked -p shinki-emu-manager -p shinki-emu-headless
cargo build --locked --manifest-path "$repos/Lucifen/Cargo.toml" -p shinki-emu-core-shinki-emu-lucifen
cargo +stable build --locked --release --manifest-path "$repos/CrySirror/Cargo.toml" -p crysirror-shinkiemu
~~~

NP2kai 和 PPSSPP 的构建命令分别在生产者的 shinki/README.md。PPSSPP 需要匹配的系统资源。保持 CoreKit 生成头文件与 Rust ABI 一致。不要把测试路径或临时依赖写入正式发布配置。

## 加载与扩展

1. Manager 从已校验的包读取目标、家族和实现 ID。已知家族按元数据发现。多实现模块在静态目录中声明逻辑 ID 和各自的函数表。
2. 宿主查询模块并检查布局标识。按选中的实现绑定支持的扩展，调用一次 open。额外探测是可选操作。所选核心在打开时完成最终内容校验。
3. 会话操作包括 open、input、state、cancel、close。描述和扩展发现属于模块接口。可选服务包括软件帧、控制、音频、字幕、GPU 场景、资源超分和回调。详见 CoreKit 仓库的 ABI-v4.md 和生成头文件。
4. 关闭时撤销未完成的调用并释放会话。帧租约由消费者在真正用完后归还。扩展作者不持有宿主对象或跨 Worker 的指针。

## Luau 扩展

只启用信任的来源。启用后可使用核心公开的回调。脚本返回导出函数表，可选的 on_open 在会话开始时执行。下面的示例使用 Lucifen 的可用性判断。正常的 false 是有效数据。

~~~lua
return {
    on_open = function(config)
        if core.can_save then
            local available = core.can_save()
            assert(type(available) == "boolean")
        end
    end,
}
~~~

core.open_save_menu() 只请求打开原生选槽界面。核心检查当前位置能否执行。等待嵌套调用期间只开放无副作用的回调。状态发生变化后以核心执行时的判断为准。回调收到成功状态不代表完成了存档写入。

初次安装默认关闭。更新保留已启用或停用状态，启用和更新在下一次会话生效。禁用使已有激活代次失效，不能撤销已经执行的动作。脚本资源仅开放包内有界 UTF-8 数据。文件补丁另有独立的事务与恢复日志。

~~~powershell
shinki-emu-manager extension-install demo ./demo.luau
shinki-emu-manager extension-install demo ./demo.zip
shinki-emu-manager extension-fetch demo https://example.org/extensions/catalog.json
shinki-emu-manager extension-from-core demo ./installed/core
shinki-emu-manager extension-enable demo true
shinki-emu-manager extension-list
~~~

ZIP 根目录的 extension.json 使用下列格式，脚本通过 resources["names.json"] 读取附带的文本资源。

~~~json
{"api":1,"id":"demo","entry":"main.luau"}
~~~

在线目录采用以下结构。示例域名与摘要为占位值，实际文件使用 64 位十六进制 SHA-256。资源位于同一 HTTPS 来源。

~~~json
{"schema":"shinki.emu.extensions.v1","entries":[{"id":"demo","url":"demo.zip","sha256":"<sha256>"}]}
~~~

随核心分发的包要在受校验文件表内放置 extensions/demo.zip。Web 生产者还需在 web.json 的 extensions 数组列出 demo。在 Web 的 Luau 对话框导入或安装后单独勾选启用。Web 支持会话启动回调和字幕翻译服务。原位替换仍需要核心与宿主协商。

## 平台与验证

Windows 使用 Manager 的 headless 子命令，从隔离副本运行游戏。静态 Web 使用 Platforms/Web/web.py 构建，并在本地 HTTP 站点测试。桌面和网页复用 Manager 域逻辑，Web 适配浏览器读写、Worker、音频和呈现。Lucifen 与 NP2kai 共用 CoreKit 的 Emscripten 会话适配。运行说明见 [Web 构建指南](../../Platforms/Web/README.md)。

软件帧、宿主 GPU 和可选资源超分按能力使用。PPSSPP 首轮仅使用软件渲染。CrySirror 的逻辑实现目录验证与实际游戏覆盖分别记录。发布前需固定依赖，验证各目标平台的正式包，并记录真实游戏的启动和渲染结果。

## 文本服务插件迁移

旧的顶层文本函数和 on_text 不再执行。保留原文件，创建新 ZIP 并将声明写入根目录 extension.json。文件补丁的 apply(ctx) 不受影响。

~~~json
{"api":2,"id":"local-lines","entry":"main.luau","provides":{"shinki.emu.async_text@1":"translate"}}
~~~

main.luau 示例

~~~lua
return {
    translate = function(batch, config)
        local result = {}
        for _, item in ipairs(batch.items) do
            local line = item.text
            if services["dictionary@1"] then
                line = services["dictionary@1"]({text = line}) or line
            end
            result[item.id] = line
        end
        return result
    end
}
~~~

每条输入包含字符串 id、数字 kind 和原文 text。kind 为 1、2、3 时分别表示正文、说话人和选项。结果表必须恰好包含每个输入 ID。不要将 ID 转为浮点数。保留原文时也要返回对应值。脚本负责决定是否调用词典、模型或校正插件。需要在线翻译时可使用 `core["host.translate"]({text = item.text, speaker = item.speaker, kind = item.kind})`。用户凭据由宿主管理。

每个服务仅启用一个外部提供者。同名冲突会拒绝分派。未选择外部翻译服务时使用共享的 translation.luau。禁用立即停止输出，重新启用从下次会话生效。嵌套服务最多八层，不允许循环调用。

## 游戏触摸和返回

原生 Core 可以通过 `extension("shinki.emu.input", 1)` 返回只读的 `InputV1` 表。
表头使用 `Header::of::<InputV1>()`，基础 ABI 仍为 v4。启用 SDK 的 `runtime` 功能后，
可从 `shinki_emu_sdk::input` 导入扩展类型。旧宿主仍走 `CoreApi.input`，请保留原有键鼠处理。

| mode | 游戏区域的触摸输入 |
| --- | --- |
| `INPUT_LEGACY` | 沿用鼠标模拟，可单独接入返回 |
| `INPUT_CONTACT` | 接收独立触点的按下、移动、抬起、取消。坐标为 displayed 帧像素 |
| `INPUT_GESTURE` | 抬起时接收轻点或上滑 |
| `INPUT_ACTION` | 将轻点、上滑映射到 tap、swipe_up 中的动作编号，0 表示不绑定 |

Manager 只投递所选层级。手指按下时确定归属，移出虚拟按键也不会转交游戏。
上滑距离须超过 36 个逻辑像素。轻点要求在 500 毫秒内抬起且移动不超过 12 个逻辑像素。
设置 `PREFER_TOUCH` 可默认隐藏按键。游戏右上角的加减按钮可在当前会话切换显示，XY 仍可编辑布局。

设置 `HANDLE_BACK` 后，宿主界面优先处理返回。游戏收到 `INPUT_BACK` 时，接受请求就将
`handled` 写为 1，否则保持 0。未消费的 Android Back 打开宿主菜单，未消费的 Esc 继续按原键派发。
回调在会话线程中执行，只排队，不推进游戏。

## 屏幕按键

游戏内选择 XY 进入编辑。加号添加按键，选中后拖动可改变位置。循环箭头切换绑定，± 调整大小，◐ 调整透明度，◎ 添加左摇杆，上箭头添加上滑打开菜单的专用区域，减号删除选中项。可删除全部控件。勾号结束编辑。当前布局随全局输入映射保存。

## 插件设置

在 ZIP 根目录放置 UTF-8 的 settings.json。Manager 在实时翻译页面复用配置表单，读取已启用扩展的声明。设置保存为插件自身的配置，重开游戏后使用新的配置值。描述文件支持布尔、枚举与字符串字段，禁止在其中存储模型服务密钥。

~~~json
[
  {"id":"names","type":"bool","label":"翻译姓名","default":true},
  {"id":"style","type":"enum","label":"语气","default":"natural",
   "options":[{"value":"natural","label":"自然"},{"value":"formal","label":"正式"}]}
]
~~~

组合调用通过 services 表按服务及版本选择处理器。插件调用栈最多八层，宿主拒绝同一插件递归进入。调用失败时原位替换保留原文。插件禁用后重启前不会恢复挂起调用。

## 字幕与翻译

字幕 v2 沿用 CaptionV1 函数签名，服务目录版本为 2。使用稳定的字符串 ID 与修订号区分内容，用序号区分可见范围。预览阶段只显示。提交时只翻译缺失的内容。清空可见条目传递空 lines 数组。history 或 screen 为 true 时不向当前剧情上下文添加文本。旧版纯文本字幕仍可独立使用版本 1。

~~~json
{"history":true,"lines":[{"id":"9","revision":0,"speaker":"遥","text":"こんにちは。"}]}
~~~

官方插件会为多项请求使用结构化翻译。模型输出必须包含 translations 数组，每项保留原始字符串 id，text 保存译文。自定义兼容端点使用 JSON 提示词和相同的响应校验。校验失败保留原文。

### 触点与布局

横屏、竖屏分别保留一份全局布局。竖屏在第一次单独编辑前沿用横屏位置，删除最后一个按钮后保存明确的空列表。虚拟控件只捕获从自身开始的触摸，游戏区的滑动仍由核心处理。Android 在游玩时使用附着于当前 Activity 的透明子窗口分发触点，编辑和打开菜单时移除窗口。无需悬浮窗权限。

在按键映射中，键盘字母、方向键、确认和常用鼠标键都可重新绑定到键盘目标。无覆盖时保留原始输入。设置全局规则或按游戏覆盖，重置映射会清除键鼠覆盖。

### 插件操作

在新版扩展包的 provides 中声明 `"action.panel@1":"show"`，并在脚本返回的表中实现 `show(input, config)`。已启用的操作可用虚拟按键的循环绑定按钮选取。操作名只能使用 ASCII 字母、数字、点、连字符和下划线，最长 64 字节。同名服务只能启用一个提供者。按下按钮时触发一次，抬手不会再次执行。只有当前核心已注册的回调可用。
