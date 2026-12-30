//! ToUnicode の無い Identity 符号化の CID フォントの字（私用面 U+F0000 + CID）を本来の字へ戻す。
//!
//! DynaFont（DF 平成明朝など）の CID は、23057 までは Adobe-Japan1 と同じ並びで、標準の表で引ける
//! （人名・地名の「頔」「嬴」「寬」など、原本の字形で 14 字を確かめた）。その先の拡張字形は標準の
//! 表に無いので、項目記号・括弧の部品・異体字など、原本の字形と照らして確かめられた対応だけを
//! 戻す（lawrenceanum の kanpo-parser が官報の原本画像で確かめた表に基づく）。分からない字は
//! 無関係な漢字にせず、げた記号（〓）にする。
use jade_pdf2docx_parser::{RAW_CID_BASE, adobe_japan1_unicode};

/// Adobe-Japan1 の最後の CID（Supplement 6）。DynaFont の拡張字形はこの後ろに並ぶ。
const LAST_ADOBE_JAPAN1_CID: u32 = 23057;

/// 対応の分からない字の代わりに置く記号。
const UNKNOWN_GLYPH: char = '〓';

/// 私用面へ移した CID の字か。
pub(crate) fn raw_cid(ch: char) -> Option<u32> {
    (ch as u32)
        .checked_sub(RAW_CID_BASE)
        .filter(|cid| *cid <= 0xFFFD)
}

/// 文字列の `index` 番目の字。
fn nth(s: &str, index: u32) -> Option<char> {
    s.chars().nth(index as usize)
}

/// 1 字の枠に組まれた括弧付きの字。縦書きのページでは縦中横に組む印を付ける（横書きの
/// ページでは [`crate::vertical_pages::rotate`] の後に印を外す）。
fn one_em(text: &str) -> String {
    crate::vertical_punctuation::mark_tate_chu_yoko(text)
}

/// 1 字の CID（Pdfium が符号位置として返した値）に対応する文字列。
fn single_glyph(code: u32) -> Option<String> {
    let text = match code {
        // 目次のページ番号の数字（〇〜九）
        0x639F..=0x63A8 => nth("〇一二三四五六七八九", code - 0x639F)?.to_string(),
        // ⑴〜⑽（原本は 1 字の枠の字形。括弧と数字の 3 字にすると行が 2 字分長くなる）
        0x630E..=0x6317 => char::from_u32(0x2474 + code - 0x630E)?.to_string(),
        // ⑪〜⑯（⑩に続く）
        0x6318..=0x631D => char::from_u32(0x246A + code - 0x6318)?.to_string(),
        // ①〜⑳
        0x632D..=0x6340 => char::from_u32(0x2460 + code - 0x632D)?.to_string(),
        // (i)〜(x)（1 字の枠の字形）
        0x6395..=0x639E => {
            const ROMAN: [&str; 10] = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"];
            one_em(&format!("（{}）", ROMAN[(code - 0x6395) as usize]))
        }
        // ㈠〜㈩（1 字の枠の字形）
        0x63B4..=0x63BD => char::from_u32(0x3220 + code - 0x63B4)?.to_string(),
        // (十一)〜(十五)（1 字の枠の字形）
        0x63BF..=0x63C3 => one_em(&format!("（十{}）", nth("一二三四五", code - 0x63BF)?)),
        // (ア)〜(ワ)（1 字の枠の字形。縦書きのページでは縦中横に組む）
        0x6541..=0x656C => one_em(&format!(
            "（{}）",
            nth(
                "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワ",
                code - 0x6541
            )?
        )),
        // (あ)〜(わ)
        0x650E..=0x6538 => one_em(&format!(
            "（{}）",
            nth(
                "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわ",
                code - 0x650E
            )?
        )),
        0x6570 => one_em("（ヲ）"),
        // 縦組み数字の小数点
        0x65E0 => "・".to_string(),
        // 横組み数字の小数点・桁区切り（CID 26064・26065）
        0x65D0 => ".".to_string(),
        0x65D1 => ",".to_string(),
        // 化学名・型式のハイフン（CID 24954・24952）
        0x617A | 0x6178 => "－".to_string(),
        // 化学名のプライム
        0x65C9 => "′".to_string(),
        // ㊟
        0x629D => one_em("（注）"),
        // (Ⅰ)・(Ⅱ)
        0x638B => one_em("（Ⅰ）"),
        0x638C => one_em("（Ⅱ）"),
        // 1 字の枠に組んだローマ数字の 13
        0x6379 => one_em("XIII"),
        // 負の数の印（縦組み用の字形）
        0x624D => "△".to_string(),
        // 2 行以上にまたがる大きな括弧の部品。最初の部品だけを括弧にする
        0x6645 | 0x6646 | 0x6649 | 0x6653 => "（".to_string(),
        0x6647 | 0x6648 | 0x664B | 0x6656 => "）".to_string(),
        0x664A | 0x664C | 0x6654 | 0x6655 | 0x6657 | 0x6658 => String::new(),
        // 行をくくる波括弧・飾り罫の部品（字ではない）
        0x62FC..=0x6303
        | 0x65B3
        | 0x65B4
        | 0x667F..=0x6682
        | 0x668A
        | 0x668D
        | 0x668F
        | 0x6692
        | 0x6699..=0x669F => String::new(),
        // 人名・地名の異体字など
        0x41BE => "婷".to_string(),
        0x41FC => "暻".to_string(),
        0x4239 => "濰".to_string(),
        0x4306 => "鄔".to_string(),
        0x4322 => "雯".to_string(),
        0x4473 => "宁".to_string(),
        0x44C6 => "廻".to_string(),
        0x4B17 => "吴".to_string(),
        0x4F2E => "灸".to_string(),
        0x4F2F => "厩".to_string(),
        0x4F34 => "鍵".to_string(),
        0x4F37 => "梗".to_string(),
        0x4F38 => "鮫".to_string(),
        0x4F3A => "杖".to_string(),
        0x4F3D => "竈".to_string(),
        0x4F41 => "斧".to_string(),
        0x4F42 => "釜".to_string(),
        0x4F45 => "籾".to_string(),
        0x4F46 => "爺".to_string(),
        0x52C7 => "刘".to_string(),
        0x5305 => "启".to_string(),
        0x5347 => "團".to_string(),
        0x55AD => "煒".to_string(),
        0x5A20 => "芦".to_string(),
        0x5A31 => "葛".to_string(),
        0x5A37 => "祇".to_string(),
        0x5A43 => "祁".to_string(),
        0x5A38 => "汲".to_string(),
        0x5A40 => "櫛".to_string(),
        0x5A51 => "榊".to_string(),
        0x5A52 => "薩".to_string(),
        0x5A53 => "鯖".to_string(),
        0x5A69 => "箭".to_string(),
        0x5A6B => "噌".to_string(),
        0x5A70 => "蛸".to_string(),
        0x5A72 => "樽".to_string(),
        0x5A78 => "鎚".to_string(),
        0x5A79 => "辻".to_string(),
        0x5A7B => "鄭".to_string(),
        0x5A86 => "楢".to_string(),
        0x5A87 => "禰".to_string(),
        0x5A8A => "這".to_string(),
        0x5A8D => "箸".to_string(),
        0x5A91 => "樋".to_string(),
        0x5A96 => "廟".to_string(),
        0x5AA1 => "蓬".to_string(),
        0x5AAD => "簾".to_string(),
        0x5B0C => "塚".to_string(),
        0x5B19 => "朗".to_string(),
        0x5B12 | 0x5B3D => "德".to_string(),
        _ => return None,
    };
    Some(text)
}

