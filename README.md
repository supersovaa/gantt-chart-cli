# gantt-chart-cli

名前付きの時点と工程を JSON で指定し、チャットで共有できる PNG ガントチャートを生成します。時点は指定順に並び、同じ時点を参照する棒の端がそろいます。横幅はラベルの表示に必要な幅で決まります。

## 実行例

Rust の安定版と Cargo を使います。

```sh
cargo run -- render examples/booklet.json booklet.png
cargo run -- help
```

![小冊子の制作スケジュール。本文校正と表紙デザインが並行し、校了後に印刷、製本・配送と続きます。](examples/booklet.png)

`cargo install --path .` でインストールすると、`gantt-chart-cli render plan.json chart.png` で実行できます。入力ファイルの代わりに `-` を指定すると標準入力を読みます。`gantt-chart-cli help` に最小の入力例、対応する時間・日付の書式、警告例を掲載しています。

PNG 描画には同梱の BIZ UDGothic を使用します。[フォントのライセンス](assets/OFL.txt)
