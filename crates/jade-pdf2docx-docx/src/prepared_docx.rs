//! 本文と実段組の寸法を、梱包まで型付きで一緒に保持する。
use docx_rs::Docx;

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
    pub(super) vertical_tiers: Vec<Vec<(f32, f32)>>,
    /// 途中の section の header に置いた図の関係 ID と中身（docx-rs は最終 section の header の
    /// 図だけを部品に登録するので、梱包のときに足す）。
    pub(super) header_media: Vec<(String, Vec<u8>)>,
    /// 原本の保存量以内で生成した、本文専用の縦metrics face。未確認なら元fontを梱包する。
    pub(super) source_fonts: Option<Vec<jade_pdf2docx_parser::ParsedEmbeddedFont>>,
    /// 原本THと全セルを照合済みの、先頭見出し行。
    pub(super) header_rows: Vec<crate::tagged_table_headers::Plan>,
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
            header_media: Vec::new(),
            source_fonts: None,
            header_rows: Vec::new(),
        }
    }

    /// 縦書きのsectionの段の範囲を添える。
    pub(super) fn with_vertical_tiers(mut self, vertical_tiers: Vec<Vec<(f32, f32)>>) -> Self {
        self.vertical_tiers = vertical_tiers;
        self
    }

    /// 途中の section の header の図を添える。
    pub(super) fn with_header_media(mut self, header_media: Vec<(String, Vec<u8>)>) -> Self {
        self.header_media = header_media;
        self
    }

    /// 原本と区別した生成faceを、同じ本文とともに梱包へ渡す。
    pub(super) fn with_source_fonts(
        mut self,
        fonts: Option<Vec<jade_pdf2docx_parser::ParsedEmbeddedFont>>,
    ) -> Self {
        self.source_fonts = fonts;
        self
    }

    /// 通常の表と区別し、原本タグで確定した行だけを同じ本文と梱包する。
    pub(super) fn with_header_rows(mut self, rows: Vec<crate::tagged_table_headers::Plan>) -> Self {
        self.header_rows = rows;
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
