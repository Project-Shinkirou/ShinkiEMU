---
title: コントリビュートガイド
description: コード不要のプレイヤー参加、UI 翻訳、Luau パッチ制作から Manager やネイティブコアの開発まで網羅した ShinkiEMU コミュニティ貢献ガイドです。
---

# コントリビュートガイド

**Project-Shinkirou / ShinkiEMU** コミュニティへようこそ！GitHub を初めて使うビジュアルノベルプレイヤーの方、翻訳やドキュメント整備が得意な方、パッチ制作者の方、そして Rust / C++ / UI のエンジニアの方まで、どなたでも自分に合った形で参加できます。

> [!NOTE]
> Project-Shinkirou では**現在、金銭的な寄付を受け付けていません**。GitHub の Star、実機で検証した正確な互換性レポート、Discussions での助け合い、そして翻訳・パッチ・コードの PR こそがプロジェクトへの最大の支援になります。

> [!TIP]
> **プログラミングや Git の経験がなくても大丈夫です！** まずは一般プレイヤー向けの[コミュニティ参加ガイド](community-guide.md)をご覧ください。1 分でできる作品リクエスト、Manager からのワンクリック互換性報告、ブラウザー上での翻訳協力の手順を紹介しています。

## AI アシスタントで手軽に参加する（ビルド不要）

リポジトリのスキル（Skill）に対応した AI 開発ツールで ShinkiEMU のソースディレクトリを開き、普段の言葉で要望を伝えるだけで始められます。作品リクエスト、互換性調査、個人情報を除いた報告案の作成に**事前のビルドは不要**で、コマンドを覚える必要もありません。たとえば次のように話しかけてみてください。

> 「Android で『Summer Pockets』を遊びたい。今の対応状況を調べて、すでに要望があれば協力できることを教えて。」

ほかにも次のような依頼ができます。

- 「このゲームは起動すると画面が真っ暗になります。ローカルログを確認して、公開できる形の報告案にまとめて。」
- 「コードは書けません。手持ちのゲームで確認できる不具合を探して。」
- 「この Issue を修正し、修正前後の画面を比較して PR の下書きを作って。」

AI が必要に応じてリポジトリ内蔵のスキルを呼び出し、ツールを準備します。公開の許可を出す前に、ゲームの版、実際の動作確認内容、および機密情報のマスキング結果をご自身で必ず確認してください。

[ゲーム・エンジン・機能の要望](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml) · [shinkiemu-community](../../.agents/skills/shinkiemu-community/SKILL.md)

## 4 段階のコントリビュートステップ

