UniJIS-UTF16-Hを宣言した文字列を、literal/hexの構文にかかわらず厳密なUTF-16BEとして復号する。ToUnicodeがある場合は既存の対応を優先し、奇数byte・不正surrogateは途中までの文字列を返さない。既存の出力容量制限を保ち、BOMやNULを後から削ってnativeとpure parserの文字列を一致させる処理は加えていない。別のencodingのliteralや既存のCID幅は変更しない。

明示的なType0とUniJIS-UTF16-Hの一意な宣言から、水平書字という事実だけを確認する。重複key、不完全な辞書、無効な世代参照、別encodingは受け入れない。原本の変換行列と合わせてbaselineを保持するが、Unicode値をCIDとみなして字幅を作らない。元のfontの字形やadvanceが確認できたとは扱わない。

また、footerと確認できない`-1-`などの文字列を本文から黙って落とす処理を修正した。装飾付きの番号を移せない場合は本文に残す。既存の裸数字の選択経路は別に残っており、あらゆるページ番号の欠落を解消したという変更ではない。

追加のfooter選択は3〜32ページの文書に限定する。先頭から3ページ以上の連続したASCII hyphen付き番号と、必要なら無番号の末尾だけを扱う。単一runと元の単一spanが完全な文字列・位置・fontで一意に対応し、ページ寸法、実際のWord run書式、原本baselineと中央位置が揃うことを確認する。同じ高さの別本文、塗り・画像・対角線、曖昧な候補、構造化から落ちた末尾番号がある場合は移動しない。clip済みの文字boxを加工せず、確認したbaselineからfooter距離を求め、無番号の末尾ではfooter継承を解除する。無番号の表紙の後から始まる番号、全角記号のfooter役割、33ページ以上はこの追加選択の対象外で、未確認の文字列は本文に残る。

公開API経由を含む24テストを追加した。UTF-16復号は2成功・6失敗から8成功、水平書字は1成功・4失敗から5成功、未移動の装飾番号は0成功・4失敗から4成功となった。部分連番は2成功・2失敗から4成功となり、追加のrun所有・末尾欠落・対角線の反例では4成功・3失敗を確認してから7成功とした。Unicode、容量境界、参照世代、座標移動、不正候補にはproperty testを用いた。

固定code `ddd29947213851b3b4697eb271b3cf4797f5a5a4` の全tracked Rust 926件をgit archiveと照合した。converter workspaceのdefault feature統合を保った184コマンド・195結果グループで3,107成功・0失敗・既存42 ignoredとなった。parserは1,217成功・27 ignored、DOCXは342成功である。default Clippy、全feature/all-target compile、format、fixture hygieneも成功した。defaultテストはjade-pdf-diffを除き、全feature compileは含む。debug assertion・overflow check・テスト範囲は減らしていない。以前「装飾番号が消えること」を期待していた所有テスト2件は、最初の失敗・元ソース・実行体を保持し、文字保持と裸数字の既存動作を検査する期待へ更新した。テストの削除やignore追加は行っていない。

固定native252、Chromium260、WebKit260の全772出力・拒否と260 browser inspectionは、PR175の資格付け済みcode `7325d8c3628e9001390aa59cc06e92a944eb29d9` と一致した。W3C・Q3・気象庁・和歌山・所有font対照13資料の78条件も一致し、既存850条件の互換性を保った。これらは既知資料の回帰検査で、未見文書の精度率ではない。以前の字形・advanceの確認は同じDOCXバイトにだけ結び付け、Q3・気象庁・和歌山などの原本goldは今回再採点していない。153入力と11,793証拠ファイルを再照合した。

[人口推計2026年11月報](https://www.stat.go.jp/data/jinsui/pdf/202611.pdf)は[前のForm修正](bounded_form_rule_occlusion.md)で取得した同じ原本6ページを使用した。最初の変換前に固定した240項目、原本、初回出力、許容差を維持する。新規取得の未見資料や精度率として数えない。[掲載ページ](https://www.stat.go.jp/data/jinsui/2.htm)・[利用条件](https://www.stat.go.jp/info/riyou.html)を確認した集計資料で、PDF・font・logoはignoredのローカル評価領域だけに保持する。ロゴやfontの再配布権は推定しない。

| 同じ240項目 | 初回 PASS / FAIL / UNVERIFIED | 直前のPR175 | 今回 |
| --- | --- | --- | --- |
| native | 16 / 206 / 18 | 16 / 206 / 18 | 19 / 203 / 18 |
| Chromium | 17 / 205 / 18 | 19 / 203 / 18 | 19 / 203 / 18 |
| WebKit | 17 / 205 / 18 | 19 / 203 / 18 | 19 / 203 / 18 |

固定native・Chromium・WebKitでdefault/strictの6条件を実行した。通常出力は全14,895非空白文字を編集可能な本文・一意なfooter部品に保持し、`-1-`〜`-5-`の15文字も含む。nativeの予定表の行・セル対応は14/16から16/16になった。両browserは元から確認済みの16/16を保つ。nativeの通常DOCXは全9ページを個別確認・採点済みの候補とbyte単位で一致し、その描画と240評価だけを再利用した。browserの通常DOCXは両engineで同一で、変更した全9ページを改めて描画・個別確認・採点した。nativeとbrowserのXML差は英語注記2か所の空白であり、同一出力とは扱わない。

原本6ページに対してnativeは9ページ、browserも11から9ページになったが、原本との改ページ一致は未達である。主要な13列・10列・11列の表が部分的な3列表や本文となり、罫線・枠・下線・文字位置が失われる。描画には数字・句点の欠落と余分なheader・繰り返しfooterがあり、編集可能な文字総数の一致だけでは合格にしない。文字size・全字形/advance・強調の18項目も未確認のまま残す。3経路のstrictはForm等の品質診断により拒否し、出力がない経路を精度合格にしない。Microsoft Wordは未確認で、固定LibreOffice 26での検査である。

符号化・水平書字の参照はAdobeの[固定UniJIS-UTF16-H CMap](https://raw.githubusercontent.com/adobe-type-tools/cmap-resources/f5cf3bca7fdfeaceb77aa82847e974f2306c20b4/Adobe-Japan1-7/CMap/UniJIS-UTF16-H)とした。CMapのCID表やglyph幅表は製品へ取り込んでいない。kanpo-parser/kanpo-docxからは原本の文字・書式・表の所属を先に確認する考え方を参考にし、`bokuweb/lawrenceanum`の固定commit`8322ad7895d8e15f7002c80e3f67c993edce99fd`のcustom licenseのコードはコピーしていない。pure Rustで実装し、依存・公開API・CLI・tracked PDF/fontは追加していない。

[検証台帳](../corpus/validation-unijis-utf16-footer-evidence.json)に固定実行体と証拠を記録する。tracked公開PDFは既存3件のままである。元資料・gold・初回成績・失敗・保留試作を保持し、この局所改善を文書全体の合格やproduction readinessとは扱わない。
