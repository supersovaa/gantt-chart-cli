# gantt-chart-cli

工程を JSON で指定して PNG ガントチャートを生成します。既定では工程順を読みやすくするため、ラベルに合わせて横幅を調整します。実測時間を比較する図では、実時間に比例する横軸を選べます。

## 担当者ごとの工程を描く

`assignee` に担当者や装置、`name` に作業名を書きます。たとえば次の図では、CPU が B の入力を準備する段階で、GPU が A を計算します。工程順を説明するための模式例です。

```json
{
  "title": "CPU・GPU の分担例",
  "tasks": [
    {"assignee": "CPU", "name": "A の入力を準備", "step": "準備"},
    {"assignee": "GPU", "name": "A を計算", "step": "並列処理"},
    {"assignee": "CPU", "name": "B の入力を準備", "step": "並列処理"},
    {"assignee": "CPU", "name": "A の結果を取得", "step": "結果取得"}
  ]
}
```

```sh
cargo run -- render examples/assignees.json assignees.png
```

![CPU と GPU の担当行に工程を並べた模式図](examples/assignees.png)

- 時刻、所要時間、`step` はすべて任意です。`assignee` と `name` だけなら、配列の順に一工程ずつ右へ進みます。
- 同じ `step` の作業は共通の列に並びます。列と担当行はそれぞれ最初に出てきた順です。空欄は、その担当・段階に入力された作業がないことを表します。
- 実測区間が分かる図では、各工程に `start` と `end` を指定して担当行に配置できます。同じ担当の工程やラベルが重なる場合は、その担当行の中で上下に分けます。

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
