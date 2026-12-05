//! EasyComparer 탭 상태 (CHR-11).
//!
//! 두 스냅샷(A·B)을 들고 있고, 둘 다 있으면 차이(`CharaDiff`)와 그려진 패널(RGBA8)을 만든다.
//! UI 밖에 두는 이유는 `egui_kittest`가 버튼 클릭 → 상태 변화를 그대로 검사하기 위해서다
//! (`AGENTS.md` §6).

use wcr_core::compare::CharaDiff;
use wcr_render::compare::{CompareOptions, paint_compare};
use wcr_render::tooltip::{GlyphSource, Rgba8Image};

use crate::charsim::{Snapshot, compare_diff};

/// 패널 텍스처 이름 접두사.
const TEXTURE_PREFIX: &str = "wcr-compare-";

/// 비교의 어느 쪽인가.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareSide {
    /// 구버전(A).
    Left,
    /// 신버전(B).
    Right,
}

impl CompareSide {
    /// 화면 표시 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "A",
            Self::Right => "B",
        }
    }
}

/// 그려진 비교 패널(화면 텍스처 + PNG 원본).
pub struct ComparePreview {
    /// 화면에 그릴 텍스처.
    pub handle: egui::TextureHandle,
    /// 폭.
    pub width: u32,
    /// 높이.
    pub height: u32,
    /// PNG 저장용 픽셀.
    pub image: Rgba8Image,
}

impl std::fmt::Debug for ComparePreview {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ComparePreview")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// 비교 탭 상태.
#[derive(Debug, Default)]
pub struct EasyCompareState {
    /// A(구버전).
    pub left: Option<Snapshot>,
    /// B(신버전).
    pub right: Option<Snapshot>,
    /// 계산된 차이.
    pub diff: Option<CharaDiff>,
    /// 그려진 패널.
    pub preview: Option<ComparePreview>,
    /// 마지막 실패 이유.
    pub error: Option<String>,
    /// 상태 표시줄 문구.
    pub status: String,
    /// 미리보기를 만든 입력(`A라벨|B라벨`) — 같은 입력이면 다시 그리지 않는다.
    painted_for: Option<(String, String)>,
}

impl EasyCompareState {
    /// 한쪽을 스냅샷으로 정한다.
    pub fn set(&mut self, side: CompareSide, snapshot: Snapshot) {
        match side {
            CompareSide::Left => self.left = Some(snapshot),
            CompareSide::Right => self.right = Some(snapshot),
        }
        self.error = None;
        self.painted_for = None;
    }

    /// A와 B를 맞바꾼다.
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.left, &mut self.right);
        self.error = None;
        self.painted_for = None;
    }

    /// 한쪽을 비운다.
    pub fn clear(&mut self, side: CompareSide) {
        match side {
            CompareSide::Left => self.left = None,
            CompareSide::Right => self.right = None,
        }
        self.diff = None;
        self.preview = None;
        self.painted_for = None;
    }

    /// 다시 그려야 하는가(입력이 바뀌었는가).
    #[must_use]
    pub fn needs_paint(&self) -> bool {
        match (&self.left, &self.right) {
            (Some(left), Some(right)) => {
                self.painted_for.as_ref() != Some(&(left.label(), right.label()))
                    || self.preview.is_none()
            }
            _ => false,
        }
    }

    /// 차이를 계산하고 패널을 그린다(입력이 같으면 아무 것도 하지 않는다).
    ///
    /// # Errors
    ///
    /// 두 쪽의 종류가 다르거나 그림 업로드가 실패하면 메시지.
    pub fn rebuild(&mut self, ctx: &egui::Context, glyphs: &dyn GlyphSource) -> Result<(), String> {
        let (Some(left), Some(right)) = (self.left.as_ref(), self.right.as_ref()) else {
            return Ok(());
        };
        if !self.needs_paint() {
            return Ok(());
        }
        let diff = match compare_diff(left, right) {
            Ok(diff) => diff,
            Err(error) => {
                // 같은 입력으로 매 프레임 다시 시도하지 않는다(오류는 화면에 남는다).
                self.painted_for = Some((left.label(), right.label()));
                return Err(error);
            }
        };
        let image = paint_compare(&diff, glyphs, &CompareOptions::default());
        let expected = image.width as usize * image.height as usize * 4;
        if image.width == 0 || image.height == 0 || image.pixels.len() != expected {
            return Err(format!(
                "비교 패널을 만들지 못했다: {}×{}",
                image.width, image.height
            ));
        }
        let color = egui::ColorImage::from_rgba_premultiplied(
            [image.width as usize, image.height as usize],
            &image.pixels,
        );
        let handle = ctx.load_texture(
            format!("{TEXTURE_PREFIX}{}-{}", left.id, right.id),
            color,
            egui::TextureOptions::NEAREST,
        );
        self.painted_for = Some((left.label(), right.label()));
        self.preview = Some(ComparePreview {
            handle,
            width: image.width,
            height: image.height,
            image,
        });
        self.status = diff.summary_line();
        self.diff = Some(diff);
        self.error = None;
        Ok(())
    }

    /// PNG 파일 이름(`장비_1002000.png`).
    #[must_use]
    pub fn png_name(&self) -> String {
        let Some(diff) = self.diff.as_ref() else {
            return "compare.png".to_owned();
        };
        format!("{}__{}_{}.png", diff.kind.label(), diff.id, diff.name)
            .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
    }
}
