---
title: Luau パッチ作成・サンドボックス API ガイド
description: 翻訳チームやパッチ作者向けの ShinkiEMU サンドボックス Luau パッチ開発リファレンス。パッケージ形式、セキュリティ境界、全 ctx.* API、レシート仕様、投稿手順を網羅します。
---

# Luau パッチ作成・サンドボックス API ガイド

本ガイドは、ビジュアルノベルの**翻訳チーム、パッチ作者、エンジン開発者**を対象に、ShinkiEMU のオフラインファイルパッチエンジン（`Source/Tools/shinki-emu-patch`）のスクリプト契約、サンドボックス規則、`ctx.*` API、出力レシート形式、ローカル検証から公式カタログ投稿までの手順を説明します。

---

## 1. サンドボックス Luau パッチレシピを使う理由

従来の Windows 向けビジュアルノベル翻訳パッチは、`.exe` の書き換えやフック DLL 注入、専用ランチャーに依存することが多く、macOS・Linux・Android・iOS・OpenHarmony では動作しないうえ、セキュリティリスクや別バージョンへの誤適用も招きます。ShinkiEMU のオフラインパッチレシピには 4 つの利点があります。

1. **一度書けば全プラットフォームで動作**：パッチ処理はホスト内蔵のサンドボックス Luau VM 上で実行され、デスクトップでもモバイルでも同じ結果を得られます。
2. **Windows `.exe` を改変しない**：リソースアーカイブ・シナリオ・画像・フォントの変換や、ネイティブコアが直接読めるオーバーレイ・設定の生成のみを行います。ホストは新規 `.exe` の作成および既存 `.exe` バイト列の変更を強制的に拒否します。
3. **ハッシュによる原版リリースの厳密な紐付け**：オンラインレシピは `releases` で原版ファイルの正確なパス・サイズ・SHA-256 を宣言し、別バージョンのゲームフォルダーへの適用を事前に防ぎます。
4. **トランザクション保護とワンクリック復元**：元のゲームに一切触れない「新規フォルダー出力」のほか、SHA-256 バックアップと原子的ロールバックを備えた上書きモード（`--in-place`）に対応し、いつでも元の状態へ復元できます。

