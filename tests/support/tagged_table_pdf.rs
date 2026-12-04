//! 原本との対応検証に使う、自作の有効xref付きタグ表。公開PDFや製品parserを流用しない。
/// xref・ParentTreeを持つ二列三行の所有PDFを、保存fixtureなしで作る。
pub fn pdf_with(
    tagged: bool,
    header_row: usize,
    duplicate_mcid: bool,
    edit: impl FnOnce(&mut Vec<String>),
) -> Vec<u8> {
    let mut content = String::from(
        "0.5 w 40 40 m 240 40 l S 40 80 m 240 80 l S 40 120 m 240 120 l S 40 160 m 240 160 l S 40 40 m 40 160 l S 140 40 m 140 160 l S 240 40 m 240 160 l S\n",
    );
    for (i, text) in ["Hleft", "Hright", "Aleft", "Aright", "Bleft", "Bright"]
        .iter()
        .enumerate()
    {
        let mcid = if duplicate_mcid && i == 1 { 0 } else { i };
        content.push_str(&format!(
            "/P << /MCID {mcid} >> BDC BT /F1 12 Tf 1 0 0 1 {} {} Tm ({text}) Tj ET EMC\n",
            50 + i % 2 * 100,
            140 - i / 2 * 40
        ));
    }
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {} >>", if tagged { "/StructTreeRoot 6 0 R /MarkInfo << /Marked true >>" } else { "" }),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R /StructParents 0 >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
        "<< /Type /StructTreeRoot /K 7 0 R /ParentTree 17 0 R >>".into(),
        "<< /Type /StructElem /S /Table /P 6 0 R /K [8 0 R 9 0 R 10 0 R] >>".into(),
    ];
    for row in 0..3 {
        objects.push(format!(
            "<< /Type /StructElem /S /TR /P 7 0 R /Pg 3 0 R /K [{} 0 R {} 0 R] >>",
            11 + row * 2,
            12 + row * 2
        ));
    }
    for i in 0..6 {
        objects.push(format!(
            "<< /Type /StructElem /S /{} /P {} 0 R /K {i} >>",
            if i / 2 == header_row { "TH" } else { "TD" },
            8 + i / 2
        ));
    }
    objects.push("<< /Nums [0 [11 0 R 12 0 R 13 0 R 14 0 R 15 0 R 16 0 R]] >>".into());
    edit(&mut objects);
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = vec![0];
    for (i, body) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for offset in &offsets[1..] {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    bytes
}

/// 基本の構造木とMCIDの所有PDFを作る。
pub fn pdf(tagged: bool, header_row: usize, duplicate_mcid: bool) -> Vec<u8> {
    pdf_with(tagged, header_row, duplicate_mcid, |_| {})
}
