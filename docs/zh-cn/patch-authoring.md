---
title: Luau 补丁编写与沙箱 API 指南
description: 面向汉化组与补丁作者的 ShinkiEMU 沙箱 Luau 补丁开发手册，涵盖包格式、安全边界、完整 ctx.* API、回执格式与投稿流程。
---

# Luau 补丁编写与沙箱 API 指南

本文面向视觉小说**汉化组、补丁制作者与引擎开发者**，完整介绍 ShinkiEMU 离线文件补丁引擎（`Source/Tools/shinki-emu-patch`）的脚本契约、沙箱规则、`ctx.*` API、回执格式与本地/线上发布流程。

---

## 一、为什么使用沙箱 Luau 补丁配方

传统 Windows 视觉小说汉化补丁通常依赖修改 `.exe`、注入 Hook DLL 或提供专用启动器，这在 macOS、Linux、Android、iOS 和 OpenHarmony 上无法运行，也容易带来安全隐患与版本误覆。ShinkiEMU 的离线补丁配方具备四项核心优势：

1. **一次编写，全平台通用**：补丁逻辑运行在宿主内置的沙箱 Luau VM 中，桌面端与移动端行为完全一致。
2. **不改写 Windows `.exe`**：仅转换资源归档、剧本、图片、字体或生成原生引擎可读的覆盖包与配置文件；宿主会强制拒绝创建新 `.exe` 或修改任何既有 `.exe` 的字节。
3. **哈希精准绑定原版发行**：在线配方通过 `releases` 声明原版文件的精确路径、大小与 SHA-256，运行前自动拦截版本不匹配的游戏目录。
4. **事务安全与一键还原**：支持输出到全新目录（完全不触碰原版目录），或执行带 SHA-256 备份与原子回滚的原位补丁（`--in-place`），事后可随时一键无损还原。

