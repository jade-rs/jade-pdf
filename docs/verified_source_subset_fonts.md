# 元のUnicode cmapを持つWinAnsi subsetの再利用

W3Cの[公開された表のサンプル](https://www.w3.org/WAI/WCAG21/working-examples/pdf-table-headers/table-example-repaired.pdf)を、最初の変換前に全ページ確認し、125項目の原本基準を固定した。最初のnative・Chromium・WebKitの通常/strict計6出力は同一で、92項目を満たした。Calibriのregular/boldが代替書体に変わり、セルの物理位置も一致しなかった。この初回値と元の許容誤差は保持する。

元のTrueType fontにはWindows Unicode cmapがあるが、宣言された未使用字形の一部は輪郭を省いていた。従来の全字形検査だけでfont全体を捨てず、必要な字形を確認できる限定した経路を追加する。

明示WinAnsiEncoding、Nonsymbolic、単一の世代0 TrueType resourceとdescriptor、重要属性が一意な完成辞書、BaseFont/FontNameの一致を求める。ToUnicodeの宣言は単byteの印字ASCIIと同じUnicodeに限る。Windows(3,1) format4 cmapで、宣言された文字だけでなく、抽出済みの同名fontで実際に使う全印字文字にも字形と輪郭が必要になる。対応表にAだけがあっても、本文のBの輪郭がなければ公開しない。複雑なshaping・可変・color・bitmap・CFFなどはこの補助経路に含めない。

[ISO 32000-1 §9.6.6.4](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/PDF32000_2008.pdf)の明示WinAnsi/nonsymbolic TrueTypeの字形選択を使う。原本のToUnicodeに不整合なcodespaceがある場合も、ASCIIの宣言が字形選択を裏付けるかだけを確認し、Unicode復号のlookupやcodespaceを変更しない。fontのcmap、glyf、hmtx、hhea、nameなども変更しない。既存の埋め込み許可・累積保存予算・停止判定を維持し、依存、公開API、CLI、tracked PDF/fontは追加しない。

fontだけを復元した中間出力は86/125へ悪化したため、採用せず保持した。確認済み小数gridの原点に整数推定と罫線余白が重なっていた。別の失敗テストを先に追加し、本文・画像・header/footer・結合・子表・斜線のない単一ページの単一表だけで、原本の行高/列幅/セル所有/文字容量を確認した上で、罫線中心から実際のWord罫線の半幅を引く。複数ページには適用せず、fontのem boxを可視inkの境界として扱わない。

最終の同じ6経路は同一DOCXとなり、元の125項目中123を満たす。25セルの物理形状、12本の軸、元のregular/bold書体を保持する。元のfont2個はDOCXの難読化を解除した全bytesが原本と一致する。残る2項目はヘッダー行の意味情報と文字の縦位置であり、最大縦誤差5.56ptは元の0.5ptを超える。横誤差は約0.185pt。Microsoft Wordでは未検証で、LibreOfficeによる確認をWordの表示保証にはしない。

官報の記事案内では、新たに再利用したMS-Mincho/MS-PGothicは番号など31個のASCII用であり、日本語本文の書体復元を意味しない。原本1,622字はすべて元のページ上に表示され、3表と9灰色ヘッダーを保持する。元の52項目は変更前後とも40成功・9未達・3未確認。斜線4本はOOXMLに存在するが現在のLibreOffice表示では消え、フッター位置や書体・サイズの元の条件も未達である。

BIPMの資料は変更前後とも全646文字を保持する。641という値は`tt`等の合字をまとめたグリフレコード数であり、5文字の欠落ではない。原本24行96セルの所有と文字を照合した。指数の相対基線は原本5.994ptに対して表示7.25ptで未達、原本1ページは2ページとなる。元の7項目は変更前後とも4成功・3未達で、色・枠・画像配置を含む全図の受入れは未完了。

実際の失敗テスト、誤った所有fixtureによる失敗、compile error、86/125の中間結果も区別して保存した。9個の失敗時点のsource archiveは、実際に実行した全Rust bytesと照合済み。最終検査は2,853成功・0失敗・42ignored、181グループ。840個のRustファイルは検査・native/WASM build・追試の前後で一致する。native252、Chromium260、WebKit260の772結果は666成功出力・106想定拒否で、実行状態を精度率として扱わない。確認済み親とのRAW差分4結果はBIPMと官報の通常出力に限り、変わった8ページを個別確認した。BIPMのブラウザ出力はnativeとRAW一致し、同じ表示確認へ結び付く。

元の90 manifestの94,063項目・93,285個の一意なファイルを再hashし、原本基準と初回結果を維持した。NTAの初回6/62、複雑なW3C表の未達2項目、日本語長文・数式・改ページの既知の問題も残る。[検証台帳](../corpus/validation-verified-source-subset-fonts.json)の`component_qualified=true`は上記の限定した再利用と罫線原点の範囲を表す。`whole_document_accepted=false`と`production_ready=false`を維持する。
