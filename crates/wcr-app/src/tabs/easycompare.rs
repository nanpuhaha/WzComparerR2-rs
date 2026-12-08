//! EasyComparer 탭 — A/B 스냅샷을 고르고 차이를 본다(CHR-11).
//!
//! 카드를 두 장 나란히 그리는 대신, 차이 패널(`wcr-render::compare`)을 한 장 보여 주고
//! 아래에 바뀐 필드를 색으로 나열한다. 같은 패널을 PNG로 저장할 수 있다(원본의 툴팁 비교 저장).

use egui::{Color32, Ui};

use crate::easycompare::CompareSide;
use crate::state::AppState;
use wcr_core::compare::ChangeKind;

/// 차이 색 — 페인터(`wcr-render::compare`)와 같은 상수를 쓴다.
fn change_color(kind: ChangeKind) -> Color32 {
    let color = wcr_render::compare::change_color(kind);
    Color32::from_rgb(color.r, color.g, color.b)
}

/// EasyComparer 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("EasyComparer");
    ui.add_space(2.0);
    ui.label("A(구버전)를 고정한 뒤 다른 노드를 골라 B(신버전)로 고정하면 차이를 보여 준다.");
    // 비교 패널도 카드처럼 시스템 한글 폰트로 그린다 — A/B를 모두 고정하기 전에 미리 알린다.
    state.charsim.ensure_font();
    if let Some(error) = state.charsim.font_error.clone() {
        ui.colored_label(
            Color32::from_rgb(220, 160, 60),
            format!("한글 폰트를 읽지 못했다 — 글자가 네모로 보인다: {error}"),
        );
    }

    ui.horizontal(|ui| {
        if ui.button("A(구버전)로 고정").clicked()
            && let Err(error) = state.compare_capture(CompareSide::Left)
        {
            state.easycompare.error = Some(error);
        }
        if ui.button("B(신버전)로 고정").clicked()
            && let Err(error) = state.compare_capture(CompareSide::Right)
        {
            state.easycompare.error = Some(error);
        }
        if ui.button("A ↔ B").clicked() {
            state.easycompare.swap();
        }
        if ui.button("비교 비우기").clicked() {
            state.easycompare.clear(CompareSide::Left);
            state.easycompare.clear(CompareSide::Right);
        }
    });

    ui.add_space(2.0);
    for (side, snapshot) in [
        (CompareSide::Left, state.easycompare.left.as_ref()),
        (CompareSide::Right, state.easycompare.right.as_ref()),
    ] {
        let text = snapshot.map_or_else(
            || {
                format!(
                    "{}: (없음) — 노드를 고르고 '{}로 고정'을 누르세요",
                    side.label(),
                    side.label()
                )
            },
            |snapshot| {
                format!(
                    "{}: {} · {}",
                    side.label(),
                    snapshot.label(),
                    snapshot.source
                )
            },
        );
        ui.label(text);
    }

    state.refresh_compare(ui.ctx());
    if let Some(error) = state.easycompare.error.clone() {
        ui.colored_label(Color32::RED, format!("비교하지 못했다: {error}"));
        return;
    }
    let Some(diff) = state.easycompare.diff.clone() else {
        ui.add_space(4.0);
        ui.label("A와 B를 모두 고정하면 차이가 나온다.");
        return;
    };

    ui.separator();
    ui.label(format!("{} · {}", diff.summary_line(), diff.name));
    if diff.is_empty() {
        ui.label("차이가 없다 — 완전히 같은 모델이다.");
        return;
    }

    // 패널 미리보기(원본 픽셀을 그대로 올린다 — 화면과 PNG가 같다).
    if let Some(preview) = state.easycompare.preview.as_ref() {
        let (width, height) = (preview.width as f32, preview.height as f32);
        let texture = preview.handle.id();
        let max_width = (ui.available_width() - 12.0).max(64.0);
        let zoom = (max_width / width).clamp(0.5, 1.0);
        let size = egui::vec2(width * zoom, height * zoom);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter().rect_filled(rect, 3.0, Color32::from_gray(32));
        ui.painter().image(
            texture,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let _ = crate::access::label_a11y(
            response,
            egui::Role::Image,
            format!("비교 패널 미리보기 {width:.0}×{height:.0}"),
        );
    }

    ui.horizontal(|ui| {
        if ui.button("비교 PNG 저장").clicked()
            && let Err(error) = state.export_compare_png()
        {
            state.status = format!("비교 PNG 저장 실패: {error}");
        }
        let cards_ready =
            state.easycompare.left_card.is_some() && state.easycompare.right_card.is_some();
        if ui
            .add_enabled(cards_ready, egui::Button::new("A|B 나란히 PNG 저장"))
            .clicked()
            && let Err(error) = state.export_compare_side_by_side_png()
        {
            state.status = format!("좌우 합성 PNG 저장 실패: {error}");
        }
        ui.weak(format!("저장 폴더: {}", state.export_dir.display()));
    });

    ui.add_space(4.0);
    ui.label("차이 목록");
    egui::ScrollArea::vertical()
        .id_salt("wcr-easycompare-list")
        .max_height(240.0)
        .show(ui, |ui| {
            for field in &diff.fields {
                ui.colored_label(change_color(field.kind), field.line());
            }
        });
}