| ステップ | 対象 | 貢献できること | おすすめの入口 |
|---|---|---|---|
| **Level 1 · コード不要の参加** | すべての VN / 美少女ゲームプレイヤー | 遊びたい作品のリクエスト、所有作品の実機テストと互換性レポート提出、Discussions での初心者サポート、再現手順とマスキング済みログを添えたバグ報告。 | [コミュニティ参加ガイド](community-guide.md) · [互換性レポート](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) |
| **Level 2 · ドキュメントと翻訳** | 翻訳・文章作成に関心のある方 | `docs/{zh-cn,en,ja}/` の 3 言語ドキュメントの改善、Manager の日本語・英語 UI 翻訳（`.po`）の補完・ブラッシュアップ。 | [Manager UI 翻訳（`.po`）](#manager-ui-翻訳po) |
| **Level 3 · パッチとメタデータ** | 有志翻訳チーム・スクリプト制作者 | VNDB リリース指紋に紐付けたサンドボックス化 Luau パッチレシピの作成や、エンジン別プリセットの追加を `shinki-metadata` へ投稿。 | [Luau パッチ作成ガイド](patch-authoring.md) · [メタデータとパッチ投稿](metadata.md) |
| **Level 4 · コードとコア開発** | Rust / C++ / Slint 開発者 | Manager UI の改善、エンジン識別ルール（`shinki-emu-probe`）の追加、フィルター／翻訳／ストア Provider の強化、CoreKit ABI/SDK の修正、ネイティブエンジンコアの開発・移植。 | [システムアーキテクチャガイド](architecture.md) · [コア開発ガイド](core-development.md) |

## リポジトリ構成の概要

```mermaid
flowchart LR
  UI["Source/Manager<br/>Slint UI · ライブラリ · フィルター · コアホスト"] --> Probe["shinki-emu-probe<br/>100 系統の読み取り専用エンジン識別"]
  UI --> Prov["Source/Providers<br/>Metadata · Steam · DLsite · リアルタイム翻訳"]
  UI --> Tools["Source/Tools & Programs<br/>Patch · Pack · Headless"]
  UI <-->|"C ABI v4 (shinki_emu_query)"| Cores["独立したエンジンコアリポジトリ<br/>shinki-emu-* および外部移植 Fork"]
  CoreKit["ShinkiEMU-CoreKit<br/>C ABI v4 · Rust SDK · Core CI"] --> UI
  CoreKit --> Cores
  Meta["shinki-metadata"] -. "v1/v2 スナップショット同期" .-> UI
```

各サブシステムと全 21 個の Cargo ワークスペース crate の役割については、[システムアーキテクチャとソースコードガイド](architecture.md)をご覧ください。

## ローカル開発チェックのクイック実行

リポジトリのルートディレクトリで実行します。不要なネイティブ依存を持ち込まないよう、変更対象の Manager やツールに関連するチェックのみを実行してください。

```sh
cargo xtask matrix
cargo check --locked -p shinki-emu-manager
cargo test --locked -p xtask
cargo xtask metadata validate
```

各プラットフォームのビルド依存関係やパッケージング環境は[ソースからのビルド](build-and-release.md)、コマンドライン引数や環境変数の全一覧は [CLI リファレンス](cli-reference.md)、Windows および Android の PR チェック要件はリポジトリルートの [CONTRIBUTING.md](../../CONTRIBUTING.md) を参照してください。

## Manager UI 翻訳（`.po`）

Manager の UI 原文は簡体字中国語（Slint の `@tr("…")` および Rust の `tr!("…")` のいずれも簡体字中国語を `msgid` とします）で、日本語と英語の翻訳ファイルは以下にあります。

- `Source/Manager/shinki-emu-manager-ui-slint/translations/en/LC_MESSAGES/shinki-emu-manager-ui-slint.po`
- `Source/Manager/shinki-emu-manager-ui-slint/translations/ja/LC_MESSAGES/shinki-emu-manager-ui-slint.po`

UI の文言を追加・変更した際は、両方の `.po` ファイルを同時に更新してください（欠落や空文字があると `SHINKI_EMU_I18N_MISSING` でビルドが失敗します）。1 つの `msgid` は完結した文として保ち、`{}` や `{0}` / `{1}` などのプレースホルダーを維持し、用語は `docs/en/` と `docs/ja/` に揃えてください。また、ビジネスロジック内で翻訳済み表示文字列を直接比較することは厳禁です。

## ブランチ・PR・外部コアのルール

- **メインリポジトリ PR（Manager / ツール / ドキュメント）**：`main` から目的に絞ったトピックブランチを切り、PR 本文に**挙動の変更点・再現手順・実際に実行したチェックコマンド**を明記してください。ソースコード、回帰テスト、3 言語ドキュメントを合わせて更新し、一時スクリーンショット・ログ・ハッシュ一覧・実行成果物はコミットしないでください。
- **リポジトリ間の提出先振り分けと上流連携（[shinkiemu-upstream](../../.agents/skills/shinkiemu-upstream/SKILL.md)）**：
  - 汎用的なエンジンのスクリプト・描画・セーブ修正 → まず**上流のオリジナルプロジェクト**へ提出
  - ShinkiEMU ホスト向けアダプターとパッケージング → 対応する**独立コアリポジトリ**へ提出（[`build/core-producers.toml`](../../build/core-producers.toml) を参照）
  - 共通の C ABI / Rust SDK / ビルドツール → [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) へ提出
  - ディレクトリ識別、Manager UI、ストア、翻訳、フィルター、パッチエンジン → **本リポジトリ（`ShinkiEMU`）**へ提出
  - 互換性レポート、コアカタログ、Luau パッチレシピ → [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) へ提出
- **クレジット表記**：原則として貢献者本人による提出を優先しますが、希望に応じてメンテナーが代理提出することもできます。原著者、有効な署名、元のリンクを保持し、実装・検証・報告の役割を明確に区別してください。上流プロジェクトの AI 利用方針を遵守し、マージやスカッシュ前に著者情報を再確認します。
- **新コアの開発・既存エンジンの統合**：[コア開発・エンジン移植ガイド](core-development.md)（および付属スキル [shinkiemu-new-core](../../.agents/skills/shinkiemu-new-core/SKILL.md) / [shinkiemu-integrate-existing-core](../../.agents/skills/shinkiemu-integrate-existing-core/SKILL.md)）をご参照ください。

## AI / エージェント支援による貢献について

開発効率を高めるための AI コーディングアシスタントの適切な活用を歓迎しており、リポジトリ内にワークフロースキル集 [`.agents/skills/`](../../.agents/skills/) を整備しています。すべての PR に統一のエンジニアリングレビュー基準を適用します。

1. 提出者が変更の仕組みを十分に理解し、レビューの質問に対応できること。
2. 通過したと記載するビルド・チェック・回帰テストがすべて実際の環境で実行された結果であり、実バックエンドを省略したり偽の合格記録を作ったりしていないこと。
3. ライセンス順守、上流クレジット表記、および機密データの境界を厳守していること。

## ライセンスと機密データの厳守ルール

- 原著者のクレジット、上流の出典、ライセンス表記を完全に保持してください。新しい依存関係や同梱アセットを追加する前に配布ライセンスを必ず確認してください。
- 商用ゲームのアセット、スクリプト本文、商用セーブデータ、復号鍵、個人設定、展開・デコード済みデータ、未加工ログの**コミットは厳禁**です。自動テストには公開ライセンスの素材または自作のテストフィクスチャのみを使用してください。
- 互換性レポートと Luau パッチの審査フローは[メタデータとパッチ投稿](metadata.md)を参照してください。