> [!NOTE]
> 本文介绍的是**离线文件补丁**（`shinki-emu-patch`），用于在启动前转换游戏资源文件。如果你要编写游戏运行中拦截对话的**运行时 Luau 文本扩展**，请使用 `shinki-emu-manager extension-*` 系列命令（详见 [CLI 参考](cli-reference.md#luau-运行时文本扩展管理)）。

---

## 二、补丁包格式与入口模块契约

### 1. 支持的封装形式

- **单文件 `.luau`**：适合纯转换脚本，或与同目录下的辅助 `.luau` 模块配合使用（通过 `ctx.load("common/helper.luau")` 加载）。
- **`.zip` 补丁包**：适合随配方附带公共模块或小型资源文件。解压与读取时执行以下硬性限制：
  - 归档根目录必须存在 **`patch.luau`**；
  - 压缩后 ZIP 体积 **≤ 64 MiB**；
  - 解压后总字节数 **≤ 1 GiB**；
  - 归档条目总数 **≤ 4096**；
  - 禁止符号链接、特殊文件、路径逃逸及大小写冲突的重复路径；
  - 包内非脚本资源通过只读根目录 `"package"` 访问。

### 2. 入口模块返回值契约

入口脚本必须返回一个 Luau table，字段要求如下：

```lua
return {
    id = "my-group.my-game.zh-hans",   -- 非空 ASCII/UTF-8 标识，不能含 NUL
    version = 1,                       -- 必须为正整数（> 0）
    title = "示例作品简体中文补丁",      -- 非空显示标题
    apply = function(ctx)
        -- 校验原版输入、转换并写出目标文件……
        return {
            plugin_id = "crysirror-qlie",            -- 必填：目标核心精确 plugin_id
            configuration = {                        -- 必填：键与值均为字符串的配置表
                font_locale = "zh-Hans",
            },
            required_capabilities = 0,               -- 可选：核心语义能力位掩码（默认 0）
        }
    end,
}
```

- `apply(ctx)` 返回表**只允许**包含 `plugin_id`、`configuration`、`required_capabilities` 三个字段，出现未知键会报错中止。
- `configuration` 的每个键与值都必须是字符串（布尔或数字配置也以字符串传递，例如 `"true"`，由 Manager 在激活对应核心后按核心 descriptor 类型校验）。

---

## 三、沙箱安全边界与限制

宿主在创建 Luau VM 时实施严格隔离（源码见 [`Source/Tools/shinki-emu-patch/src/vm.rs`](../../Source/Tools/shinki-emu-patch/src/vm.rs) 与 [`paths.rs`](../../Source/Tools/shinki-emu-patch/src/paths.rs)）：

| 维度 | 沙箱规则 |
|---|---|
| **可用标准库** | 仅开放 `table`、`string`、`math`、`utf8`、`bit32`、`buffer`、`coroutine`。 |
| **禁用全局符号** | 显式置 `nil` 移除：`print`、`warn`、`require`、`dofile`、`loadfile`、`os`、`io`、`package`、`debug`（避免绕过受控模块加载，也避免日志泄露游戏正文或密钥）。 |
| **内存与块上限** | Lua VM 堆内存上限 **`256 MiB`**；单次原生数据块（`buffer` 读写、编解码、加解密、哈希、解析与转换）上限 **`64 MiB`**；数值索引与偏移量必须为非负精确整数（`0 ..= 2^53 - 1`）。 |
| **路径规范** | 仅接受 `/` 分隔的规范相对路径；禁止反斜杠 `\`、冒号 `:`、NUL、控制字符、前导/尾随斜杠、`.`、`..`、尾随空格或句点，以及 Windows 保留设备名（`CON`/`PRN`/`AUX`/`NUL`/`COM1`–`COM9`/`LPT1`–`LPT9` 及其变体）。 |
| **文件系统隔离** | 基于 `cap-std` 句柄级能力访问：禁止目录符号链接/Windows Junction 穿越、禁止硬链接输出、禁止写入 `.shinki` 保留目录；输入根目录严格只读，输出仅限当前事务暂存区。 |
| **进程与网络** | 禁止启动子进程；禁止任意网络请求（仅允许受控且哈希校验的 `ctx.download`）。 |
| **`.exe` 不可变保护** | 写出回执时校验所有 `.exe` 文件：禁止新建源目录不存在的 `.exe`，禁止修改任何 `.exe` 字节（大小与 SHA-256 必须与源文件完全一致）；原位模式同时禁止删除既有 `.exe`。 |

---

## 四、完整 `ctx.*` API 参考

### 1. 文件 I/O

所有输入操作都需要指定只读根目录 `root`，合法值仅限：

- `"source"`：玩家选择的原版游戏目录；
- `"patch"`：用户提供的本地补丁输入目录（命令行未传 `--patch` 时默认同 `"source"`）；
- `"package"`：`.zip` 补丁包解压后的根目录（单文件 `.luau` 脚本调用会返回 `INVALID_REQUEST`）。

所有输出操作均作用于本次事务的隔离暂存区，成功完成后由宿主原子发布到新目录或提交到原位目录。

| 接口 | 签名与返回值 | 说明 |
|---|---|---|
| `ctx.open` | `ctx.open(root, path) -> Source` | 打开只读输入文件并计算记录其 SHA-256（写入最终回执）。同一输入若在读取期间内容发生变化会报 `INTEGRITY`。 |
| `Source:size` | `src:size() -> integer` | 返回文件字节长度。 |
| `Source:read` | `src:read(offset, length) -> buffer` | 从 `offset` 起读取 `length` 字节返回 Luau `buffer`（单次有界校验）。 |
| `Source:sha256` | `src:sha256() -> string` | 返回 64 位小写十六进制 SHA-256 字符串。 |
| `ctx.exists` | `ctx.exists(root, path) -> boolean` | 判断普通文件或目录是否存在（特殊文件报错）。 |
| `ctx.list` | `ctx.list(root, path) -> { Entry, ... }` | 枚举目录（`path == ""` 表示根目录），返回按 `name` 排序的数组，每项为 `{ name = string, kind = "file" \| "directory" \| "link", size = integer }`。根目录自动隐藏 `.shinki`。 |
| `ctx.create` | `ctx.create(path) -> Output` | 独占创建新输出文件（父目录须已存在）；目标已存在时报 `OUTPUT_EXISTS`。 |
| `ctx.edit` | `ctx.edit(path) -> Output` | 打开暂存区内已存在的输出文件进行读写。 |
| `Output:size` | `out:size() -> integer` | 返回当前输出文件长度。 |
| `Output:read` | `out:read(offset, length) -> buffer` | 读取暂存区输出文件片段。 |
| `Output:write` | `out:write(offset, buf)` | 在 `offset` 处写入 Luau `buffer`。 |
| `Output:truncate` | `out:truncate(length)` | 将输出文件截断或扩展至指定字节长度。 |
| `Output:close` | `out:close()` | 刷盘并关闭输出句柄（脚本正常返回后宿主也会统一关闭全部打开的输出句柄）。 |
| `ctx.copy` | `ctx.copy(root, src_path, dst_path)` | 在原生层流式复制大文件并记录源文件 SHA-256，不占用 Lua VM 堆内存（`dst_path` 父目录须先创建或直接位于根目录，目标已存在时报 `OUTPUT_EXISTS`）。 |
| `ctx.mkdir` | `ctx.mkdir(path)` | 在输出暂存区递归创建普通目录（已存在时幂等成功）。 |
| `ctx.remove` | `ctx.remove(path)` | 删除输出暂存区中的普通文件（不可删除目录或链接）。 |
| `ctx.rename` | `ctx.rename(from, to)` | 原子无覆盖重命名输出文件（目标已存在时报 `OUTPUT_EXISTS`）。 |

### 2. 模块加载、进度与诊断控制

| 接口 | 签名与返回值 | 说明 |
|---|---|---|
| `ctx.load` | `ctx.load(path) -> any` | 以纯文本模式加载脚本所在目录（或 ZIP 包内）的相对 `.luau` 模块，返回其求值结果。结果会被缓存、防循环加载，且模块 SHA-256 会记录到回执 `scripts` 字段。 |
| `ctx.progress` | `ctx.progress(phase, completed, total?)` | 向界面或 stderr 上报阶段与进度（`total` 可省略或传 `nil`）。**严禁在 `phase` 中拼入游戏正文、路径隐私或解密密钥。** |
| `ctx.check` | `ctx.check(label, passed, detail?)` | 发出结构化校验事件（`label` ≤ 256 B，`detail` ≤ 2048 B）。若 `passed` 为 `false`，立即以 `UNSUPPORTED_INPUT` 终止执行并显示 `detail`（为空时显示 `label`）。 |
| `ctx.check_cancelled` | `ctx.check_cancelled()` | 主动检查取消标志（VM 指令钩子与原生 I/O 也会自动定期检查取消）。 |
| `ctx.fail` | `ctx.fail(code, message)` | 以指定的 12 个标准错误码之一中止补丁执行并触发自动回滚。 |

`ctx.fail(code, message)` 允许传入的 **12 个错误码**（对应宿主错误前缀 `SHINKI_EMU_PATCH_<CODE>`）：

| 错误码 | 适用场景 |
|---|---|
| `INVALID_REQUEST` | 参数格式非法、调用方输入配置有误 |
| `UNSUPPORTED_INPUT` | 原版文件版本不受支持或结构不符合预期 |
| `OUTPUT_EXISTS` | 目标输出文件或目录已存在冲突 |
| `PATH` | 非法相对路径、禁止字符或越界成员路径 |
| `BOUNDS` | 超过字节/条目/尺寸边界 |
| `MEMORY` | 内存预算或缓冲区分配超限 |
| `CODEC` | 压缩流、加密块、编码或数据格式解析失败 |
| `INTEGRITY` | 哈希校验失败或输入文件在转换期间发生变更 |
| `CANCELLED` | 用户取消操作 |
| `SCRIPT` | 配方逻辑或返回值契约错误 |
| `IO` | 文件或网络 I/O 错误 |
| `PUBLISH` | 事务提交或发布失败 |

> [!TIP]
> 除上述 12 个可由脚本主动抛出的错误码外，宿主在特定场景还会生成 `RELEASE_MISMATCH`、`CHANGED`、`TRANSFORM_CORE_MISSING`、`TRANSFORM_UNSUPPORTED`、`TRANSFORM_FAILED` 五种内部诊断码（均带 `SHINKI_EMU_PATCH_` 前缀），便于定位发行指纹不匹配、文件被外部篡改或核心转换扩展异常。

### 3. 原生核心转换（`ctx.transform`）

```lua
local out_buf = ctx.transform(operation, input_buf, args_table?)
```

- 通过宿主将任务派发到已选核心的 owner 线程，调用其可选 C ABI 扩展 `shinki.emu.patch_transform` v1。
- **`operation`**：1–64 字节可打印非空白 ASCII 字符串，由对应核心定义操作名。
- **`input_buf` / 返回值**：均为 Luau `buffer`，输入与输出各自上限 **`64 MiB`**。
- **`args_table`**：可选 Lua 表，宿主会将其编码为 **≤ 1 MiB** 的 UTF-8 JSON 对象（省略或传 `nil` 时发送 `{}`）。
- 核心只会收到原始字节与 JSON 参数，无法接触游戏目录路径或可写文件句柄；命令行测试时须通过 `--core <PLUGIN-ID>` 指定已安装核心。

### 4. 受控哈希校验下载（`ctx.download`）

```lua
local src = ctx.download(url, sha256, size)  -- 返回只读 Source 句柄
```

- **HTTPS 强制约束**：`url` 必须为不含用户名/密码的 `https://` 地址；重定向最多跟随 10 次，且每一跳都必须保持 HTTPS。
- **大小与哈希强校验**：`size` 须在 `1 B ..= 1 GiB` 之间，`sha256` 须为 64 位十六进制。响应流一旦超出声明大小会立即断流并删除临时文件。
- **在线目录白名单**：通过 `shinki-metadata` 发布的在线配方调用 `ctx.download` 时，所请求的 `(url, sha256, size)` **必须逐项预先声明**在补丁元数据的 `downloads` 数组中，否则报 `INVALID_REQUEST`；`downloads` 为空即完全禁止联网。
- **安全缓存**：校验通过的文件原子落盘至 `<game>/.shinki/patch/<lowercase-sha256>.bin`，并记入回执输入清单；后续命中缓存时仍会重算大小与 SHA-256，防止本地缓存被篡改。

### 5. 内置原生工具库

所有工具函数均在原生层执行并支持大块分段取消检查，单次输入/输出受 `64 MiB` 上限约束：

#### `ctx.codec`（压缩与解压）

| 函数 | 签名 | 说明 |
|---|---|---|
| `ctx.codec.inflate` | `(buf, expected) -> buffer` | 解压单条完整 zlib 流，要求输出恰好等于 `expected` 字节且无尾随垃圾字节。 |
| `ctx.codec.inflate_prefix` | `(buf, expected) -> (buffer, consumed)` | 从 `buf` 开头解压精确长度的 zlib 流，同时返回实际消耗的输入字节数 `consumed`。 |
| `ctx.codec.inflate_bounded` | `(buf, limit) -> buffer` | 解压长度未知的完整单条 zlib 流，实际输出不超过 `limit` 且拒绝截断与尾随字节。 |
| `ctx.codec.deflate` | `(buf) -> buffer` | 标准 zlib 压缩，返回压缩后 `buffer`。 |
| `ctx.codec.aplib` | `(buf, expected) -> buffer` | 原始 aPLib 解压，要求存在终止符、耗尽全部输入且输出恰好等于 `expected`。 |

#### `ctx.crypto`（经典容器加解密）

| 函数 | 签名 | 说明 |
|---|---|---|
| `ctx.crypto.blowfish` | `(buf, key, decrypt) -> buffer` | 大端 ECB 无填充 Blowfish；`buf` 长度须为 8 字节倍数，`key` 长度 4..=56 字节。 |
| `ctx.crypto.newdes` | `(buf, key, decrypt) -> buffer` | Robert Scott NewDES 置换；`key` 须为 15 字节，末尾不足 8 字节的残块按原容器惯例原样保留。 |
| `ctx.crypto.rc4` | `(buf, key, skip) -> buffer` | RC4 流密码；`key` 长度 1..=256 字节，可先丢弃前 `skip` 字节密钥流。 |

#### `ctx.hash`（摘要与校验和）

| 函数 | 签名 | 返回值 |
|---|---|---|
| `ctx.hash.sha256` | `(buf) -> string` | 64 位小写十六进制字符串 |
| `ctx.hash.md5` | `(buf) -> string` | 32 位小写十六进制字符串 |
| `ctx.hash.crc32` | `(buf) -> integer` | IEEE CRC-32 无符号 32 位整数 |
| `ctx.hash.crc16_ibm` | `(buf) -> integer` | CRC-16/IBM（多项式 `0xA001`）无符号整数 |

#### `ctx.encoding`（严格字符集编解码）

| 函数 | 签名 | 支持的 `encoding` 名称 |
|---|---|---|
| `ctx.encoding.decode` | `(buf, encoding) -> string` | `"utf8"`、`"utf16le"`、`"cp932"`、`"gbk"` |
| `ctx.encoding.encode` | `(str, encoding) -> buffer` | `"utf8"`、`"utf16le"`、`"cp932"`、`"gbk"` |

采用**严格无替换模式**：遇到非法字节序列、奇数长度 UTF-16LE、孤立代理项或目标编码无法表示的字符时直接报 `CODEC`，绝不静默插入 `U+FFFD`。

#### `ctx.json` 与 `ctx.toml`

- `ctx.json.decode(str) -> any` / `ctx.json.encode(value) -> string`
- `ctx.toml.decode(str) -> table` / `ctx.toml.encode(table) -> string`（根必须为 table；解码前自动执行 token/值内存上限预检）
- 两者解析错误仅上报行/列/字节偏移，不回显原始文本内容，避免隐私或剧本泄漏。

#### `ctx.image`（图像编解码）

- `ctx.image.decode(buf) -> { width = integer, height = integer, rgba = buffer }`（支持 PNG/JPEG/WebP/BMP 等内置格式，解码为紧密 RGBA8）
- `ctx.image.png(width, height, rgba_buf) -> buffer`（将 RGBA8 像素编码为 PNG 字节流）

#### `ctx.pickle`（纯数据安全 Python Pickle 桥）

专用于处理 Ren'Py 等引擎的二进制 Pickle 数据（仅接受二进制协议 **2..=5**，拒绝文本协议 0/1、任意对象构造、`bytearray`/带外缓冲及容器 memo 别名；硬预算：≤ 500,000 节点、≤ 250,000 memo、深度 ≤ 64、≤ 2,000,000 opcode、单个原子 ≤ 1 MiB、累计 256 MiB 内存包络）：

- `ctx.pickle.decode(buf) -> tagged_node`：解码为带类型标签的纯数据树，节点形如 `{ kind = "none" }`、`{ kind = "bool"|"float"|"string"|"bytes", value = ... }`、`{ kind = "int", value = "<decimal-string>" }`、`{ kind = "list"|"tuple"|"set"|"frozenset", items = { ... } }`、`{ kind = "dict", entries = { { key = ..., value = ... }, ... } }`。
- `ctx.pickle.strings(buf) -> { string, ... }`：非求值字节流扫描，按 opcode 顺序返回全部内联二进制 Unicode 字符串字面量（可用于安全检查包含自定义 AST 类的 `.rpyc` 而不执行任何构造）。
- `ctx.pickle.encode(tagged_node) -> buffer`：将同样结构的标签树重新编码为二进制 Pickle。

---

## 五、`required_capabilities` 能力位与回执格式

### 1. `required_capabilities` 掩码

如果补丁生成了需要核心特定语义支持的产物（例如离线内嵌译文或鉴赏布局裁剪），请在返回的 `profile` 中声明按位或组合的 `required_capabilities`，不要用核心版本号字符串做判断：

| 常量 | 数值 | 要求核心具备的能力 |
|---|---|---|
| `CAP_NATIVE_SCRIPT_IDENTITY` | `64` | 校验转换脚本 hash，隔离转换版的存档与既读命名空间 |
| `CAP_CONFIGURED_FONT_PRIORITY` | `128` | 配置的字体优先于脚本或存档状态中的默认字体（含 ruby 与 UI） |
| `CAP_NATIVE_EMBEDDED_TEXT` | `256` | 原生 SC 显示指令支持内嵌 Unicode 译文（Musica 配方） |
| `CAP_NATIVE_NAME_RESOURCES` | `512` | 从原生 SC 读取姓名常量，缺失时只读回退原版 EXE |
| `CAP_AUTHORED_GALLERY_CLIP` | `1024` | 支持按逻辑矩形裁剪鉴赏布局图层 |

Manager 加载补丁时会核对引擎家族和必需能力。 同时依赖嵌入文本和名称资源的 Musica 配方仍需 `256 | 512 = 768`。 《樱花，萌放》转换后使用原生 GBK 数据，同属 FVP 的核心可按自身支持的配置启动。此转换不强制要求 RFVP 的脚本身份识别和字体优先级能力（64 和 128）。

### 2. 输出回执（`shinki.emu.file_patch.v1`）

补丁成功发布后，宿主自动生成回执文件：

- **新目录模式**：`<output>/shinki-patch-result.json`
- **原位模式**：`<game>/.shinki/patch-result.json`

```json
{
  "schema": "shinki.emu.file_patch.v1",
  "recipe": { "id": "qlie-overlay-local", "version": 1 },
  "scripts": [{ "path": "qlie-overlay-local.luau", "sha256": "..." }],
  "inputs": [{ "root": "source", "path": "GameData/data0.pack", "sha256": "..." }],
  "outputs": [{ "path": "GameData/zz-shinki-translation.pack", "size": 123456, "sha256": "..." }],
  "profile": {
    "plugin_id": "crysirror-qlie",
    "configuration": { "font_locale": "zh-Hans" }
  }
}
```

当 `required_capabilities` 为 `0` 时，回执会自动省略该字段。Manager 导入补丁目录时会读取此回执，并在显式配置或启动时对照核心真实 descriptor 校验能力与配置类型。

### 3. 原位备份清单（`shinki.emu.patch_backup.v1`）

原位补丁（`--in-place`）在替换任何文件前，会先在 `<game>/.shinki/backup/<backup-id>/` 保存所有被修改/移除的原文件副本，并写出 `manifest.json`：

```json
{
  "schema": "shinki.emu.patch_backup.v1",
  "recipe_id": "my-group.my-game.zh-hans",
  "created_utc": "2026-01-01T00:00:00Z",
  "entries": [
    {
      "relpath": "GameData/zz-shinki-translation.pack",
      "original_sha256": "absent",
      "new_sha256": "<64-hex>"
    },
    {
      "relpath": ".shinki/patch-result.json",
      "original_sha256": "absent",
      "new_sha256": "<64-hex>"
    }
  ],
  "created_directories": []
}
```

执行 `restore` 时，宿主会先逐项核验当前游戏目录中所有已打补丁文件的 SHA-256（确认未被外部修改，否则报 `CHANGED`）以及备份文件完整性（否则报 `INTEGRITY`），再原子换回原文件并清理新建的空目录。

---

## 六、实战示例与仓库参考配方导读

### 1. 最小完整 Luau 配方示例

下面的示例演示如何验证原版数据文件哈希、流式复制原版资源、将 UTF-8 补丁文本转码写入新目录，并返回目标核心配置：

```lua
return {
    id = "example.minimal-overlay",
    version = 1,
    title = "最小文本覆盖补丁示例",
    apply = function(ctx)
        -- 1. 打开并校验原版核心数据文件指纹
        local expected = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        local base = ctx.open("source", "data.bin")
        ctx.check("校验原版 data.bin", base:sha256() == expected,
            "游戏目录与目标日文原版不匹配")

        -- 2. 流式复制原版大文件到输出目录
        ctx.progress("复制原版资源", 0, 2)
        ctx.copy("source", "data.bin", "data.bin")

        -- 3. 读取补丁包内 UTF-8 文本，转为 UTF-16LE 并写出到新目录
        ctx.progress("生成中文资源", 1, 2)
        local raw = ctx.open("patch", "script_zh.txt")
        local text = ctx.encoding.decode(raw:read(0, raw:size()), "utf8")
        local encoded = ctx.encoding.encode(text, "utf16le")

        ctx.mkdir("patch")
        local out = ctx.create("patch/script.bin")
        local bom = buffer.create(2)
        buffer.writeu16(bom, 0, 0xfeff)
        out:write(0, bom)
        out:write(2, encoded)
        out:close()

        ctx.progress("完成", 2, 2)
        return {
            plugin_id = "crysirror-qlie",
            configuration = { font_locale = "zh-Hans" },
        }
    end,
}
```

### 2. 真实配方导读：`qlie-overlay-local.luau`

仓库内置的 [`Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau`](../../Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau) 是一份贴近实际汉化场景的完整参考实现，值得逐段借鉴：

1. **输入清单与指纹强校验**（L253–273）：用 `ctx.open("patch", "release.json")` 读取并限制清单体积（≤ 16 KiB），经 `ctx.json.decode` 解析目录、原版主包名与 64 位 SHA-256；再校验原版归档的 `FilePackVer1.0/2.0/3.0/3.1` 页脚签名与索引边界。
2. **挂载顺序防遮蔽校验**（L275–284）：遍历 `ctx.list("source", directory)`，利用 CrySirror 按小写字典序最后挂载覆盖包的规则，确保原版包名均小于 `zz-shinki-translation.pack`。
3. **跨模块复用与编码转换**（L124–246）：当输入是 Silvana 汉化启动器时，通过 `ctx.load("common/silvana_vfs.luau")` 复用虚拟文件系统解析器，按 `gbk_paths` 与启发式规则（`has_gbk_as_cp932`）用 `ctx.encoding.decode`/`encode` 将 GBK/CP932 剧本统一转为带 BOM 的 UTF-16LE，直接封装出纯资源 `FilePackVer3.1` / `1.0` 覆盖包——**全程不执行或复制汉化启动器代码**。
4. **最小必要复制与配置输出**（L299–333）：通过 `ctx.load("common/copy.luau")` 和 `ctx.copy` 保留原版分卷、`key.fkey`、可选原版 `.exe` 与 `movie` 目录，最终返回 `plugin_id = "crysirror-qlie"` 以及 `font_locale = "zh-Hans"`（Silvana 路径同时开启 `mixed_resource_names = "true"`）。

---

## 七、本地测试与投稿至 `shinki-metadata`

### 1. 使用 Manager CLI 本地调试

在桌面端（支持新目录、原位覆盖、回滚与目录列举，完整参数见 [CLI 参考](cli-reference.md#patch)）：

```sh
# 1. 查看本地 metadata 目录中的已收录补丁（NDJSON，不执行脚本）
shinki-emu-manager patch list

# 2. 新目录模式运行（推荐开发阶段首选）
shinki-emu-manager patch apply \
  --script my-patch.luau \
  --source C:/Games/OriginalGame \
  --patch C:/Work/TranslationFiles \
  --output C:/Games/TranslatedGame

# 3. 若配方调用了 ctx.transform，额外通过 --core 传入已安装核心的 plugin_id
shinki-emu-manager patch apply \
  --script my-patch.luau \
  --source C:/Games/OriginalGame \
  --core shinki.emu.musica \
  --output C:/Games/TranslatedGame

# 4. 测试原位模式与一键还原（请务必在原版目录的独立副本上测试）
shinki-emu-manager patch apply --script my-patch.luau --source C:/Temp/GameCopy --patch C:/Work/TranslationFiles --in-place
shinki-emu-manager patch restore --game C:/Temp/GameCopy
```

### 2. 无窗口出帧回归验证

补丁产出新目录后，建议直接配合 `shinki-emu-headless run` 对补丁后的目录做真实核心启动与中文渲染验证（确认不缺字、不崩溃、回执配置有效）。

### 3. 提交至官方补丁目录

验证通过并确认汉化文本与素材的分发授权后，前往 [`shinki-metadata` Luau 补丁投稿表单](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml) 提交审核。关于 `releases` 发行版指纹、`downloads` 声明、中英文摘要要求以及维护者 `patch:accepted` Intake 审查流程，请阅读 [元数据与补丁贡献](metadata.md#二编写与投稿-luau-补丁)。
