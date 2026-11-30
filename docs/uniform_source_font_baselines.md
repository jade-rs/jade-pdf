原本のbaselineと埋め込みTrueTypeの自然な行寸法を文書全体で確認できる本文に、原本baselineから求めた上余白を使う。これまで所有font対照で見えていた2.412ptのずれを、LibreOffice 26の実描画で0.012ptへ減らした。font programme、輪郭、字幅、runの書式と字間は変更しない。

適用範囲は1～32ページ、同じ用紙寸法・先頭baseline・左端、同じhalf-pointの文字sizeを持つ横書き本文だけである。全ページ・全font・実際に出力したWord段落を先に検証し、一つでも確認できなければ文書全体を従来経路に残す。表・画像・graphics・文字背景・段組・header/footer・OCR・品質診断・回転・ruby・個別glyph配置・実際のfill-and-strokeは対象にしない。

font directoryの全tableの境界・重複・重なりを確認し、通常のTrueType輪郭・hint用tableだけを認める。hhea・OS/2 typo・Winのascent/descentが一致し、その差が一em、lineGapが0であること、埋め込み許可、実字形とadvanceを検査する。使用face間のascent/em比も一致しなければならない。GSUB/GPOSやBASE、可変fontなど、検証していない機構を持つfaceは使わない。これは一般のfontにascent−descent＝emを要求する主張ではなく、この経路の狭い適用条件である。

上余白は `page_height − first_baseline − font_size × ascent / units_per_em` をtwipへ丸めて求める。原本由来の行間の空白を保ち、同じ文字sizeを最小値とする `atLeast` 行高へ変え、最初の実文字runの書式を段落記号へ複製する。行幅は実際のhmtx・正負の字間・断片間の隙間・末尾の正のtrackingで確認する。最大2,048行・65,536文字走査・512固有字形・32fontとし、右端に0.5ptの余裕がない行も従来経路へ戻す。固定の−0.2emやrun positionによる一律補正は使わない。

初期code `07225ad8187c4f0f44969cd5fc51afb39c8d3078` の4テストは3成功・1失敗で、最小実装後に4成功となった。文字背景・折り返し・末尾tableの切断もそれぞれ失敗を先に確認してから修正した。最終の関連13件は二つの32ケースproperty testを含み、DOCX libraryは335成功だった。途中のproperty assertionのコンパイル失敗は意味上のRedとは数えず、容量不足の失敗とともにログを保持する。

固定code `84ce074de9ed6df7469893411d8628d0c8fe9f91` で、workspaceのfeature統合を保つ183コマンド・194結果グループは3,072成功・0失敗・既存42 ignoredとなった。Clippy、全feature/all-target compile、format、fixture hygieneも完了した。source台帳の913件はcrates配下のRustであり、別のWASM smoke用3件を含めたtracked Rustは916件である。容量不足後も検査対象・debug assertion・overflow checkを変えず、一並列・codegen16で実行した。

独立した固定native/WASMによるnative252、Chromium260、WebKit260の全772出力/拒否と全260 inspection、補足Q3の6出力は、直前に資格付けした比較元 `fc038b789a74150918f8e1a7aee8ae304ac2243d` と完全一致した。Q3はさらに古い初回出力とは一致しないため、初回の点数や失敗を現在の成績へ流用しない。W3Cの12 semantic smokeも通り、気象庁・和歌山の12条件は直前比較元と一致した。既存の公開資料のgoldは再採点していない。

今回の所有対照8件は、原本・字形・metrics・許容差を製品出力前に固定した既知の対照である。別字形22項目と、同じUnicode・同じ内部名で異なるprogrammeと正負Tcを持つ26項目は、実描画の字形・advance・原本programmeを照合し、各22/22・26/26となった。従来の初回成績20/22・24/26は保持する。baselineは原本120ptに対し120.012ptだった。

既知の6ページmetrics対照から分割した6件では、同じ72項目が従来66成功・6失敗から69成功・3失敗となった。整合する700/800/900のascentだけを改善し、指標の不一致2件とlineGapあり1件は従来DOCXと完全一致し、baselineの失敗も残る。native・Chromium・WebKitのdefault/strict全48出力は、各対照の実描画・字形照合済みnative DOCXと完全一致した。この一致は既知対照の結果を結ぶもので、internet資料や未見文書の精度率ではない。

Kanpo系からは原本の構造・書式・fontと実際の描画を分けて確認する考え方を参考にした。参照先は `bokuweb/lawrenceanum` の固定commit `8322ad7895d8e15f7002c80e3f67c993edce99fd` で、実装コードはコピーしていない。tracked公開PDFは既存3件のまま、追加対照のPDF/font・RAW・出力・固定実行体はignoredの検証領域に保持する。公開API・CLI・依存は変更していない。

Microsoft Wordの表示は未検証であり、表・曲線・実際の太字paint・改ページ・混合fontのbaselineなどは引き続き未達である。所有対照の改善を文書全体の合格やproduction readinessとは扱わない。hashと検証範囲は[検証台帳](../corpus/validation-uniform-source-font-baselines.json)に記録する。font指標の背景は[OpenType OS/2](https://learn.microsoft.com/en-us/typography/opentype/spec/os2)と[hhea](https://learn.microsoft.com/en-us/typography/opentype/spec/hhea)を参照する。
