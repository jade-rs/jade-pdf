#!/bin/sh
# ページ画像をHTTPの文字認識サービスへ送り、応答のJSONを標準出力へ書く。
# jade-pdf2docxの --ocr-command に指定する。設定は環境変数で渡す。
#   OCR_URL       送信先（必須）
#   OCR_FIELD     multipartの項目名（既定: file）
#   OCR_USER      Basic認証の利用者名（省略可）
#   OCR_PASSWORD  Basic認証のパスワード（省略可）
set -eu

: "${OCR_URL:?OCR_URL is required}"
[ "$#" -eq 1 ] || { echo 'usage: ocr_http.sh <page.png>' >&2; exit 2; }

# 認証情報は、ほかの利用者からも見えるプロセスの引数に載せず、標準入力の設定で渡す。
config=
if [ -n "${OCR_USER:-}" ]; then
  escaped=$(printf '%s:%s' "$OCR_USER" "${OCR_PASSWORD:-}" | sed 's/[\\"]/\\&/g')
  config="user = \"$escaped\""
fi
printf '%s\n' "$config" | curl --config - --silent --show-error --fail \
  --max-time 120 --form "${OCR_FIELD:-file}=@\"$1\";type=image/png" "$OCR_URL"
