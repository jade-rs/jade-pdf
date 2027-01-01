//! 中間JSONの往復と、不正入力の拒否を確認する。
use super::*;
use proptest::prelude::*;

/// 一文字と画像を持つ文書を作る。
fn sample() -> (ParsedDocument, SourceCharacterSpacing) {
    let pdf = b"%PDF-1.7\n1 0 obj\n<< /Type /Page /MediaBox [0 0 100 100] >>\nendobj\n";
    let mut document = crate::parse_pdf_bytes("sample.pdf", pdf).unwrap();
    document.embedded_fonts.push(crate::ParsedEmbeddedFont {
        font_name: "ABCDEF+日本".into(),
        bytes: vec![0, 255, 128],
    });
    (document, SourceCharacterSpacing::default())
}

/// 複製を公開しない配置情報を、直列化を通して写す。
fn copy(layout: &SourceCharacterSpacing) -> SourceCharacterSpacing {
    serde_json::from_value(serde_json::to_value(layout).unwrap()).unwrap()
}

/// 書き出したJSONを文字列で返す。
fn json(document: &ParsedDocument, layout: &SourceCharacterSpacing) -> String {
    let mut bytes = Vec::new();
    let saved = SavedDocument {
        document: document.clone(),
        layout: copy(layout),
        recognition: Vec::new(),
    };
    write_document_json(None::<&()>, &saved, &mut bytes).unwrap();
    String::from_utf8(bytes).unwrap()
}

/// 文字・fontを含む解析結果が、保存と復元で変わらない。
#[test]
fn document_survives_a_round_trip() {
    let (document, layout) = sample();
    let text = json(&document, &layout);
    let restored = read_document_json(text.as_bytes(), &ParseLimits::default()).unwrap();
    let (restored, layout) = (restored.document, restored.layout);
    assert_eq!(restored, document);
    assert_eq!(json(&restored, &layout), text);
}

/// 別形式・新しい版・構文誤りを、空の文書として受け付けない。
#[test]
fn unknown_formats_and_malformed_input_are_rejected() {
    let (document, layout) = sample();
    let text = json(&document, &layout);
    let read = |text: &str| read_document_json(text.as_bytes(), &ParseLimits::default());
    assert!(matches!(
        read(&text.replacen("\"version\":1", "\"version\":2", 1)),
        Err(DocumentJsonError::UnsupportedFormat { version: 2, .. })
    ));
    assert!(matches!(
        read(&text.replacen(FORMAT, "other", 1)),
        Err(DocumentJsonError::UnsupportedFormat { .. })
    ));
    for broken in ["", "{}", "[]", &text[..text.len() - 1]] {
        assert!(matches!(read(broken), Err(DocumentJsonError::Syntax(_))));
    }
}

/// 存在しないページや文字を指すJSONを、変換へ渡す前に拒否する。
#[test]
fn dangling_references_are_rejected() {
    let (mut document, mut layout) = sample();
    document.page_count = 0;
    let read = |text: String| read_document_json(text.as_bytes(), &ParseLimits::default());
    assert!(matches!(
        read(json(&document, &layout)),
        Err(DocumentJsonError::InvalidDocument(_))
    ));
    document.page_count = 1;
    layout.chart_label_groups.push(0..9);
    assert!(matches!(
        read(json(&document, &layout)),
        Err(DocumentJsonError::InvalidDocument(_))
    ));
}

/// 入力の大きさとページ数は、解析時と同じ上限で止める。
#[test]
fn input_size_and_page_count_are_limited() {
    let (mut document, layout) = sample();
    let text = json(&document, &layout);
    let mut limits = ParseLimits {
        max_total_decoded_bytes: text.len() as u64,
        ..Default::default()
    };
    assert!(read_document_json(text.as_bytes(), &limits).is_ok());
    limits.max_total_decoded_bytes -= 1;
    assert!(matches!(
        read_document_json(text.as_bytes(), &limits),
        Err(DocumentJsonError::Limit(_))
    ));
    document.page_count = usize::MAX;
    assert!(matches!(
        read_document_json(json(&document, &layout).as_bytes(), &ParseLimits::default()),
        Err(DocumentJsonError::Limit(_))
    ));
}

/// 認識結果は存在するページと画像だけを指せる。
#[test]
fn recognition_must_refer_to_known_pages_and_images() {
    let (document, layout) = sample();
    let page = document.pages[0].page_number;
    let missing = document.image_elements.len();
    for (page, image, valid) in [
        (page, None, true),
        (page + 1, None, false),
        (page, Some(missing), false),
    ] {
        let saved = SavedDocument {
            document: document.clone(),
            layout: copy(&layout),
            recognition: vec![PageRecognition {
                page,
                image,
                state: RecognitionState::NoText,
                lines: Vec::new(),
            }],
        };
        let mut bytes = Vec::new();
        write_document_json(None::<&()>, &saved, &mut bytes).unwrap();
        let read = read_document_json(bytes.as_slice(), &ParseLimits::default());
        assert_eq!(read.is_ok(), valid);
    }
}

proptest! {
    /// 有限な座標は、JSONの十進表記を経ても1 bitも変わらない。
    #[test]
    fn finite_coordinates_keep_every_bit(bits in any::<u32>()) {
        let value = f32::from_bits(bits);
        prop_assume!(value.is_finite());
        let (mut document, layout) = sample();
        document.pages[0].width = value;
        let text = json(&document, &layout);
        let restored = read_document_json(text.as_bytes(), &ParseLimits::default()).unwrap().document;
        prop_assert_eq!(restored.pages[0].width.to_bits(), bits);
    }
}
