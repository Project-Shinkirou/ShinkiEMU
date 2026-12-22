# ShinkiEMU Manager 0.6.2

**移行前にセーブデータと設定をバックアップし、対応するコアを用意してください。** Manager 0.6.2 には CoreKit ABI v4 レイアウト 2 が必要です。初期の実験版 v4 バイナリは使用できません。v3 コアが必要な作品には Manager 0.5.0 と従来のコアを残してください。

コアの機能、拡張、ホストサービスは名前とバージョンで照合します。各プラットフォーム用のコアを個別に導入してください。iOS と OpenHarmony にはネイティブコアを同梱していません。各プラットフォームの組み込みと署名の手順に従ってください。

プロジェクト独自の ShinkiEMU CMVS 0.1.0 と [cmvs-rs フォーク](https://github.com/Project-Shinkirou/cmvs-rs/releases/tag/snapshot-7887d98425ad-shinki-6) は設定とセーブデータを別々に管理します。後者は上流のタグのないコミット `7887d98425ad15e22f993111d293fbc7a41ab54c` を使用します。[art3m1s-core フォーク](https://github.com/Project-Shinkirou/art3m1s-core/releases/tag/snapshot-eead53799b3a-shinki-17) も上流のタグのないコミット `eead53799b3add392d8acd7a6f15a26e59147330` を使用します。両方のリリースタグは Project-Shinkirou が付けたものです。

ShinkiEMU CMVS と Musica は正式版 0.1.0 になりました。ビルドと合成サンプルのテストだけでは、個別作品の動作は保証できません。
