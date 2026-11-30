# 直接CID辞書にある元のTrueType programの保持

CIDFontとFontDescriptorが直接辞書で書かれたPDFでも、完成済みのUnicode cmapと元CIDの対応を検証し、元のfont bytesをそのままDOCXへ保存する。親PRのcmap修復経路とは分け、元からあるcmap・layout table・glyph・字幅・名前を書き換えない。

対象は正式な世代0のType0、Identity-H、CIDFontType2、CIDToGIDMap Identity、完全な2byte BMP ToUnicodeである。DescendantFontsは一要素だけとし、直接・間接の配列と、その中の直接・間接の子辞書を上限32段で解決する。FontDescriptorは完全な直接辞書で、元FontFile2 streamを世代0で参照しなければならない。親・子・descriptorの名前が一致し、一つの親だけが所有する場合に限る。

全Type0所有者とWord名を検査する。大文字小文字やPDF名escapeを復号した衝突、未解決の所有者、重複した重要key、非zero世代、名前の不一致、縦書き、非Identityのgid対応は採用しない。通常のPDFでは直接descriptorの有無を先に字句走査し、追加のobject indexを作らない。候補の試行、font数、保存量、metadata作業量と停止判定には既存の上限を使う。

Windows BMP cmapに加えてUnicodeの代替format4・format12も照合し、元CIDと異なるgidを選ぶ表を許さない。宣言された全対応の元輪郭とadvanceを検査し、PDF幅との一致または従来から許す整数丸めだけを認める。実際の抽出文字のglyph coverageは初回parse後とnative文字補完後の両方で確認する。埋め込みはeditable許可がある場合に限り、restricted、preview-only、bitmap-onlyを広げない。

この経路はfont programを再構築しないため、元の全体checksumと各tableのchecksum・重複・境界・4byte整列を確認する。cmapを追加して再構築する従来経路では、PDF内のpacked tableを従来どおり読み、出力時に整列とchecksumを作り直す。変更しないprogramに元のlayout・bitmap補助tableを残せることから、それらの機能やすべてのglyphの描画まで検証したとは扱わない。

[PDF 2.0 errata Table115](https://pdf-issues.pdfa.org/32000-2-2020/clause09.html)ではCIDFontのFontDescriptorを間接objectだけに限る記述が削除されている。実資料のPDF 1.7にもある直接辞書をこの検証経路で扱うが、旧PDF 1.7の規定まで同じだったとは説明しない。standalone fontの整列とchecksumの根拠は[OpenType仕様](https://learn.microsoft.com/en-us/typography/opentype/spec/otff)である。

気象庁・名古屋地方気象台の[東海地方の天候（令和8年10月）](https://www.data.jma.go.jp/nagoya/shosai/news/tenkou/10_tennkou.pdf)を取得し、原本の全3ページ、出典、[利用条件](https://www.jma.go.jp/jma/kishou/info/coment.html)を確認した。原本SHA-256は`4fc8d6e5371617dd23a84889d944cba85087eb8bfd3e17b7f801dea17c955e97`。原本、最初の変換、121項目のgoldと最初の点数、許容差は変更していない。取得後の再実行は既知資料であり、既存772条件や新たな未知精度率には加えない。

初回のnative通常出力は埋め込みfontがなく、丸ゴシックなどへ置き換わった。現在は元のMS MinchoとMS Gothicの2programをbyte単位でそのまま梱包する。固定したLibreOfficeDev 26.8の表示PDFでは、実際の描画codeとToUnicodeから元gidへ対応付け、MS Mincho 3,836件・MS Gothic 16件、計3,852件の非空白code出現について、展開した輪郭座標・輪郭境界・on-curve flag・UPM・advance・left side bearingが一致した。これは重複したfooterの2を含む出現数であり、文字の種類数、全可視性、空白字幅、位置、size、Word表示の証明ではない。

121項目の初回評価は45合格・69未達・7保留、現在は48合格・66未達・7保留である。改善は2ページのfont program項目と天気図の説明の対応付けである。p1のgoldが列挙するF2はspace-onlyの対応で、DOCXには含まれず、表示した空白の字幅まで独立に証明していないため、この項目全体は未達を保つ。font sizeの役割対応3項目と画像の色4項目は保留を保持し、許容差を広げていない。

原本3ページが4ページになり、概況表と平年範囲の罫線・セル配置、天気図の左セル内配置、不要な下線、見出しの一部の太字、本文の位置とfooterの原点・baselineが未達である。天気図のcaptionは現在読めるが、元の表内位置は戻っていない。native strictはOCRまたは確認が必要な画像内文字で拒否し、両browserの通常・strictは暗号化入力を拒否する。出力のない5経路を精度合格として数えない。Microsoft Wordの実表示は未確認で、production_readyはfalseである。

検証したRust sourceは`5abd577e562d0e09af73869bbf7265923229d299`、895ファイル。CID関連は53テストで、16個のproperty testを各32ケース実行した。初期の直接descriptor、直接CID子辞書、standalone全体checksum・整列について修正前のsemantic Redを保存している。誤ったfilterによる0件実行、別経路のfontまで空と期待したテスト、非整列fontのchecksum作成を誤ったfixture、footerへ表の数字も含めた評価selectorの失敗は、正しいRedや成功に読み替えない。

通常全体3,010成功・0失敗・42 ignored、180バッチ・191結果群で、workspaceのfeature統合を保持した。default Clippy、全feature・全targetのコンパイル、format、fixture hygieneも確認した。native252・Chromium260・WebKit260の既知772結果、browserの260件のinspection、労働力調査Q3の追加6結果は、検証済みの親`d17693a`と全て同じbytesまたはerrorである。W3C表2資料の12経路も既知の出力とsemantic smokeを保つ。これらから未知PDFの精度や、親に残るCPI・官報・BIPM・0.05pt位置精度の未達の解消を推定しない。

`bokuweb/lawrenceanum`の固定コミット`8322ad7895d8e15f7002c80e3f67c993edce99fd`にあるkanpo-parser/kanpo-docxを、原本の書式と編集可能な表を対応させる観点の参考にした。独自ライセンスのコードはコピーしていない。pure Rustで実装し、依存・公開API・CLI・tracked PDF/fontを追加していない。外部PDF、font、原本評価、固定出力、失敗ログはignoredの検証領域へ保存する。

検証要約は[validation-inline-cid-font-descriptors.json](../corpus/validation-inline-cid-font-descriptors.json)へ記録する。親PR #138へ積み、同一remote headと最新mainの各16チェックおよび直前のsource・tree・review確認を終えるまでdraftを保つ。
