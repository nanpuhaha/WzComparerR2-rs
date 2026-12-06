//! 월드맵 탭 — 본체 그림 위 스팟을 누르면 맵으로 이동한다(MAP-08).
//!
//! 상태·로딩·클릭 판정은 [`crate::worldmap`]에 있다(UI 밖 상태 — `egui_kittest`가 검사한다).

use egui::Ui;

use crate::state::AppState;

/// 월드맵 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    crate::worldmap::show(ui, state);
}