/// 2 桁の括弧付き番号の左の半分（「(1」〜「(9」）の字なら、その十の位の数字。
pub(crate) fn ordinal_left_digit(ch: char) -> Option<char> {
    let tens = raw_cid(ch)?.checked_sub(0x661C)?;
    (1..=9)
        .contains(&tens)
        .then(|| char::from_digit(tens, 10))?
}

/// 2 桁の括弧付き番号の右の半分（「1)」〜「9)」「0)」の順）の字なら、その一の位の数字。
pub(crate) fn ordinal_right_digit(ch: char) -> Option<char> {
    let ones = raw_cid(ch)?.checked_sub(0x6626)?;
    (1..=10)
        .contains(&ones)
        .then(|| char::from_digit(ones % 10, 10))?
}

/// DynaFont の Adobe-Japan1 の範囲の CID に対応する文字列。字形の違いだけを示す異体字
/// セレクタは落とす。
fn standard_glyph(code: u32, font: Option<&str>) -> Option<String> {
    if code > LAST_ADOBE_JAPAN1_CID || !font.is_some_and(|font| font.contains("DFHS")) {
        return None;
    }
    let text = adobe_japan1_unicode(u16::try_from(code).ok()?)?;
    Some(
        text.chars()
            .filter(|ch| !('\u{FE00}'..='\u{FE0F}').contains(ch))
            .collect(),
    )
}

