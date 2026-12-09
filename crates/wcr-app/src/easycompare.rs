//! EasyComparer 탭 상태 (CHR-11).
//!
//! 두 스냅샷(A·B)을 들고 있고, 둘 다 있으면 차이(`CharaDiff`)와 그려진 패널(RGBA8)을 만든다.
//! UI 밖에 두는 이유는 `egui_kittest`가 버튼 클릭 → 상태 변화를 그대로 검사하기 위해서다
//! (`AGENTS.md` §6).

use wcr_core::compare::CharaDiff;
use wcr_render::compare::{CompareOptions, paint_compare, paint_side_by_side};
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
    /// A 카드 그림(좌우 합성용, 고정할 때 그린다).
    pub left_card: Option<Rgba8Image>,
    /// B 카드 그림.
    pub right_card: Option<Rgba8Image>,
    /// 미리보기를 만든 입력(`A라벨|B라벨`) — 같은 입력이면 다시 그리지 않는다.
    painted_for: Option<(String, String)>,
}

impl EasyCompareState {
    /// 한쪽의 카드 그림을 보관한다(좌우 합성 PNG의 재료).
    pub fn set_card(&mut self, side: CompareSide, image: Rgba8Image) {
        match side {
            CompareSide::Left => self.left_card = Some(image),
            CompareSide::Right => self.right_card = Some(image),
        }
    }

    /// 두 카드를 좌우로 붙인 그림(원본 `SaveTooltip`의 "구 | 신").
    ///
    /// 원본은 왼쪽이 구버전, 오른쪽이 신버전이다.
    #[must_use]
    pub fn side_by_side(&self) -> Option<Rgba8Image> {
        let (left, right) = (self.left_card.as_ref()?, self.right_card.as_ref()?);
        Some(paint_side_by_side(left, right, 4))
    }

    /// 한쪽을 스냅샷으로 정한다.
    pub fn set(&mut self, side: CompareSide, snapshot: Snapshot) {
        // 스냅샷이 바뀌면 그 쪽 카드 그림은 이전 스냅샷의 것이다. 새 카드를 그리기 전(또는 그리지
        // 못했을 때)에 이전 그림이 남아 있으면 스냅샷과 카드가 서로 다른 것을 보여 준다.
        match side {
            CompareSide::Left => {
                self.left = Some(snapshot);
                self.left_card = None;
            }
            CompareSide::Right => {
                self.right = Some(snapshot);
                self.right_card = None;
            }
        }
        self.error = None;
        self.painted_for = None;
        // 이전 입력으로 그린 패널·차이는 지금 입력의 결과가 아니다.
        self.diff = None;
        self.preview = None;
    }

