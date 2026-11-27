# 原本セルの明示基線を使う配置

[W3Cの公開表](https://www.w3.org/WAI/WCAG21/working-examples/pdf-table-headers/table-example-repaired.pdf)では、元のCalibri regular/boldと罫線を保持した後も、文字の最大縦誤差5.56ptが元の0.5pt許容値を超えていた。最初の変換前に固定した125項目は初回92成功、確認済みの親では123成功だった。今回、同じ評価式と許容値で124成功となり、残る1項目はヘッダー行の意味情報である。

これは基線配置を検証した時点の結果である。後続の[原本タグを使う見出し対応](source_tagged_table_headers.md)では、同じ評価の残る一項目も満たした。以下の基線配置の検証記録と初回結果は保持する。

対象は、原本の小数grid・全セルの所有・fontと容量を確認した、孤立した一ページの二次元罫線表に限る。各セルは一つの明示基線を持ち、断片の基線・font・サイズが一致する必要がある。表外の本文・画像・header/footer、回転、結合、子表、斜線がある場合や、一つでも基線が不明な場合は表全体を従来の経路へ保つ。各行高・列幅は確認済みの原本寸法と一致させる。

元の埋め込みTrueTypeについて、hheaとOS/2 typoのascent/descentが一致し、その差が一emであることを確認する。実際に使う印字ASCIIの全輪郭がこの範囲内にあることも求める。埋め込み許可はinstallable/editableに限り、制限・preview/print-only・bitmap-only・予約bitは採用しない。複雑なshaping、kerning、可変・color・bitmap・CFF・署名・VDMXを含む候補も補助経路から外す。directoryの一意性・境界・重なり、name recordの構造を検査する。

[OpenTypeのOS/2仕様](https://learn.microsoft.com/en-us/typography/opentype/spec/os2)で区別される縦metricsを、原本hheaのascent/descentへそろえる。hhea/typoのgapを0にし、Winの上下量も同じ値へ置く。元のversion、fsSelection、fsType、weight/styleを保ち、原本version3の予約bitを変更しない。glyf・loca・cmap・hmtx・hint・post等の全table bytesは維持する。未使用glyphも保持するため、no-subsetting条件も維持できる。

生成faceには、内容に基づく一意な参照名と原本の書体名を付ける。例は`JadeLineMetrics-…+Calibri-Bold`。内部のfamily/識別名とOOXML参照を合わせ、copyright・license・styleのname record bytesを保つ。整列したSFNTとchecksum/head adjustmentを再構築し、生成後の全bytesが各元fontの保存量以内にある場合だけ採用する。原本fontや解析結果は変更しない。依存、公開API、CLI、tracked PDF/fontの追加はない。

Word段落は上揃えと自然行高のatLeastを使い、段落記号にも同じfont/size/styleを設定する。段落前余白は「原本セル上辺 − 原本基線 − 出力済み文字サイズ × 原本ascent/em − 実際のWord罫線の半幅」で求める。有限・非負で、自然行boxが下辺まで収まることを確認してから、全セルと生成faceをまとめて切り替える。文字サイズは既存の半pt丸め後の値を保持し、紙・行・列を縮めない。水平配置・文字・色・太字も維持する。

印字ASCIIを先に確認し、輪郭を読む回数を一font最大95種類に抑える。生成用の文字集合も重複を除き、元fontの参照と名前衝突は一度作る索引で照合する。長い同字反復で輪郭検査を繰り返さず、font数に対する二重走査を避ける。

追加12テストには、3つの32例propertyが含まれる。元glyph/advance/hint/license/styleと予約bit、生成保存量の正確な境界、未対応文字・輪郭・権利、内部/外部名の衝突、table破損時のpanic防止と容量、基線欠損時の全体fallback、原点と縮尺の共変性を検査した。4回の実際のsemantic Redと、compile error・誤った所有輪郭fixture・診断driverの失敗を区別して保存している。7個のsource archiveは実行時の全Rust bytesと一致する。一つの失敗時点の未commit差分はformatだけであり、記録済みhashに一致する後続のGit blobから復元して区別した。

書体名の末尾を落とした中間出力は98/125となったため採用せず保持した。原本の書体名を別名の末尾へ残す失敗テストを追加し、元の評価式を通す形で修正した。125項目の評価本体は、末尾の空行を除いて確認済み親とbytes一致し、基準・許容値を変えていない。元の初回92、親123、中間98を再ラベルしない。

最終のnative・Chromium・WebKitの通常/strict計6出力は同一DOCXで、全124文字と25セル、原本のregular/boldを保持する。最大横誤差は約0.185pt、最大縦誤差は約0.05ptで、元の0.5ptを満たす。元の二つのfontとの全table比較と、実際のPDFへ埋め込まれた400/700のweightも確認した。固定したLibreOfficeDev26.8.0.0.alpha0で表示を個別確認済みで、Microsoft Word表示は未検証である。

全体検査は2,865成功・0失敗・42ignored、181グループ。846個のRustファイルは全検査・専用native/WASM build・追試の前後で一致する。native252、Chromium260、WebKit260の772結果は666成功出力・106想定拒否で、全出力bytes/エラーと両ブラウザ130件ずつの解析結果が確認済み親と一致する。実行状態を精度率にはしない。別枠の複雑なW3C表も6経路で確認済み出力と一致し、191/193の二つの座標未達を維持する。

元の90 manifestの94,063項目・93,285個の一意なファイルを再hashした。所有する別資料の0.05pt許容、NTAの元の6/62、官報40/52、CPI26/107、労働力調査36/57を維持する。日本語・数式・長文・改ページの残件も保持する。[検証台帳](../corpus/validation-verified-source-cell-baselines.json)の`component_qualified=true`は上記のセル基線配置の範囲であり、`whole_document_accepted=false`、`production_ready=false`を維持する。