/// 私用面へ移した CID の字を本来の字へ戻す。罫線用フォント（名前に `Line`）の字（線を字で
/// 組んだもの）は除き、対応の分からない字は〓にする。ほかの字はそのまま残す。
pub(crate) fn restore(text: &str, font: Option<&str>) -> String {
    let rule_font = font.is_some_and(|font| font.contains("Line"));
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let Some(code) = raw_cid(ch) else {
            out.push(ch);
            continue;
        };
        if rule_font {
            continue;
        }
        // 1 字の枠に左右の半分を重ねて組んだ (11)〜(99)。
        if let Some(tens) = ordinal_left_digit(ch)
            && let Some(ones) = chars.peek().copied().and_then(ordinal_right_digit)
        {
            out.push_str(&one_em(&format!("({tens}{ones})")));
            chars.next();
            continue;
        }
        match single_glyph(code).or_else(|| standard_glyph(code, font)) {
            Some(value) => out.push_str(&value),
            None => out.push(UNKNOWN_GLYPH),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 官報の本文の DynaFont。
    const DFHS: Option<&str> = Some("ABCDEF+DFHSMinchoRPro6N-W3");

    /// CID を私用面の字にする。
    fn raw(codes: &[u32]) -> String {
        codes
            .iter()
            .map(|code| char::from_u32(RAW_CID_BASE + code).unwrap())
            .collect()
    }

    /// 項目記号・目次の数字・負の数の印を戻し、括弧の部品は落とす。
    #[test]
    fn restores_known_dynafont_glyphs() {
        assert_eq!(restore(&raw(&[0x630E]), DFHS), "⑴");
        assert_eq!(restore(&raw(&[0x63B4, 0x63BD]), DFHS), "㈠㈩");
        assert_eq!(restore(&raw(&[0x632D, 0x6340]), DFHS), "①⑳");
        assert_eq!(restore(&raw(&[0x63A0, 0x63A2]), DFHS), "一三");
        assert_eq!(restore(&format!("{}100", raw(&[0x624D])), DFHS), "△100");
        assert_eq!(restore(&raw(&[0x6300, 0x668D, 0x668A, 0x6301]), DFHS), "");
    }

    /// 1 字の枠の括弧付きの字は縦中横の印を付けて戻し、印を外せば括弧付きの字になる。
    #[test]
    fn one_em_parenthesized_letters_are_marked() {
        let mut restored = restore(&raw(&[0x6541]), DFHS);
        assert_ne!(restored, "（ア）");
        crate::vertical_punctuation::unmark(&mut restored);
        assert_eq!(restored, "（ア）");
    }

    /// 括弧付きのローマ数字 (i)〜(x) と (十一)〜(十五) も 1 字の枠の字形。全角の括弧で開くと 1 字が
    /// 3〜4 字分になり、行が折り返して後の見出しを押し出す（官報 0155・0775）。
    #[test]
    fn one_em_parenthesized_numerals_are_marked() {
        for (code, expected) in [
            (0x6395, "（i）"),
            (0x639C, "（viii）"),
            (0x63BF, "（十一）"),
        ] {
            let mut restored = restore(&raw(&[code]), DFHS);
            assert_ne!(restored, expected);
            crate::vertical_punctuation::unmark(&mut restored);
            assert_eq!(restored, expected);
        }
    }

    /// 2 字で組んだ (11)〜(99) を 1 つの項目記号に戻す。
    #[test]
    fn restores_two_glyph_parenthesized_numbers() {
        for (codes, expected) in [([0x661D, 0x6627], "(11)"), ([0x661E, 0x6630], "(20)")] {
            let mut restored = restore(&raw(&codes), DFHS);
            assert_ne!(restored, expected);
            crate::vertical_punctuation::unmark(&mut restored);
            assert_eq!(restored, expected);
        }
    }

    /// 罫線用フォントの字は落とし、分からない字は〓にする。ほかの字は残す。
    #[test]
    fn drops_rule_glyphs_and_marks_unknown_ones() {
        assert_eq!(
            restore(
                &format!("a{}b", raw(&[0x5A23, 0x5A23])),
                Some("MFHSLine-W3")
            ),
            "ab"
        );
        assert_eq!(restore(&format!("第{}条", raw(&[0x7000])), DFHS), "第〓条");
    }

    /// Adobe-Japan1 の範囲の CID は標準の表で戻す（官報 0261 の「劉　嬴」、0308 の「一井義寬」、
    /// 0387 の「半田新一朗」）。ほかのフォントの CID の並びは分からないので〓にする。
    #[test]
    fn standard_cids_of_the_dynafont_are_looked_up() {
        assert_eq!(restore(&raw(&[0x446E, 0x4F4E, 0x4F51]), DFHS), "嬴寬朗");
        let other = Some("ABCDEF+OtherMincho");
        assert_eq!(restore(&raw(&[0x446E]), other), "〓");
        assert_eq!(restore(&raw(&[0x446E]), None), "〓");
    }

    /// 標準の範囲の外の異体字と、列をまたぐ波括弧の部品（官報 0087 の予算の目次）。
    #[test]
    fn extended_glyphs_confirmed_on_the_page_are_restored() {
        assert_eq!(restore(&raw(&[0x5A40, 0x5B0C, 0x5A96]), DFHS), "櫛塚廟");
        assert_eq!(restore(&raw(&[0x667F, 0x6682, 0x6680, 0x6681]), DFHS), "");
    }
}
