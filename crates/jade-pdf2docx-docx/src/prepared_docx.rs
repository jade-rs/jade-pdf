//! 本文と実段組の寸法を、梱包まで型付きで一緒に保持する。
use docx_rs::Docx;
use std::collections::BTreeSet;

/// Word本文と、その中でanchorを予約した編集可能な図形。
pub(super) struct PreparedBody {
    /// Word本文。
    pub(super) docx: Docx,
    /// 原本図形を同じ本文へ挿入するための配置。
    pub(super) chart_drawings: crate::source_chart_package::Drawings,
}

impl From<Docx> for PreparedBody {
    /// 通常の本文は別途生成する原本図形を持たない。
    fn from(docx: Docx) -> Self {
        Self {
            docx,
            chart_drawings: Default::default(),
        }
    }
}

/// docx-rsが直接表せない段幅を伴う、梱包前の文書。
pub(super) struct PreparedDocx {
    /// 用紙に固定する原本グラフの描画。
    pub(super) chart_drawings: crate::source_chart_package::Drawings,
    /// 通常のWord本文と関連部品。
    pub(super) docx: Docx,
    /// 本文XMLに出現する二段section順の実段領域。
    pub(super) column_frames: Vec<crate::column_frame::Frame>,
    /// 本文XMLに出現する縦書きsection順の段の範囲（回した座標、pt）。
    pub(super) vertical_tiers: Vec<crate::vertical_pages::tier_rules::SectionTiers>,
    /// 物理用紙の向きで表を置いた縦書き section の番号。
    pub(super) physical_table_sections: BTreeSet<usize>,
    /// 途中の section の header に置いた図の関係 ID と中身（docx-rs は最終 section の header の
    /// 図だけを部品に登録するので、梱包のときに足す）。
    pub(super) header_media: Vec<(String, Vec<u8>)>,
    /// 横書きの section の約物の連なりを詰めるか（原本が約物を半角に詰めて組んでいるとき）。
    pub(super) compress_punctuation: bool,
    /// 原本のページの縁・段の境・見出しの帯の罫線の描画。
    pub(super) page_frame_rules: crate::page_frame_rule_package::RuleDrawings,
    /// 原本のページ数（ページの縁の罫線を置く section を数えるのに使う）。
    pub(super) source_page_count: usize,
    /// 横長のページの左の余白の、原本の位置に置く柱。
    pub(super) running_heads: crate::landscape_head_boxes::RunningHeads,
    /// 本文の背面へ置く透かしの文字列。
    pub(super) overlay_texts: Vec<crate::overlays::OverlayText>,
    /// 用紙に固定する塗りつぶしの矩形。
    pub(super) filled_boxes: Vec<crate::filled_boxes::FilledBox>,
}

impl PreparedDocx {
    /// 段組を出力した順序のまま、実段幅と本文を束ねる。
    pub(super) fn new(
        docx: impl Into<PreparedBody>,
        column_frames: Vec<crate::column_frame::Frame>,
    ) -> Self {
        let PreparedBody {
            docx,
            chart_drawings,
        } = docx.into();
        Self {
            chart_drawings,
            docx,
            column_frames,
            vertical_tiers: Vec::new(),
            physical_table_sections: BTreeSet::new(),
            header_media: Vec::new(),
            compress_punctuation: false,
            page_frame_rules: Default::default(),
            source_page_count: 0,
            running_heads: Default::default(),
            overlay_texts: Vec::new(),
            filled_boxes: Vec::new(),
        }
    }

    /// 縦書きのsectionの段の範囲を添える。
    pub(super) fn with_vertical_tiers(
        mut self,
        vertical_tiers: Vec<crate::vertical_pages::tier_rules::SectionTiers>,
        physical_table_sections: BTreeSet<usize>,
    ) -> Self {
        self.vertical_tiers = vertical_tiers;
        self.physical_table_sections = physical_table_sections;
        self
    }

    /// 横書きの section の約物の連なりを詰めるかを添える。
    pub(super) fn with_punctuation_compression(mut self, compress: bool) -> Self {
        self.compress_punctuation = compress;
        self
    }

    /// 原本の `page_count` ページの、ページの縁と段の境の罫線の描画を添える。
    pub(super) fn with_page_frame_rules(
        mut self,
        rules: &crate::page_frame_rules::PageFrameRules,
        page_count: usize,
    ) -> Self {
        self.page_frame_rules = crate::page_frame_rule_package::RuleDrawings {
            pages: rules.drawings(),
            tier_pages: rules.tier_pages(),
            titles: rules.title_drawings(),
        };
        self.source_page_count = page_count;
        self
    }

    /// 用紙に固定する塗りつぶしの矩形を添える。
    pub(super) fn with_filled_boxes(mut self, boxes: Vec<crate::filled_boxes::FilledBox>) -> Self {
        self.filled_boxes = boxes;
        self
    }

    /// 本文の背面へ置く透かしの文字列を添える。
    pub(super) fn with_overlay_texts(mut self, texts: Vec<crate::overlays::OverlayText>) -> Self {
        self.overlay_texts = texts;
        self
    }

    /// 横長のページの左の余白の柱を添える。
    pub(super) fn with_running_heads(
        mut self,
        heads: crate::landscape_head_boxes::RunningHeads,
    ) -> Self {
        self.running_heads = heads;
        self
    }

    /// 途中の section の header の図を添える。
    pub(super) fn with_header_media(mut self, header_media: Vec<(String, Vec<u8>)>) -> Self {
        self.header_media = header_media;
        self
    }
}

impl From<Docx> for PreparedDocx {
    /// OCRなど通常のWord文書は段幅の補正を要求しない。
    fn from(docx: Docx) -> Self {
        Self::new(docx, Vec::new())
    }
}

impl PreparedDocx {
    /// BODYで予約したanchorに対応する描画を梱包へ渡す。
    pub(super) fn with_chart_drawings(
        mut self,
        drawings: crate::source_chart_package::Drawings,
    ) -> Self {
        self.chart_drawings = drawings;
        self
    }
}
