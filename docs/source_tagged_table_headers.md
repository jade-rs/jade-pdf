# 原本のタグをWordの見出し行へ渡す

[W3Cの公開表](https://www.w3.org/WAI/WCAG21/working-examples/pdf-table-headers/table-example-repaired.pdf)の先頭5セルは、原本の構造木でTHと宣言されている。この対応をWordの先頭行の`w:tblHeader`へ保存する。同じ資料について、初回92/125、書体と原点の修正後123/125、基線配置後124/125だった元の評価は、今回125/125になった。既知資料の追試であり、新規の未知資料として数え直さない。

正式なCatalogのStructTreeRootから所属を辿り、Table直下で2〜128個のTHを持つ先頭の連続行を扱う。間接参照の世代、Pとの一致、Pgの継承、正式なpage treeへの所属を確認する。省略可能なStructElemのTypeにも対応する。各セルの整数MCIDやページ本文を指定するMCRを、子段落も含めて一つのページへ対応させる。根拠は[PDF仕様の構造木と表要素](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/PDF32000_2008.pdf)と[W3C PDF6](https://www.w3.org/WAI/WCAG22/Techniques/pdf/PDF6)である。

構造の循環、属性やページ内MCIDの重複、別streamの所有を区別する。構造の深さは32、訪問nodeとページ内IDはそれぞれ4,096、セル内の可視描画断片は256までに制限する。配列と文字の保存量を共有metadata予算へ確保前に予約し、資源上限やキャンセルを既存のエラー経路へ返す。本文の字句解析で、文字列・配列・コメント内の偽命令を実行しない。

公開Rust APIに`ParsedDocument.source_table_header_rows: Vec<ParsedTableHeaderRow>`を追加した。`ParsedTableHeaderRow.cells`はTH順の`Vec<Vec<ParsedTextElement>>`で、各セルの可視文字断片を原本描画順に持つ。位置は通常のtext_elementsと同じ表示ページ座標系である。`table_object_number`、`row_index`、`row_count`は同じ見出し群の行を識別し、`spans`は各THの明示的な`RowSpan`と`ColSpan`を保持する。手書きIRに確認済みの見出しがない場合は、追加フィールドを`Vec::new()`で初期化する。CLI、依存、保存済みの外部fixtureは追加しない。

Wordの復元先頭行へ対応させるときは、全セルの文字、順序、ページ、有限な位置、横方向の所属を確認する。原本で確認済みの基線はセル内にあることを求める。基線が不明なら縦の矩形全体も確認する。抽出用のem概算矩形はink boundsではないため、明示基線がある場合にその上端を字形の越境と混同しない。照合で空白を無視する処理は判定用だけで、実際のWord文字は変更しない。

複数行の見出しは明示された結合寸法をWordのセル構造と照合し、最初のデータ行に結合が続く場合は採用しない。同じ見出し群に対応するWord表が複数ある場合は対応を確定しない。梱包時には一意に対応した先頭行群のtrPrにtblHeaderを挿入し、既存の文字・属性・書式・寸法のXML bytesを保つ。特殊文字と数値参照を扱い、入れ子表の文字を親の照合へ混ぜない。変更を確定するまで元のXMLを保持し、再適用しても指定を増やさない。

対応範囲はTable直下のTR、ページ本文のMCID、見出し群内に収まる結合である。THead、classで指定された属性、単一行にある結合、named property、Form、inline画像、MCID内の入れ子marked contentは対象外である。対応を確認できない表では従来の出力を維持する。

追加19テストでは、所属、Pg継承、Type省略、直接MCR、切り抜き、循環、重複、別stream、非有限座標、セル横断、概算矩形と基線、特殊文字、曖昧な表、局所性、再適用を検査した。3つの32例propertyも含む。5回の実際のsemantic Redと、compile error・失敗したGreen試行を区別して保存した。最初の公開資料追試で見出しが出なかった124/125の出力も保持している。

W3C表のnative通常/strictとChromium/WebKit通常/strictの6出力は同一DOCXである。親とのZIP部品名・順序が一致し、本文XMLのtblHeader一要素を除く全bytesと、他の全部品が一致する。固定したLibreOfficeDev26.8.0.0.alpha0の一ページを個別確認し、描画PNGも親とbytes一致した。元の125項目の評価本体と許容値は変更していない。全124文字と25セル、元のregular/boldを保持し、最大横誤差は約0.185pt、最大縦誤差は約0.05ptで元の0.5ptを満たす。別の所有資料の0.05pt条件への合格は主張しない。今回の出力のMicrosoft Word表示は未検証である。

全体検査は2,884成功・0失敗・42ignored、182グループ。854個のRustファイルは全検査、専用native/WASM build、追試の前後で一致する。全feature・全targetのcargo checkも成功した。固定native252、Chromium260、WebKit260の772結果は、全出力bytes・エラーと各browser130件の解析結果が確認済み親と一致する。666成功出力と106想定拒否は実行結果であり精度率ではない。複雑なW3C表も別枠の6経路で親と一致し、191/193の二つの座標未達を維持する。

元の90 manifestの94,063項目・93,285個の一意なファイルを再hashし、元のgold・初回結果・保留した試行を維持した。官報40/52、CPI26/107、労働力調査36/57、NTA6/62や、日本語・数式・長文・改ページの既知の残件を維持する。[kanpo-parser/kanpo-docxの設計上の参照](source_typography_and_table_opening.md#参照)を継続し、今回の実装も外部コードをコピーせず独立して行った。

[検証台帳](../corpus/validation-source-tagged-table-headers.json)のcomponent_qualifiedは、この限定した原本見出し対応の範囲を示す。whole_document_acceptedとproduction_readyはfalseを維持する。
