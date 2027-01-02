# 変換の入力・出力・実行方法

CLIの`jade-pdf2docx`が受け付ける入力、JSONでの受け渡し、外部OCR、HTTPサーバーの使い方です。
オプションの一覧は`cargo run -p jade-pdf2docx -- --help`で確認できます。

## 暗号化されたPDF

パスワードなしで開け、文字のコピーが許可されたPDFは、そのまま変換します。
コピー禁止のPDFは既定で拒否します。内容を取り出す権限がある場合だけ、`--allow-copy-restricted`を付けます。

```sh
jade-pdf2docx input.pdf output.docx --allow-copy-restricted
```

開くためにパスワードや証明書が必要なPDFは変換できません。

## 壊れたPDF

参照表やobjectの定義が壊れたPDFは、PDFiumで読み直してから変換します。
この場合は警告`structure_repaired`を出します。`--strict`では変換しません。

元ファイルにも定義がないobjectは、PDFの規則に従って空の値として扱います。

## 画像

復号した画像は元の画素を保ちます。対応する圧縮方式はFlate、LZW、ASCII85、ASCIIHex、RunLength、JPEG、JPEG 2000、CCITTです。

本文に直接書かれた画像（`BI`～`EI`）は、ファイルを変換するときに通常の画像として扱います。
画像の終わりを確定できない場合は警告`unsupported_inline_image`を出し、そのページの後続の描画は一部欠けることがあります。

独自の復号で読めない画像は、その画像だけをPDFiumで描画します。この場合は警告`image_rendered_natively`を出します。
元の画素と一致する保証はないため、`--strict`では変換しません。

画像に合成モードやソフトマスクが指定されている場合は、その効果を適用せず画像だけを残します。
この場合は警告`image_effect_ignored`を出し、`--strict`では変換しません。

文字も画像もなく、図形だけが描かれたページは、ページを描画した画像を1枚置きます。
この場合は警告`page_rendered_as_image`を出します。図形は編集できず、`--strict`では変換しません。
罫線だけの表は、画像ではなく編集できる表にします。

## 透かし

本文の行に重なる大きな文字と画像は、透かしとして本文の背面に置きます。
文字は編集できるテキストボックスになり、本文の行には混ざりません。
傾いた文字は、本文に重ならない場合も、原本の角度のままテキストボックスにします。
見出しの横に並ぶロゴなどの画像も背面に置き、横の行を押し下げません。

## 塗りつぶしと枠の矩形

表や罫線に触れない矩形は、塗りつぶしと枠を本文の背面の図形にします。
破線の枠は、線の長さが近いWordの破線（点線、短い破線、長い破線、一点鎖線など）にするため、間隔は原本と少し違うことがあります。
別々の矩形の中に並ぶ文字は、タブで原本の位置に置きます。

矩形などの塗りつぶし、画像、注釈で隠した文字は、変換後のDOCXにもJSONにも残しません。塗りの色は問いません。
ページを描画して見えない文字だけを除くため、蛍光ペンの下の文字や、一部がはみ出して見える文字は残ります。
半透明の図を下の文字ごと画像に焼き込むソフト（Microsoft Print to PDFなど）のPDFでは、画像に写っている文字も残します。
文字を隠していた注釈は、同じ位置の図形にします。

> [!WARNING]
> 次の文字は、原本で見えなくても変換後に残ります。秘密の文字を消す目的には使わないでください。
>
> - 後から描いた画像がページの半分以上を占めるページの、写真や字が写っている場所の文字。スキャンしたPDFの認識結果と区別できないためです。何も写っていない場所の文字は除きます
> - ブラウザー版（WASM）で変換したPDFの、次の文字
>   - ページの半分以上を占める画像で隠した文字
>   - 透明度・合成・切り抜きの設定から、不透明と確認できない塗りつぶしと画像で隠した文字
>   - 外観（`/AP`）のない注釈で隠した文字
>   - Microsoft Print to PDFで作ったPDFの、画像で隠した文字
>
> ブラウザー版はページを描画しないため、塗りつぶし・画像・注釈の形に文字の枠が収まり、隠れたと確認できる文字だけを除きます。

