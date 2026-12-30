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
        horizontal_scale: None,
        underline: None,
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

/// 同じ高さに横に並ぶ図（官報の手順の写真の列など）は、原本の描く順（右から）によらず、左から
/// 1 つの段落に並べ、2 つ目からは原本の左端のタブ位置に置く。縦に積むとページの高さを越える。
#[test]
fn figures_side_by_side_share_one_paragraph() {
    let mut parsed = source(2, &[]);
    parsed.text_elements.retain(|text| text.page != 0);
    let at = |x0: f32, x1: f32| {
        let mut image = image(420., 750.);
        image.bounds.x0 = x0;
        image.bounds.x1 = x1;
        image
    };
    parsed.image_elements = vec![at(375., 520.), at(210., 347.), at(46., 181.)];
    let (xml, _) = package_source(parsed);
    let first = xml.find("<w:drawing>").unwrap();
    let paragraph = &xml[xml[..first].rfind("<w:p ").unwrap()..];
    let paragraph = &paragraph[..paragraph.find("</w:p>").unwrap()];
    assert_eq!(paragraph.matches("<w:drawing>").count(), 3, "{paragraph}");
    let stops = paragraph
        .split("<w:tab w:val=\"left\" w:pos=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap().parse::<i32>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(stops.len(), 2, "{paragraph}");
    assert!(stops[0] < stops[1], "{stops:?}");
}