    /// A와 B를 맞바꾼다.
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.left, &mut self.right);
        std::mem::swap(&mut self.left_card, &mut self.right_card);
        self.error = None;
        self.painted_for = None;
        self.diff = None;
        self.preview = None;
    }

    /// 한쪽을 비운다.
    pub fn clear(&mut self, side: CompareSide) {
        match side {
            CompareSide::Left => {
                self.left = None;
                self.left_card = None;
            }
            CompareSide::Right => {
                self.right = None;
                self.right_card = None;
            }
        }
        self.diff = None;
        self.preview = None;
        self.painted_for = None;
        self.error = None;
    }

    /// 다시 그려야 하는가(입력이 바뀌었는가).
    ///
    /// 판정 기준은 `painted_for` 하나다. 실패도 `painted_for`를 기록하므로 같은 입력으로
    /// 매 프레임 `rebuild()`를 다시 부르지 않는다(오류는 화면에 남는다).
    #[must_use]
    pub fn needs_paint(&self) -> bool {
        match (&self.left, &self.right) {
            (Some(left), Some(right)) => {
                self.painted_for.as_ref() != Some(&(left.label(), right.label()))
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
                // 이전에 성공한 패널이 남아 있으면 지금 입력의 결과가 아니므로 버린다
                // (PNG 내보내기가 엉뚱한 비교를 저장하지 않게).
                self.painted_for = Some((left.label(), right.label()));
                self.diff = None;
                self.preview = None;
                return Err(error);
            }
        };
        let image = paint_compare(&diff, glyphs, &CompareOptions::default());
        let expected = (image.width as usize)
            .checked_mul(image.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if image.width == 0 || image.height == 0 || expected != Some(image.pixels.len()) {
            self.painted_for = Some((left.label(), right.label()));
            self.diff = None;
            self.preview = None;
            return Err(format!(
                "비교 패널을 만들지 못했다: {}×{}",
                image.width, image.height
            ));
        }
        // `Rgba8Image`는 스트레이트 알파 버퍼이므로 `from_rgba_unmultiplied`로 올린다.
        let color = egui::ColorImage::from_rgba_unmultiplied(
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

    /// PNG 파일 이름(`장비_1002000.png`). 규칙은 `export_path` 모듈 한 곳에 있다.
    #[must_use]
    pub fn png_name(&self) -> String {
        let Some(diff) = self.diff.as_ref() else {
            return "compare.png".to_owned();
        };
        let stem = format!("{}__{}_{}", diff.kind.label(), diff.id, diff.name);
        format!(
            "{}.png",
            crate::export_path::sanitize_file_stem(&stem, "compare")
        )
    }
}

#[cfg(test)]
mod tests {
    use wcr_core::chara::{Mob, Skill};
    use wcr_core::compare::CharaKind;
    use wcr_render::tooltip::StubGlyphSource;
    use wcr_wz::WzNode;

    use super::{CompareSide, EasyCompareState};
    use crate::charsim::{Snapshot, SnapshotModel};

    fn mob(id: i32, name: &str) -> Snapshot {
        Snapshot {
            kind: CharaKind::Mob,
            id,
            name: name.to_owned(),
            source: "Mob.wz".to_owned(),
            model: SnapshotModel::Mob(Mob::from_node(id, &WzNode::directory(id.to_string()))),
        }
    }

    fn skill(id: i32, name: &str) -> Snapshot {
        Snapshot {
            kind: CharaKind::Skill,
            id,
            name: name.to_owned(),
            source: "Skill.wz".to_owned(),
            model: SnapshotModel::Skill {
                skill: Skill::from_node(id, &WzNode::directory(id.to_string())),
                level: 1,
            },
        }
    }

    /// 새 스냅샷을 넣으면 그 쪽 카드 그림은 버린다(스냅샷과 카드가 어긋나지 않게).
    #[test]
    fn replacing_a_snapshot_drops_that_sides_card() {
        let mut state = EasyCompareState::default();
        state.set(CompareSide::Left, mob(1, "슬라임"));
        state.set_card(
            CompareSide::Left,
            wcr_render::tooltip::Rgba8Image::new(2, 2),
        );
        state.set_card(
            CompareSide::Right,
            wcr_render::tooltip::Rgba8Image::new(2, 2),
        );
        assert!(state.side_by_side().is_some());

        state.set(CompareSide::Left, mob(9, "새 슬라임"));
        assert!(state.left_card.is_none(), "이전 스냅샷의 카드가 남았다");
        assert!(
            state.side_by_side().is_none(),
            "카드가 비었으면 좌우 합성도 하지 않는다"
        );
        assert!(state.right_card.is_some(), "다른 쪽 카드는 그대로다");
    }

    #[test]
    fn side_by_side_needs_both_cards_and_puts_left_first() {
        let mut state = EasyCompareState::default();
        assert!(state.side_by_side().is_none());
        let left = wcr_render::tooltip::Rgba8Image::new(2, 2);
        let right = wcr_render::tooltip::Rgba8Image::new(3, 1);
        state.set_card(CompareSide::Left, left);
        assert!(
            state.side_by_side().is_none(),
            "한 쪽만으로는 합성하지 않는다"
        );
        state.set_card(CompareSide::Right, right);
        let image = state.side_by_side().expect("합성");
        assert_eq!(image.width, 2 + 4 + 3);
        assert_eq!(image.height, 2);
        // A ↔ B는 카드도 함께 바꾼다.
        state.swap();
        let swapped = state.side_by_side().expect("합성");
        assert_eq!(swapped.width, image.width);
    }

    /// 실패한 비교는 매 프레임 다시 시도하지 않고, 실패 뒤에는 이전 패널·차이를 남기지 않는다(Minor 1).
    #[test]
    fn failed_compare_is_not_retried_and_drops_stale_results() {
        let ctx = egui::Context::default();
        let glyphs = StubGlyphSource;
        let mut state = EasyCompareState::default();
        state.set(CompareSide::Left, mob(1, "슬라임"));
        state.set(CompareSide::Right, mob(2, "머쉬룸"));
        assert!(state.needs_paint(), "새 입력은 그려야 한다");
        state.rebuild(&ctx, &glyphs).expect("몹 비교");
        assert!(!state.needs_paint(), "그린 입력을 다시 그린다");
        assert!(state.preview.is_some(), "패널이 없다");
        assert!(state.diff.is_some(), "차이가 없다");

        // 성공한 비교 뒤에 B를 다른 종류로 바꾸면 실패한다.
        state.set(CompareSide::Right, skill(3, "스킬"));
        assert!(state.needs_paint(), "바뀐 입력은 그려야 한다");
        assert!(state.preview.is_none(), "바꾸는 순간 이전 패널은 버린다");
        assert!(state.diff.is_none(), "바꾸는 순간 이전 차이는 버린다");
        let error = state
            .rebuild(&ctx, &glyphs)
            .expect_err("종류가 다르면 실패");
        assert!(error.contains("종류가 다르다"), "{error}");
        assert!(
            !state.needs_paint(),
            "실패한 입력으로 매 프레임 다시 그리지 않는다"
        );
        assert!(state.preview.is_none(), "실패 뒤 이전 패널이 남았다");
        assert!(state.diff.is_none(), "실패 뒤 이전 차이가 남았다");
        // 같은 입력으로 다시 불러도 실제 재계산은 없다(조기 반환).
        state.rebuild(&ctx, &glyphs).expect("다시 그리지 않는다");

        // A ↔ B도 이전 결과를 버린다.
        state.set(CompareSide::Right, mob(2, "머쉬룸"));
        state.rebuild(&ctx, &glyphs).expect("몹 비교");
        state.swap();
        assert!(state.needs_paint(), "바꾼 입력은 그려야 한다");
        assert!(state.diff.is_none(), "맞바꾼 뒤 이전 차이는 버린다");
    }
}
