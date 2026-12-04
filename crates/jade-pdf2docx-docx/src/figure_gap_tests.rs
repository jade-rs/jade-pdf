//! 図の横にある行の後の空きに、図の高さを重ねない回帰。
use super::*;

fn image(y0: f32, y1: f32) -> ParsedImageElement {
    let mut image = source(2, &[0]).image_elements.remove(0);
    image.bounds = ParsedBounds {
        x0: 48.,
        y0,
        x1: 300.,
        y1,
    };
    image
}

/// 上の図の横の行（官報の様式の図の右上の見出しなど）の後の空きは、上の図の下端から次の図の
/// 上端までにする。行から次の図までを空けると、上の図の高さの分だけ余計に空く。
#[test]
fn a_line_beside_a_figure_does_not_add_the_figure_height_before_the_next_figure() {
    let mut parsed = source(2, &[]);
    parsed.text_elements.retain(|text| text.page != 0);
    parsed.text_elements.push(ParsedTextElement {
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
        baseline_y: Some(735.),
        page: 0,
        bounds: ParsedBounds {
            x0: 400.,
            y0: 735.,
            x1: 560.,
            y1: 746.,
        },
        font_size: 11.,
        font_name: Some("Helvetica".into()),
        fill_color: None,
        text: "FORM HEADING BESIDE THE FIGURE".into(),
    });
    parsed.image_elements = vec![image(450., 750.), image(50., 400.)];
    let (xml, _) = package_source(parsed);
    assert_eq!(xml.matches("<w:drawing>").count(), 2);
    let heading = xml.find("FORM HEADING BESIDE THE FIGURE").unwrap();
    let paragraph = &xml[xml[..heading].rfind("<w:p ").unwrap()..heading];
    let after = paragraph
        .split("w:after=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .map_or(0, |value| value.parse::<u32>().unwrap());
    // 上の図の下端 450 から次の図の上端 400 までの 50pt（1000 twips）まで。
    assert!(after <= 1000, "after={after} {paragraph}");
}