> [!NOTE]
> 本ガイドで扱うのは、起動前にゲームファイルを変換する**オフラインファイルパッチ**（`shinki-emu-patch`）です。ゲーム実行中に台詞を差し替える**ランタイム Luau テキスト拡張**を管理するには、`shinki-emu-manager extension-*` コマンドを使用します（詳細は [CLI リファレンス](cli-reference.md#luau-ランタイムテキスト拡張管理)）。

---

## 2. パッケージ形式とエントリーモジュール契約

### 1. 対応する形式

- **単体 `.luau` ファイル**：変換ロジックのみのスクリプトや、同階層に補助 `.luau` モジュールを配置する構成に適しています（`ctx.load("common/helper.luau")` で読み込み可能）。
- **`.zip` パッチパッケージ**：共通モジュールや軽量アセットを同梱したい場合に使用します。展開・読み込みには以下の厳格な上限が適用されます。
  - アーカイブ直下に **`patch.luau`** が必須
  - 圧縮後の ZIP サイズ **≤ 64 MiB**
  - 展開後の合計バイト数 **≤ 1 GiB**
  - エントリー総数 **≤ 4096**
  - シンボリックリンク、特殊ファイル、パス脱出、大文字小文字衝突による重複パスはすべて拒否
  - パッケージ同梱の非スクリプトファイルは読み取り専用ルート `"package"` から参照

### 2. エントリーモジュールの戻り値契約

エントリーとなる Luau スクリプトは、次の形式のテーブルを返す必要があります。

```lua
return {
    id = "my-group.my-game.ja-fix",   -- 空でない ASCII/UTF-8 識別子（NUL 不可）
    version = 1,                      -- 正の整数（> 0）
    title = "サンプル作品パッチ",       -- 空でない表示タイトル
    apply = function(ctx)
        -- 原版入力を検証し、変換済みファイルを出力……
        return {
            plugin_id = "crysirror-qlie",            -- 必須：対象コアの正確な plugin_id
            configuration = {                        -- 必須：キー・値ともに文字列の設定テーブル
                font_locale = "zh-Hans",
            },
            required_capabilities = 0,               -- 任意：要求するコア機能ビットマスク（既定 0）
        }
    end,
}
```

- `apply(ctx)` の戻り値テーブルに許可されるキーは `plugin_id`、`configuration`、`required_capabilities` の 3 つのみです。未知のキーが含まれるとエラーで中断されます。
- `configuration` のキーと値はすべて文字列である必要があります（真偽値や数値も `"true"` のように文字列で渡し、Manager がコアを有効化した時点で実際の descriptor 型と照合します）。

---

## 3. サンドボックスのセキュリティ境界と制限

ホストは Luau VM 生成時に以下の厳格な隔離を強制します（実装は [`Source/Tools/shinki-emu-patch/src/vm.rs`](../../Source/Tools/shinki-emu-patch/src/vm.rs) および [`paths.rs`](../../Source/Tools/shinki-emu-patch/src/paths.rs)）。

| 項目 | サンドボックス規則 |
|---|---|
| **公開標準ライブラリ** | `table`、`string`、`math`、`utf8`、`bit32`、`buffer`、`coroutine` のみ。 |
| **削除されるグローバル** | `print`、`warn`、`require`、`dofile`、`loadfile`、`os`、`io`、`package`、`debug` は明示的に `nil` 化されます（未管理モジュール読込や、ゲーム本文・鍵のログ流出を防止）。 |
| **メモリとブロック上限** | Lua VM ヒープ上限 **`256 MiB`**、1 回のネイティブ処理ブロック（`buffer` 入出力、圧縮/展開、暗号化、ハッシュ、パーサー、変換）上限 **`64 MiB`**。数値オフセットとインデックスは非負の正確な整数（`0 ..= 2^53 - 1`）のみ。 |
| **パス規則** | `/` 区切りの正規相対パスのみ許可。`\`、`:`、NUL、制御文字、先頭/末尾の `/`、`.`、`..`、末尾スペース/ドット、Windows 予約デバイス名（`CON`/`PRN`/`AUX`/`NUL`/`COM1`–`COM9`/`LPT1`–`LPT9` 等）は拒否。 |
| **ファイルシステム隔離** | `cap-std` によるハンドル単位のケイパビリティ制御。シンボリックリンク・Windows Junction の追跡、ハードリンク出力、`.shinki` 予約ディレクトリへの書き込みを禁止。入力ルートは読み取り専用、出力はトランザクション用ステージング領域に限定。 |
| **プロセスと通信** | 子プロセス起動は禁止。任意のネットワーク通信も禁止（ハッシュ検証付きの `ctx.download` のみ許可）。 |
| **`.exe` 不変保護** | レシート生成時に全 `.exe` ファイルを検査します。元ディレクトリに存在しない新規 `.exe` の作成および既存 `.exe` バイト列の変更（サイズ・SHA-256 の不一致）を禁止し、上書きモードでは既存 `.exe` の削除も禁止します。 |

---

## 4. `ctx.*` API 完全リファレンス

### 1. ファイル I/O

入力系関数では読み取り専用ルート `root` を指定します。指定できる値は次の 3 つです。

- `"source"`：プレイヤーが選択した元のゲームフォルダー
- `"patch"`：ユーザーが指定したローカルパッチ入力フォルダー（CLI で `--patch` 省略時は `"source"` と同じ）
- `"package"`：`.zip` パッチパッケージの展開ルート（単体 `.luau` 実行時は `INVALID_REQUEST`）

出力系関数はすべてトランザクション用の隔離ステージング領域に対して動作し、正常終了後にホストが新規ディレクトリまたは上書き先へ原子的に反映します。

| API | シグネチャと戻り値 | 説明 |
|---|---|---|
| `ctx.open` | `ctx.open(root, path) -> Source` | 読み取り専用ファイルを開き、SHA-256 を算出してレシート用に記録します。読み込み途中で内容が変化した場合は `INTEGRITY` を返します。 |
| `Source:size` | `src:size() -> integer` | ファイルのバイト長を返します。 |
| `Source:read` | `src:read(offset, length) -> buffer` | `offset` から `length` バイトを読み取り Luau `buffer` として返します（境界・上限を検証）。 |
| `Source:sha256` | `src:sha256() -> string` | 64 桁の小文字 16 進 SHA-256 文字列を返します。 |
| `ctx.exists` | `ctx.exists(root, path) -> boolean` | 通常ファイルまたはディレクトリの存在を確認します（特殊ファイルはエラー）。 |
| `ctx.list` | `ctx.list(root, path) -> { Entry, ... }` | ディレクトリ内容を列挙します（`path == ""` はルート）。`name` 昇順の配列で各要素は `{ name = string, kind = "file" \| "directory" \| "link", size = integer }`。ルート直下の `.shinki` は自動的に隠されます。 |
| `ctx.create` | `ctx.create(path) -> Output` | 新規出力ファイルを排他作成します（親ディレクトリが必要）。既存ファイルがある場合は `OUTPUT_EXISTS`。 |
| `ctx.edit` | `ctx.edit(path) -> Output` | ステージング領域内の既存出力ファイルを読み書き用に開きます。 |
| `Output:size` | `out:size() -> integer` | 現在の出力ファイルサイズを返します。 |
| `Output:read` | `out:read(offset, length) -> buffer` | ステージング内の出力ファイルから指定範囲を読み取ります。 |
| `Output:write` | `out:write(offset, buf)` | `offset` 位置へ Luau `buffer` を書き込みます。 |
| `Output:truncate` | `out:truncate(length)` | 出力ファイルを指定バイト長へ切り詰めまたは拡張します。 |
| `Output:close` | `out:close()` | 出力ハンドルをフラッシュして閉じます（スクリプト正常終了時にも未クローズのハンドルは自動クローズされます）。 |
| `ctx.copy` | `ctx.copy(root, src_path, dst_path)` | ネイティブ層で大容量ファイルをストリームコピーし元ファイルの SHA-256 を記録します（Lua VM ヒープを消費しません。`dst_path` の親ディレクトリが事前に必要で、既存時は `OUTPUT_EXISTS`）。 |
| `ctx.mkdir` | `ctx.mkdir(path)` | 出力ステージング内に通常ディレクトリを再帰作成します（既存でも成功）。 |
| `ctx.remove` | `ctx.remove(path)` | 出力ステージング内の通常ファイルを削除します（ディレクトリ・リンク不可）。 |
| `ctx.rename` | `ctx.rename(from, to)` | 出力ファイルを上書き禁止で原子的にリネームします（移動先が既存なら `OUTPUT_EXISTS`）。 |

### 2. モジュール読み込み・進捗・診断制御

| API | シグネチャと戻り値 | 説明 |
|---|---|---|
| `ctx.load` | `ctx.load(path) -> any` | スクリプト配置元（または ZIP 内）の相対 `.luau` モジュールをテキストとして読み込み評価結果を返します。結果はキャッシュされ循環参照を防ぎ、モジュールの SHA-256 がレシートの `scripts` に記録されます。 |
| `ctx.progress` | `ctx.progress(phase, completed, total?)` | UI または stderr へ進捗を通知します（`total` は省略または `nil` 可）。**`phase` にゲーム本文・個人パス・復号鍵を含めないでください。** |
| `ctx.check` | `ctx.check(label, passed, detail?)` | 構造化検証イベントを出力します（`label` ≤ 256 B、`detail` ≤ 2048 B）。`passed` が `false` の場合、即座に `UNSUPPORTED_INPUT` で中断し `detail`（空なら `label`）を表示します。 |
| `ctx.check_cancelled` | `ctx.check_cancelled()` | キャンセルフラグを明示的に確認します（VM 命令フックやネイティブ I/O でも自動確認されます）。 |
| `ctx.fail` | `ctx.fail(code, message)` | 下記 12 種の標準エラーコードのいずれかでパッチ処理を中断し、自動ロールバックします。 |

`ctx.fail(code, message)` で指定できる **12 種のエラーコード**（ホスト側では `SHINKI_EMU_PATCH_<CODE>` になります）：

| エラーコード | 用途 |
|---|---|
| `INVALID_REQUEST` | 引数不正、呼び出し側の入力設定不備 |
| `UNSUPPORTED_INPUT` | 原版バージョン不一致、想定外のファイル構造 |
| `OUTPUT_EXISTS` | 出力先ファイルまたはディレクトリの重複衝突 |
| `PATH` | 不正な相対パス、禁止文字、領域外メンバーパス |
| `BOUNDS` | バイト数・エントリー数・サイズ上限超過 |
| `MEMORY` | メモリ予算またはバッファ確保上限超過 |
| `CODEC` | 圧縮ストリーム・暗号ブロック・文字コード・形式解析エラー |
| `INTEGRITY` | ハッシュ不一致、または変換中の入力ファイル変化 |
| `CANCELLED` | ユーザーによるキャンセル |
| `SCRIPT` | レシピ実装または戻り値契約エラー |
| `IO` | ファイルまたはネットワーク I/O エラー |
| `PUBLISH` | トランザクション確定・公開時の失敗 |

> [!TIP]
> 上記 12 種に加え、ホストはリリース指紋不一致や外部変更、コア変換エラーを識別するため `RELEASE_MISMATCH`、`CHANGED`、`TRANSFORM_CORE_MISSING`、`TRANSFORM_UNSUPPORTED`、`TRANSFORM_FAILED` の 5 種の内部診断コード（同じく `SHINKI_EMU_PATCH_` 接頭辞付き）を発行する場合があります。

### 3. ネイティブコア変換（`ctx.transform`）

```lua
local out_buf = ctx.transform(operation, input_buf, args_table?)
```

- ホストが選択済みコアの owner スレッドへ処理を渡し、オプションの C ABI 拡張 `shinki.emu.patch_transform` v1 を呼び出します。
- **`operation`**：コア側が定義する 1〜64 バイトの空白を含まない印字可能 ASCII 操作名。
- **`input_buf` / 戻り値**：いずれも Luau `buffer`、入出力それぞれ上限 **`64 MiB`**。
- **`args_table`**：任意の Lua テーブル。ホストが **≤ 1 MiB** の UTF-8 JSON オブジェクトへ変換します（省略/`nil` 時は `{}`）。
- コアは生バイト列と JSON 引数のみを受け取り、ゲームディレクトリパスや書き込み可能ハンドルへは一切アクセスできません。CLI でテストする際は `--core <PLUGIN-ID>` で導入済みコアを指定します。

### 4. ハッシュ検証付きダウンロード（`ctx.download`）

```lua
local src = ctx.download(url, sha256, size)  -- 読み取り専用 Source ハンドルを返す
```

- **HTTPS 必須**：`url` はユーザー情報を含まない `https://` URL に限定されます。リダイレクトは最大 10 回まで追跡し、すべてのホップが HTTPS である必要があります。
- **サイズ・ハッシュ厳密検証**：`size` は `1 B ..= 1 GiB`、`sha256` は 64 桁 16 進文字列。受信ストリームが宣言サイズを超えた時点で即座に切断し一時ファイルを削除します。
- **オンラインカタログの許可リスト**：`shinki-metadata` 経由のオンラインレシピで `ctx.download` を呼ぶ場合、要求する `(url, sha256, size)` はすべてメタデータの `downloads` 配列に事前宣言されている必要があります（未宣言は `INVALID_REQUEST`、`downloads` が空なら通信完全禁止）。
- **安全なキャッシュ**：検証済みファイルは `<game>/.shinki/patch/<lowercase-sha256>.bin` へ原子保存され、レシート入力に記録されます。再利用時もサイズと SHA-256 を再検証します。

### 5. 内蔵ネイティブユーティリティライブラリ

以下の関数はすべてネイティブ層で実行され、大きなデータ処理中でもキャンセルを検査します（1 回の入出力上限 `64 MiB`）。

#### `ctx.codec`（圧縮・展開）

| 関数 | シグネチャ | 説明 |
|---|---|---|
| `ctx.codec.inflate` | `(buf, expected) -> buffer` | 単一の完全な zlib ストリームを展開。出力が厳密に `expected` バイトで、末尾に余剰バイトがないことを要求します。 |
| `ctx.codec.inflate_prefix` | `(buf, expected) -> (buffer, consumed)` | `buf` 先頭から厳密長の zlib ストリームを展開し、消費した入力バイト数 `consumed` をあわせて返します。 |
| `ctx.codec.inflate_bounded` | `(buf, limit) -> buffer` | 展開後サイズが未知の単一 zlib ストリームを上限 `limit` 以内で展開（途中切断・末尾余剰バイトを拒否）。 |
| `ctx.codec.deflate` | `(buf) -> buffer` | 標準 zlib 圧縮を行い `buffer` を返します。 |
| `ctx.codec.aplib` | `(buf, expected) -> buffer` | 生 aPLib 展開。終端マーカーの存在、全入力消費、厳密な出力長 `expected` を検証します。 |

#### `ctx.crypto`（古典コンテナ向け暗号）

| 関数 | シグネチャ | 説明 |
|---|---|---|
| `ctx.crypto.blowfish` | `(buf, key, decrypt) -> buffer` | ビッグエンディアン ECB パディング無し Blowfish。`buf` は 8 バイト倍数、`key` は 4..=56 バイト。 |
| `ctx.crypto.newdes` | `(buf, key, decrypt) -> buffer` | Robert Scott NewDES。`key` は 15 バイト固定、末尾の 8 バイト未満端数ブロックは原仕様どおりそのまま保持。 |
| `ctx.crypto.rc4` | `(buf, key, skip) -> buffer` | RC4 ストリーム暗号。`key` は 1..=256 バイト、先頭 `skip` バイトの鍵ストリーム読み飛ばし対応。 |

#### `ctx.hash`（ハッシュ・チェックサム）

| 関数 | シグネチャ | 戻り値 |
|---|---|---|
| `ctx.hash.sha256` | `(buf) -> string` | 64 桁小文字 16 進文字列 |
| `ctx.hash.md5` | `(buf) -> string` | 32 桁小文字 16 進文字列 |
| `ctx.hash.crc32` | `(buf) -> integer` | IEEE CRC-32 符号なし 32 ビット整数 |
| `ctx.hash.crc16_ibm` | `(buf) -> integer` | CRC-16/IBM（多項式 `0xA001`）符号なし整数 |

#### `ctx.encoding`（厳格な文字コード変換）

| 関数 | シグネチャ | 対応する `encoding` 名 |
|---|---|---|
| `ctx.encoding.decode` | `(buf, encoding) -> string` | `"utf8"`、`"utf16le"`、`"cp932"`、`"gbk"` |
| `ctx.encoding.encode` | `(str, encoding) -> buffer` | `"utf8"`、`"utf16le"`、`"cp932"`、`"gbk"` |

**厳格・無置換モード**で動作します。不正なバイト列、奇数バイト長の UTF-16LE、孤立サロゲート、または対象エンコーディングで表現不能な文字を検出した場合は即座に `CODEC` を返し、`U+FFFD` への暗黙置換は行いません。

#### `ctx.json` と `ctx.toml`

- `ctx.json.decode(str) -> any` / `ctx.json.encode(value) -> string`
- `ctx.toml.decode(str) -> table` / `ctx.toml.encode(table) -> string`（ルートはテーブル必須。デコード前にトークン・値メモリ上限の事前検査を実行）
- パースエラー時は行・列・バイト位置のみを返し、入力本文をエコーしないことでシナリオや機密の流出を防ぎます。

#### `ctx.image`（画像デコード・エンコード）

- `ctx.image.decode(buf) -> { width = integer, height = integer, rgba = buffer }`（PNG/JPEG/WebP/BMP 等を密な RGBA8 へデコード）
- `ctx.image.png(width, height, rgba_buf) -> buffer`（RGBA8 ピクセルを PNG バイト列へエンコード）

#### `ctx.pickle`（データ専用・安全な Python Pickle ブリッジ）

Ren'Py 等のバイナリ Pickle データ向け機能です（バイナリプロトコル **2..=5** のみ許可。テキストプロトコル 0/1、任意オブジェクト生成、`bytearray`/帯域外バッファ、コンテナ memo エイリアスは拒否。厳格上限：≤ 500,000 ノード、≤ 250,000 memo、深さ ≤ 64、≤ 2,000,000 opcode、単一アトム ≤ 1 MiB、累計 256 MiB メモリ枠）。

- `ctx.pickle.decode(buf) -> tagged_node`：型タグ付きのデータツリーへデコードします（`{ kind = "none" }`、`{ kind = "bool"|"float"|"string"|"bytes", value = ... }`、`{ kind = "int", value = "<decimal-string>" }`、`{ kind = "list"|"tuple"|"set"|"frozenset", items = { ... } }`、`{ kind = "dict", entries = { { key = ..., value = ... }, ... } }`）。
- `ctx.pickle.strings(buf) -> { string, ... }`：オブジェクト生成を行わずにバイト列を走査し、インラインのバイナリ Unicode 文字列リテラルを opcode 順に返します（カスタム AST を含む `.rpyc` の安全な検査に利用可能）。
- `ctx.pickle.encode(tagged_node) -> buffer`：同一構造のタグ付きツリーをバイナリ Pickle へ再エンコードします。

---

## 5. `required_capabilities` とレシート形式

### 1. `required_capabilities` ビットマスク

変換結果の実行にコア側の特定機能が必要な場合は、バージョン文字列ではなく `profile.required_capabilities` にビット和を宣言します。

| 定数 | ビット値 | 要求するコア機能 |
|---|---|---|
| `CAP_NATIVE_SCRIPT_IDENTITY` | `64` | 変換済みスクリプトのハッシュ検証と、セーブ・既読名前空間の隔離 |
| `CAP_CONFIGURED_FONT_PRIORITY` | `128` | スクリプトや復元状態より設定フォントを優先（ルビ・UI 文字含む） |
| `CAP_NATIVE_EMBEDDED_TEXT` | `256` | ネイティブ SC 表示オペランドでのオフライン埋め込み Unicode 訳文対応（Musica） |
| `CAP_NATIVE_NAME_RESOURCES` | `512` | ネイティブ SC からの話者名定数読み込みと読み取り専用 EXE フォールバック |
| `CAP_AUTHORED_GALLERY_CLIP` | `1024` | ギャラリーレイアウトレイヤーの論理 `clip` 矩形描画 |

Manager はパッチの読み込み時にエンジンファミリーと必須機能を確認します。 埋め込みテキストと名前リソースの両方を必要とする Musica レシピには `256 | 512 = 768` が必要です。 『さくら、もゆ。』の変換結果はネイティブ GBK データです。同じ FVP ファミリーのコアで対応する設定を使って起動できます。この変換では RFVP のスクリプト識別とフォント優先機能（64 と 128）は任意です。

### 2. 出力レシート（`shinki.emu.file_patch.v1`）

適用完了時にホストが自動生成するレシートの配置先は次のとおりです。

- **新規フォルダーモード**：`<output>/shinki-patch-result.json`
- **上書きモード**：`<game>/.shinki/patch-result.json`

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

`required_capabilities` が `0` のときは出力から省略されます。Manager は変換済みフォルダーの取り込み時にこのレシートを読み取り、詳細設定の読み込み時や起動時に実コアの descriptor と突き合わせて機能と型を検証します。

### 3. 上書きバックアップマニフェスト（`shinki.emu.patch_backup.v1`）

上書きモード（`--in-place`）はファイルを置き換える前に、変更・削除対象の元ファイルを `<game>/.shinki/backup/<backup-id>/` へ退避し `manifest.json` を記録します。

```json
{
  "schema": "shinki.emu.patch_backup.v1",
  "recipe_id": "my-group.my-game.ja-fix",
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

`restore` 実行時、ホストは現在の適用済みファイルの SHA-256（外部変更があれば `CHANGED`）とバックアップファイルの整合性（破損時は `INTEGRITY`）を全件検証してから原子的に復元し、パッチが作成した空ディレクトリを片付けます。

---

## 6. 最小サンプルとリポジトリ内蔵レシピの解説

### 1. 最小構成の Luau レシピ例

原版データのハッシュを検証し、大容量ファイルをストリームコピーしたうえで UTF-8 パッチテキストを UTF-16LE 変換して新規ディレクトリへ書き出す例です。

```lua
return {
    id = "example.minimal-overlay",
    version = 1,
    title = "最小オーバーレイパッチ例",
    apply = function(ctx)
        -- 1. 原版データファイルの指紋を検証
        local expected = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        local base = ctx.open("source", "data.bin")
        ctx.check("Verify original data.bin", base:sha256() == expected,
            "選択されたゲームフォルダーは対象リリースと一致しません")

        -- 2. 元の大容量ファイルを出力へストリームコピー
        ctx.progress("Copy original data", 0, 2)
        ctx.copy("source", "data.bin", "data.bin")

        -- 3. パッチ入力の UTF-8 テキストを UTF-16LE (BOM 付き) へ変換出力
        ctx.progress("Build translated script", 1, 2)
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

        ctx.progress("Done", 2, 2)
        return {
            plugin_id = "crysirror-qlie",
            configuration = { font_locale = "zh-Hans" },
        }
    end,
}
```

### 2. 実例ガイド：`qlie-overlay-local.luau`

リポジトリ同梱の [`Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau`](../../Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau) は、実戦的な翻訳パッチ構成の良い手本です。

1. **入力マニフェストとアーカイブ検証**（L253–273）：`ctx.open("patch", "release.json")`（≤ 16 KiB）を `ctx.json.decode` で読み込み、対象ディレクトリ・元アーカイブ名・64 桁 SHA-256 と `FilePackVer1.0/2.0/3.0/3.1` フッター境界を検証します。
2. **マウント順序衝突の防止**（L275–284）：`ctx.list("source", directory)` で全パックを列挙し、CrySirror の小文字辞書順マウント仕様を利用して既存パックが `zz-shinki-translation.pack` より後ろに来ないことを確認します。
3. **モジュール分割と文字コード統一**（L124–246）：Silvana 翻訳ランチャー入力時には `ctx.load("common/silvana_vfs.luau")` で内部リソースを読み出し、`gbk_paths` と判定ロジック（`has_gbk_as_cp932`）を用いて GBK/CP932 シナリオを BOM 付き UTF-16LE へ統一し、純粋リソースのみの `FilePackVer3.1` / `1.0` オーバーレイを生成します（**ランチャー実行コードは一切実行・コピーしません**）。
4. **必要最小限のコピーと設定返却**（L299–333）：`ctx.load("common/copy.luau")` と `ctx.copy` で元ボリューム、`key.fkey`、任意の元 `.exe`、`movie` ディレクトリを引き継ぎ、`plugin_id = "crysirror-qlie"` と `font_locale = "zh-Hans"`（Silvana 経由時は `mixed_resource_names = "true"` も付与）を返します。

---

## 7. ローカル検証と `shinki-metadata` への投稿

### 1. Manager CLI でのローカルテスト

デスクトップ版 Manager の `patch` サブコマンドで実行できます（全オプションは [CLI リファレンス](cli-reference.md#patch) を参照）。

```sh
# 1. ローカル metadata ディレクトリのパッチ一覧を NDJSON 表示（スクリプト未実行）
shinki-emu-manager patch list

# 2. 新規フォルダー出力モード（開発時の推奨モード）
shinki-emu-manager patch apply \
  --script my-patch.luau \
  --source C:/Games/OriginalGame \
  --patch C:/Work/TranslationFiles \
  --output C:/Games/TranslatedGame

# 3. ctx.transform を使うレシピでは導入済みコアの plugin_id を --core で指定
shinki-emu-manager patch apply \
  --script my-patch.luau \
  --source C:/Games/OriginalGame \
  --core shinki.emu.musica \
  --output C:/Games/TranslatedGame

# 4. 上書きモードと復元テスト（必ず元のゲームとは別の複製フォルダーで検証）
shinki-emu-manager patch apply --script my-patch.luau --source C:/Temp/GameCopy --patch C:/Work/TranslationFiles --in-place
shinki-emu-manager patch restore --game C:/Temp/GameCopy
```

### 2. ヘッドレス描画回帰テスト

パッチ適用後のフォルダーを `shinki-emu-headless run` に渡し、実コアでの起動・文字描画（文字欠けや文字化けがないこと）・レシート設定の有効性を確認することを推奨します。

### 3. 公式パッチカタログへの提出

ローカル検証と翻訳テキスト・素材の再配布許諾を確認できたら、[`shinki-metadata` Luau パッチ投稿フォーム](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml) から申請してください。`releases` 指紋、`downloads` 宣言、多言語タイトル・要約要件およびメンテナーの `patch:accepted` 審査フローの詳細は [メタデータとパッチ投稿](metadata.md#2-luau-パッチの作成と投稿) を参照してください。
