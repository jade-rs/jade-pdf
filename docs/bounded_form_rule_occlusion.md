離れた位置に描画されるForm XObjectによって、確認済みの表の縦罫線をページ全体から消していた処理を修正した。Formの必須BBoxと変換を安全に解決できる場合だけ、その範囲と交差する罫線を無効にする。例えば、ページ下部のノンブルFormが本文の表と交差しなければ、同じTJに含まれる隣接セルの文字を分離する根拠を保てる。

これはFormの内容を描画・復元する実装ではない。UnsupportedFormの品質診断も残る。不明なXObject、画像、不正なDo、解決不能なFormは従来どおりページ全体の根拠を無効にする。表がFormの変換済みBBoxと重なる場合も根拠を保たない。

resource辞書・XObject辞書のサイズ、関連keyの重複、間接参照の世代、Subtype、FormType、BBoxとMatrixの要素数・数値を検査する。BBoxは必須で、Matrixの省略時は恒等変換とする。現在のCTMとForm Matrixから四隅の外接矩形を計算するが、単なるf64計算後の丸めでは、f32の途中丸めや桁落ちを含む座標を覆えなかった。そのため固定長の区間演算で各加算・乗算を外側へ丸め、合成変換と段階的変換の両方を覆う。途中のf32 overflowも解決不能として扱う。これは検証した変換モデルの保守的な上限であり、任意のrendererや原本数値の完全な再現を主張しない。

公開API経由の回帰2件で、離れたBBoxではセルの「日」「本」が分離され、重なり・Form Matrix・親CTMによる交差では未確認の「日本」を分離しないことを確認した。初回は1成功・1失敗で、最小実装後に2成功となった。補助9件には32ケースのproperty testが含まれ、参照・不正入力・桁落ち・通常のf32と融合演算・途中overflowを検査する。桁落ちの修正前は5成功・2失敗、f32評価の追加後は6成功・2失敗、overflowの追加試験は0成功・1失敗を確認し、最終9成功となった。容量不足やテストfixtureの誤りは意味上のRedとは分けて保存している。

固定code `7325d8c3628e9001390aa59cc06e92a944eb29d9` の全tracked Rust 920件を凍結したgit archiveと照合した。workspaceのfeature統合を維持する183コマンド・194結果グループで3,083成功・0失敗・既存42 ignoredとなった。parserは1,204成功・27 ignored、DOCXは335成功である。default Clippy、全feature/all-target compile、format、fixture hygieneも完了した。通常CLIの実行権限・Mach-O・サイズ・起動も確認し、途中の容量不足で壊れた実行体とログは保持した。検査対象、debug assertion、overflow checkは減らしていない。

独立した固定native/WASMでnative252、Chromium260、WebKit260の全772出力・拒否と、全260 browser inspectionが、PR164の資格付け済みcode `84ce074de9ed6df7469893411d8628d0c8fe9f91` と一致した。W3C・Q3・気象庁・和歌山・所有font対照13資料の補足78条件も出力・拒否が一致した。この850条件は既知資料の互換性検査であり、精度率ではない。古い初回goldや失敗を現在の成績へ流用せず、所有対照の字形・advanceの証拠も同じDOCXバイトにだけ結び付けた。

新たに[総務省統計局の人口推計2026年11月報](https://www.stat.go.jp/data/jinsui/pdf/202611.pdf)を取得し、製品出力前に原本6ページを全て確認し、240項目と許容差を固定した。[掲載ページ](https://www.stat.go.jp/data/jinsui/2.htm)と[利用条件](https://www.stat.go.jp/info/riyou.html)を確認し、出典・加工表示を記録した。PDL1.0/CC BY互換の利用条件を確認した集計資料であり、ロゴやfontの再配布許諾を推定していない。PDF・font・出力はignored領域のローカル評価だけに保持する。

| 同じ240項目 | 初回 PASS / FAIL / UNVERIFIED | 今回 PASS / FAIL / UNVERIFIED |
| --- | --- | --- |
| native | 16 / 206 / 18 | 16 / 206 / 18 |
| Chromium | 17 / 205 / 18 | 19 / 203 / 18 |
| WebKit | 17 / 205 / 18 | 19 / 203 / 18 |

予定表の編集可能な行・セル対応は14/16から16/16となった。変更したbrowser DOCXの全11描画ページを確認し、同じ原本・gold・許容差で採点した。最終codeでもnative・両browserのdefault/strict全6条件を実行し、同じ描画・採点済みDOCXと一致した。strictはForm等の診断により3経路とも拒否し、合格とは数えない。

原本6ページに対しnativeは9ページ、browserは11ページのままである。主表の列・罫線・枠・下線・改ページ、nativeのノンブル15文字の欠落は未解決で、文字size・全字形/advance・強調の18項目も未確認のまま残る。UniJIS-UTF16-Hの復号とfooterの扱いは別の課題であり、この変更で解決したとは扱わない。Microsoft Wordは未検証で、固定LibreOffice 26による確認である。

Formの根拠は[ISO 32000-1 §8.10 / Table 95](https://opensource.adobe.com/dc-acrobat-sdk-docs/standards/pdfstandards/pdf/PDF32000_2008.pdf)を参照した。float座標変換の検討には[PDFiumの固定版](https://pdfium.googlesource.com/pdfium.git/+/refs/heads/chromium/7977_8/core/fxcrt/fx_coordinates.cpp)も参照した。Kanpo系からは原本の表構造・書式・fontと実描画を別々に照合する考え方を参考にし、`bokuweb/lawrenceanum` の固定commit `8322ad7895d8e15f7002c80e3f67c993edce99fd` のコードはコピーしていない。

公開API・CLI・依存は変更せず、tracked公開PDFは既存3件のままである。[検証台帳](../corpus/validation-bounded-form-rule-occlusion.json)に固定実行体・source・証拠のhashと範囲を記録した。この局所改善を文書全体の合格やproduction readinessとは扱わない。
