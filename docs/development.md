# 開発ガイド

[READMEへ戻る](../README.md)

## 構成

| package | 役割 |
| --- | --- |
| `jade-pdf-diff` | PDF差分のライブラリとCLI |
| `jade-pdf2docx` | PDF → DOCXのCLI |
| `jade-pdf2docx-parser` | PDF解析と中間表現への変換 |
| `jade-pdf2docx-docx` | 中間表現からDOCXへの変換 |
| `jade-pdf2docx-ocr` | optionalなOCR連携 |
| `jade-pdf2docx-ocr-correction` | OCR結果の補正候補生成 |
| `jade-pdf2docx-pdf-raster` | PDFの描画 |
| `jade-pdf2docx-wasm` | ブラウザ向け変換API |

開発方針は [AGENTS.md](../AGENTS.md) を参照してください。

## Word出力用の画像抽出

`parse_pdf_for_word` と `parse_pdf_bytes_for_word` は、可視本文のあるページで、他の描画より先に紙全域へ描いた完全に白く不透明な画像を省きます。ページの描画順と色を確認できた画像に適用し、通常の `parse_pdf_with_options` と `parse_pdf_bytes_with_options` では画像も抽出します。

## Word出力用の原本字間

`parse_pdf_for_word_with_spacing` と `parse_pdf_bytes_for_word_with_spacing` は、既存のWord向け解析結果と、水平和文の確認済み字間を返します。`SourceCharacterSpacing::get` は同じ本文・座標・fontを持つ文字要素から符号付きtwip値を取得します。DOCXの水平本文に、原本が全角送りに適用した一様な `Tc` を編集可能なrun字間として保持します。

同じ補助情報の `SourceCharacterSpacing::numeric_tj_pair` は、通常IRで結合した二つの短い数値について、同じTJ内で実測した元operandを返します。一em未満の正の間隔、正立基線、確認済みの幅、切り抜かれていない描画が必要です。親の本文・座標・書式が変わった場合、重複する所有がある場合、三つ目のoperandを同じ親へ結合した場合は返しません。通常IRの文字列・矩形や一em以上の分離条件は変えません。返された断片が異なる表の列に属することは、利用側で原本gridと照合する必要があります。

`SourceCharacterSpacing::measured_text_fragments` は、同じ文字object内で一つの要素へ結合したTj/TJの実測断片を、ラベルや複数数値も含め二〜六十四個返します。通常IRは変更せず、各断片の実測矩形・明示基線・書式を保持します。結合時の送りの間隔が有限かつゼロ以上で、全ての幅を確認でき、回転・部分切り抜き・派生字形がない場合だけ対象とします。ラベルを含むため通常IRに結合して残る一em以上の間隔も保持します。字間変更のため隣接する別TJへ分かれた数値も、元の描画単位で保持します。既存の数値IR分離条件は変更しません。別文字objectの本文、変更された親の本文・座標・書式、重複描画、断片数上限超過では返しません。確保は既存のmetadata累積予算に含め、容量不足は解析エラーとします。literal内部の空白を分割したり、一つの断片を推定字幅で細分したりしません。表の列・行への所属は、利用側で原本罫線と別途照合する必要があります。

Word変換では、罫線で確定した隣接二列に各断片が完全に収まり、同じ物理行帯の別の二つ以上の数値行が同じ右端と基線の対応を示す場合だけ別セルへ割り当てます。文字列内の空白だけで分割せず、文字から推定した列をこの根拠には使いません。これは列への割当条件であり、実資料の全行対応・字形・太字・改ページの一致を保証しません。

