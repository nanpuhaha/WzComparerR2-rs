//! 툴팁 문서 IR (CHR-10).
//!
//! 원본은 `TooltipRender`가 GDI+ `Bitmap`에 직접 그린다. 그렇게 하면 픽셀 비교밖에 할 수 없고
//! 백엔드를 바꿀 수 없다. 이식에서는 **문서(IR) → 레이아웃 → 페인터** 3단으로 나눈다.
//!
//! ```text
//! CharaSim 모델 + SummaryParser --(CHR-08/09)--> Document(IR) --(layout)--> 배치 --(Painter)--> 화면/PNG
//! ```
//!
//! 페인터는 `wcr-render`가 제공한다(GPU/CPU 두 백엔드). 덕분에 골든 이미지 테스트는 CPU로,
//! 앱은 GPU로 **같은 문서**를 그린다.

pub mod layout;

pub use layout::{TextMeasure, wrap_text};

/// RGBA 색.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Color {
    /// 빨강.
    pub r: u8,
    /// 초록.
    pub g: u8,
    /// 파랑.
    pub b: u8,
    /// 알파(255 = 불투명).
    pub a: u8,
}

impl Color {
    /// 불투명 색을 만든다.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// 흰색.
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    /// 검은색.
    pub const BLACK: Self = Self::rgb(0, 0, 0);
}

/// 같은 서식이 적용되는 텍스트 조각.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// 표시할 문자열.
    pub text: String,
    /// 글자 색(원본 `#c`, `#fc` 태그 대응).
    pub color: Color,
}

impl Span {
    /// 기본 색 스팬.
    #[must_use]
    pub fn new(text: impl Into<String>, color: Color) -> Self {
        Self {
            text: text.into(),
            color,
        }
    }
}

/// 문서 블록.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// 한 줄(여러 스팬).
    Text(Vec<Span>),
    /// 이미지 자리(아이콘·일러스트).
    Image {
        /// 폭.
        width: u32,
        /// 높이.
        height: u32,
        /// 스크린 리더용 대체 텍스트.
        alt: String,
    },
    /// 세로 여백.
    Spacer {
        /// 높이(px).
        height: u32,
    },
    /// 표(스탯 표 등).
    Table {
        /// 행 목록.
        rows: Vec<Vec<String>>,
    },
}

/// 툴팁 한 장.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Document {
    /// 블록 목록(위에서 아래로).
    pub blocks: Vec<Block>,
}

impl Document {
    /// 빈 문서.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 텍스트 줄을 덧붙인다.
    pub fn push_text(&mut self, text: impl Into<String>, color: Color) {
        self.blocks.push(Block::Text(vec![Span::new(text, color)]));
    }

    /// 세로 여백을 덧붙인다.
    pub fn push_spacer(&mut self, height: u32) {
        self.blocks.push(Block::Spacer { height });
    }

    /// 블록 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    /// 비어 있는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// 줄바꿈 문자로 이어 붙인 평문(골든 테스트·로그용).
    #[must_use]
    pub fn plain_text(&self) -> String {
        let lines: Vec<String> = self
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Text(spans) => Some(
                    spans
                        .iter()
                        .map(|span| span.text.as_str())
                        .collect::<String>(),
                ),
                Block::Image { alt, .. } => Some(format!("[image: {alt}]")),
                Block::Spacer { .. } => None,
                Block::Table { rows } => Some(
                    rows.iter()
                        .map(|row| row.join("\t"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
            })
            .collect();
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::{Block, Color, Document, Span};

    #[test]
    fn plain_text_renders_blocks_in_order() {
        let mut doc = Document::new();
        assert!(doc.is_empty());

        doc.push_text("빨간 모자", Color::WHITE);
        doc.push_spacer(4);
        doc.blocks.push(Block::Text(vec![
            Span::new("REQ LEV : ", Color::rgb(200, 200, 200)),
            Span::new("10", Color::rgb(255, 200, 0)),
        ]));
        doc.blocks.push(Block::Image {
            width: 32,
            height: 32,
            alt: "아이콘".to_owned(),
        });
        doc.blocks.push(Block::Table {
            rows: vec![vec!["STR".to_owned(), "4".to_owned()]],
        });

        assert_eq!(doc.len(), 5);
        assert_eq!(
            doc.plain_text(),
            "빨간 모자\nREQ LEV : 10\n[image: 아이콘]\nSTR\t4"
        );
    }

    #[test]
    fn color_helpers() {
        assert_eq!(Color::WHITE.a, 255);
        assert_eq!(Color::BLACK, Color::rgb(0, 0, 0));
    }
}
