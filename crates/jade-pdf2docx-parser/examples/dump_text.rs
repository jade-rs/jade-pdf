//! 解析した文字片を座標つきで出す（調査用）。usage: dump_text <pdf> [x0 y0 x1 y1]
use jade_pdf2docx_parser::{ParseOptions, parse_pdf_for_word};
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let parsed =
        parse_pdf_for_word(std::path::Path::new(&args[1]), &ParseOptions::default()).unwrap();
    let clip: Vec<f32> = args[2..].iter().map(|v| v.parse().unwrap()).collect();
    for e in &parsed.text_elements {
        let b = e.bounds;
        if clip.len() == 4 && (b.x1 < clip[0] || b.x0 > clip[2] || b.y1 < clip[1] || b.y0 > clip[3])
        {
            continue;
        }
        println!(
            "p{} x {:.1}-{:.1} y {:.1}-{:.1} fs {:.1} {:?}",
            e.page, b.x0, b.x1, b.y0, b.y1, e.font_size, e.text
        );
    }
}