## 大きなPDF

既定では、入力128 MiB、1,000ページなどの上限があります。
上限を超えるPDFは、倍率を指定して変換します。倍率は1～64の整数です。

```sh
jade-pdf2docx input.pdf output.docx --limit-scale 4
```

倍率を上げると、変換に使うメモリの上限も上がります。倍率はOCRの画素数と文字数の上限にも掛かります。

`--ocr`は、既定では1文書の合計を1億画素までにします。A4なら、150 DPIで46ページ、300 DPIで11ページまでです。
`--ocr-command`は1ページずつ描画して捨てるため、合計の画素数ではなく、1ページの画素数とページ数で制限します。

## JSONでの受け渡し

解析結果をJSONに保存し、後からDOCXへ変換できます。

```sh
jade-pdf2docx input.pdf document.json --to json
jade-pdf2docx document.json output.docx --from json
```

JSONは次の形です。`version`が異なるJSONは読み込みません。

```json
{"format": "jade-pdf-document", "version": 1, "properties": {}, "document": {}, "layout": {}}
```

- `properties`: 暗号化、フォーム、電子署名、添付、言語、PDF/A・PDF/UAの宣言、ファイル識別子。DOCXへの変換には使いません
- `document`: ページ、文字、罫線、画像、フォントと品質の警告
- `layout`: 字間など、Wordの配置に使う補足情報
- `recognition`: OCRを指定したときの認識結果。ページ、行の文字、位置を持ちます

`--to json`と`--to extract`は、`--ocr-command`や`--ocr`と併用できます。JSONからDOCXを作るときは、保存した認識結果を使います。

Rustからは、`export_pdf_to_document_json`と`convert_document_json_to_docx`を使います。

## Adobe PDF Extract形式のJSON

`--to extract`は、行・表・画像を、Adobe PDF Extract APIと同じ項目名のJSONで保存します。

```sh
jade-pdf2docx input.pdf extract.json --to extract
jade-pdf2docx extract.json output.docx --from extract
```

- `elements`: 読む順の要素。`Path`は`//Document/P`、`//Document/Table/TR/TD/P`、`//Document/Figure`などです。位置は`Bounds`に左・下・右・上の順で持ちます
- `extended_metadata`: 暗号化、フォーム、電子署名、言語、PDF/A・PDF/UAの宣言など
- `pages`: ページの寸法と回転

本文は1行を1要素にします。見出しやリストの種類は判定せず、すべて`P`にします。
読み込むときに本文の`Bounds`がないか、並びが違うと、本文を省かずにエラーにします。
画像は、独自の項目`png_base64`に入れます。Adobeの出力のように画像が別ファイルのJSONを読むと、その画像は省かれます。

罫線の種類や字間は保存しません。PDFから直接変換したときと同じDOCXが必要な場合は、`--to json`を使ってください。

Rustからは、`export_pdf_to_extract_json`と`convert_extract_json_to_docx`を使います。

## 外部OCR

`--ocr-command`に、文字認識を行うプログラムを指定します。

```sh
jade-pdf2docx scan.pdf output.docx --ocr-command ./recognize --ocr-dpi 300
```

ページの描画にはPDFiumを使うため、`pdftoppm`は不要です。
文字認識が必要なページごとに、ページ画像（PNG）のパスを引数に付けてプログラムを実行します。
プログラムは、認識した行を次の形のJSONで標準出力に書きます。

```json
{"lines": [{"text": "認識した文字", "bounds": [120, 80, 640, 128]}]}
```

`bounds`は左・上・右・下の順で、画像の左上を原点とする画素数です。
`lines`が空なら、文字のないページとして画像を残します。

Google Cloud Visionの応答（`fullTextAnnotation`、またはそれを1件含む`responses`）も、そのまま受け付けます。

### HTTPの文字認識サービスを使う

