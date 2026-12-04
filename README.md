# gantt-chart-cli

工程を JSON で指定して PNG ガントチャートを生成します。既定では工程順を読みやすくするため、ラベルに合わせて横幅を調整します。実測時間を比較する図では、実時間に比例する横軸を選べます。

## 実行例

Rust の安定版と Cargo を使います。

```sh
cargo run -- render examples/booklet.json booklet.png
cargo run -- help
```

![小冊子の制作スケジュール。本文校正と表紙デザインが並行し、校了後に印刷、製本・配送と続きます。](examples/booklet.png)

`cargo install --path .` でインストールすると、`gantt-chart-cli render plan.json chart.png` で実行できます。入力ファイルの代わりに `-` を指定すると標準入力を読みます。`gantt-chart-cli help` に最小の入力例、対応する時間・日付の書式、警告例を掲載しています。

## 性能ログを描く

数値の `start` と `end` はミリ秒です。たとえば次の1行で、0.325 ms の工程を描けます。

```json
{"tasks":[{"name":"CPU","start":0,"end":0.325}]}
```

- 実時間に比例する横軸を使うには、JSON の最上位に `"axis": "proportional"` を指定します。省略時は `"order"` です。
- 数値の時刻は自動で昇順に並びます。名前が必要な時刻だけ `"points": [{"id": 0.325, "name": "完了を確認"}]` のように追記できます。
- 瞬間の観測には `{"name":"CPU が完了を確認","start":0.325,"end":0.325}` を使います。その行には丸い点を描きます。
- 任意の `duration` に `"325 µs"` や `"0.325 ms"` を指定すると、両端の差と照合します。不一致は標準エラーに警告し、図には入力したラベルを表示します。

```sh
cargo run -- render examples/performance.json performance.png
```

従来の文字列 ID も使用できます。その場合は `points` の配列順に並び、`name` を省略した時点には ID を表示します。比例表示では各時点の `value` に、同じ種類の時刻または日付を昇順で指定してください。

PNG 描画には同梱の BIZ UDGothic を使用します。[フォントのライセンス](assets/OFL.txt)