ラベルと複数数値を含む実測描画では、原本で確認した列へ全断片が収まり、少なくとも二数値列の全てを別の二行が同時に裏付ける場合だけセルへ戻します。隣接する二数値だけの対にも、別の実測断片による裏付けを使えます。先頭列の名称と次列の一数値だけの対は、名称の左端と数値の右端の両方を別の二行で確認した場合に限ります。別行の裏付けも、通常の独立した本文または同じ原本へ完全一致する実測断片に限ります。同じ列内で分かれた一数値は、原本矩形の隣接差が0.05pt以内の場合だけ空白を足さずに連結します。重ね刷り・基線や左右端の不一致・literal内部の空白・列をまたぐ単一断片を根拠にはしません。この経路は断片64個・列64個・文書内文字要素8,192個を上限とし、対象外では従来出力を使います。

個別の `TJ` 位置補正がある文字列、元の文字と座標を照合できない文字、合成したOCR文字は従来の出力を使います。

## Word出力用の本文罫線

`SourceCharacterSpacing::body_rules` は、単一ページの原本で色、線幅、端点、可視範囲を確認した独立実線の候補を描画順で返します。変換時は、表・画像・段組みを含まない水平本文の行間に収まる線を、編集可能な用紙固定のDrawingML図形に変換します。

## ビルド・テスト

Rust stable（rustfmt・Clippy）とPython 3.11以上を使用します。以下はリポジトリのルートで実行します。

```sh
cargo build -p jade-pdf2docx --locked
cargo fmt --all -- --check
RUST_TEST_THREADS=1 sh scripts/check_rust_features.sh default
python3 -m unittest discover -s tests -p 'test_*.py'
```

feature検証の共通scriptは、差分crateを除いたworkspaceのClippyとテストを順に実行します。追加featureは `default` を `render`、`ocr`、`ocr-onnx` に置き換えて検証できます。実OCRの準備は [OCR runtime](ocr_runtime.md)、差分crateの検証は [PDF差分ガイド](pdf_diff.md) を参照してください。

WASMのビルド確認:

```sh
rustup target add wasm32-unknown-unknown
cargo check -p jade-pdf2docx-wasm --target wasm32-unknown-unknown --locked
```

## テストデータ

公開PDF 3件によるCLI E2Eと、入力を生成する単体・プロパティテストを使用します。出典・ライセンス・更新手順は [fixtureガイド](../fixtures/README.md) を参照してください。

```sh
cargo test -p jade-pdf2docx --test public_pdf_e2e --locked
python3 -m unittest discover -s tests -p test_fixture_hygiene.py
```

## ブラウザplayground

RustのWASM target、wasm-pack、Node.jsとnpmを用意します。

```sh
rustup target add wasm32-unknown-unknown
cd playground
npm ci
npm run build
npm run dev
```

ビルド時に `jade-pdf2docx-wasm` からブラウザ向けAPIを生成します。

## LZW本文とContentsの解決

正式なpage treeの`Contents`は、間接stream・直接配列・間接配列を解決し、参照世代・循環・型を検査します。配列の同一streamを省略せず、元の順序とstream間の描画状態を保ちます。空配列・null・欠落は空白ページとして扱います。実行回数はxrefの一意entry数とは別に、metadata・確保・累積展開の既存予算で制限します。

直接`/Filter /LZWDecode`はpure Rustで9〜12bitを復号します。直接`DecodeParms`の`EarlyChange`は0/1（既定1）、`Predictor`は1（無予測）のみ対応します。作業辞書と展開配列は共通allocation予算へ事前予約し、単一・累積展開量と協調キャンセルも適用します。破損LZWは`ParseError::Io`の`InvalidData`、未対応LZW parameterは`Unsupported`として返り、部分本文や空白文書を成功扱いしません。

Filterの配列・間接Filter/DecodeParms・LZW予測変換には未対応です。正式な`Contents`を持たないRootなし互換入力の探索や、他のcodecにおける復号不能時の診断は今回の対応範囲外です。画像だけのPDFは画像を保存してもeditable文字にはならず、OCR診断とstrict拒否は引き続き適用します。新しい公開PDFはfixtureへ追加せず、出典・権利・機密情報・全ページを確認してから、一時領域で画素・出現回数・順序と全出力ページを検証します。