`scripts/ocr_http.sh`は、ページ画像をサービスへ`multipart/form-data`で送り、応答を返します。実行には`curl`が必要です。

```sh
export OCR_URL=https://ocr.example.com/recognize
export OCR_USER=user
export OCR_PASSWORD=password
jade-pdf2docx scan.pdf output.docx --ocr-command ./scripts/ocr_http.sh
```

画像の項目名は`OCR_FIELD`で変更できます。既定は`file`です。認証が不要なら`OCR_USER`を省きます。
ページ画像は指定した送信先へ送られます。機密文書では、送信先を確認してから使ってください。

## HTTPサーバー

ブラウザーやほかのプログラムから変換するためのサーバーです。

```sh
cargo build --release -p jade-pdf2docx -p jade-pdf2docx-server
target/release/jade-pdf2docx-server
```

| メソッドとパス | 動作 |
| --- | --- |
| `GET /` | PDFを選んで変換する画面 |
| `GET /health` | 起動の確認 |
| `GET /version` | バージョン |
| `POST /convert` | PDFを変換し、ZIPを返す |

`POST /convert`は`multipart/form-data`を受け取ります。
`file`は100件まで指定できます。`formats`は`docx`、`json`、`extract`をカンマで区切って指定します。

```sh
curl --form file=@input.pdf --form formats=docx,json --output result.zip http://127.0.0.1:8080/convert
```

ZIPの`conversion/report.json`に、ファイルごとの成否と警告を記録します。
外部OCRなどが出したその他のメッセージは、応答に含めず、サーバーの標準エラーに書きます。

受信中と順番待ちの要求が同時変換数の4倍に達すると、新しい要求には503を返します。

設定は環境変数で変更します。

| 変数 | 既定値 | 内容 |
| --- | --- | --- |
| `LISTEN` | `127.0.0.1:8080` | 受け付けるアドレス |
| `JADE_PDF2DOCX_BIN` | サーバーと同じフォルダー | 変換CLIのパス |
| `CONVERTER_OPTIONS` | なし | 全ての変換に付けるCLIのオプション。空白で区切る |
| `PASSWORD` | なし | 利用に必要なパスワード |
| `TLS_CERT` | なし | 通信の暗号化に使う証明書のファイル（PEM） |
| `TLS_KEY` | なし | 証明書の秘密鍵のファイル（PEM） |
| `MAX_UPLOAD_BYTES` | 209715200 | 1回の送信の上限 |
| `MAX_CONCURRENT_CONVERSIONS` | 2 | 同時に変換する数 |
| `CONVERSION_TIMEOUT_MS` | 300000 | 1ファイルの制限時間 |

コピー禁止のPDF、大きなPDF、外部OCRを扱うには、`CONVERTER_OPTIONS`で許可します。

```sh
CONVERTER_OPTIONS="--allow-copy-restricted --limit-scale 4" target/release/jade-pdf2docx-server
```

### 認証

`PASSWORD`を設定すると、`/health`以外の利用にパスワードを求めます。
`127.0.0.1`などの自分のコンピューター以外から接続を受け付けるには、設定が必要です。設定がなければ起動しません。

ブラウザーでは、表示された入力欄にパスワードを入れます。ユーザー名は何でも構いません。
プログラムからは、Basic認証か`Authorization: Bearer <パスワード>`で送ります。

```sh
curl --user user --form file=@input.pdf --output result.zip http://192.0.2.10:8080/convert
```

### 通信の暗号化

`TLS_CERT`と`TLS_KEY`を設定すると、HTTPSだけで受け付けます。
中間証明書は、`TLS_CERT`のファイルでサーバーの証明書の後ろに続けます。

```sh
TLS_CERT=server.crt TLS_KEY=server.key PASSWORD=... LISTEN=0.0.0.0:8443 target/release/jade-pdf2docx-server
```

証明書は起動時に読みます。更新した場合は、サーバーを再起動してください。

設定がない場合、通信は暗号化されません。ほかのコンピューターから使う場合は、証明書を設定するか、HTTPSに対応したプロキシの内側に置いてください。
