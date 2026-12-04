//! MapRender 탭: 선택한 맵 이미지를 합성해 보여 주고, 이동·확대·레이어 토글·PNG 저장을 제공한다.
//!
//! 합성은 [`crate::state::AppState::refresh_maprender`]가 한다(상태는 UI 밖 — `egui_kittest`가
//! 검사한다). 여기서는 화면 크기를 알려 주고, 카메라·옵션을 바꾸고, 결과 텍스처를 그린다.
//!
//! 조작(원본 `FrmMapRender2`의 카메라 입력과 같다):
//!
//! * **끌기** — 지도를 움직인다(경계 밖으로 나가지 않는다).
//! * **휠** — 커서 아래 점을 고정한 채 확대·축소(0.1~4배).
//! * 버튼 — `맞춤`(지도 전체), `확대`, `축소`, `PNG 저장`.
//!
//! 레이어 토글은 원본 `PatchVisibility`(배경·앞배경·오브젝트·타일·포탈·발판)를 1:1로 옮겼다.
//! 포탈·발판·지도 경계는 **디버그 표식**이라 원본처럼 기본은 꺼 둔다.

use egui::{Color32, Sense, Ui};

use crate::access;
use crate::state::AppState;

/// 미리보기 영역의 최소 높이(그 아래로는 스크롤).
const MIN_VIEWPORT_HEIGHT: f32 = 240.0;
/// 한 번에 그릴 수 있는 최대 높이(너무 큰 화면에서 메모리를 아낀다).
const MAX_VIEWPORT_HEIGHT: f32 = 900.0;

/// MapRender 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("MapRender");
    ui.add_space(4.0);

    if state.maprender.is_loaded() {
        controls(ui, state);
        ui.separator();
    }

    let texture_height =
        (ui.available_height() - 90.0).clamp(MIN_VIEWPORT_HEIGHT, MAX_VIEWPORT_HEIGHT);
    let width = (ui.available_width() - 4.0).max(16.0);
    let height = texture_height.max(MIN_VIEWPORT_HEIGHT);

    state.refresh_maprender(ui.ctx(), (width, height));

    status(ui, state);

    let Some(preview) = state.maprender.preview.as_ref() else {
        if state.maprender.error.is_none() {
            ui.label("왼쪽 트리에서 맵 이미지(예: Map/Map1/100000000.img)를 선택하세요.");
        }
        return;
    };

    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, height), Sense::click_and_drag());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, Color32::from_gray(28));
    painter.image(
        preview.handle.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let _ = access::label_a11y(
        response.clone(),
        egui::Role::Image,
        format!("맵 미리보기 {}×{}", preview.width, preview.height),
    );

    // 끌기·휠 입력은 결과를 본 뒤에 반영한다(텍스처가 화면에 올라간 뒤).
    let drag = response.drag_delta();
    if drag != egui::Vec2::ZERO
        && let Some(camera) = state.maprender.camera.as_mut()
    {
        camera.pan_screen(drag.x, drag.y);
        state.maprender.mark_dirty();
    }
    if response.hovered() {
        let scroll = ui.ctx().input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() > 0.0 {
            let pointer = ui.ctx().input(|input| input.pointer.hover_pos());
            if let (Some(position), Some(camera)) = (pointer, state.maprender.camera.as_mut()) {
                let local = (
                    (position.x - rect.left()).clamp(0.0, width),
                    (position.y - rect.top()).clamp(0.0, height),
                );
                let factor: f32 = (1.0 + scroll / 500.0).clamp(0.5, 2.0);
                camera.zoom_at(local, factor);
                state.maprender.mark_dirty();
            }
        }
    }

    // 카메라·통계를 결과 위에 겹쳐 보여 준다.
    if let Some(camera) = state.maprender.camera.as_ref() {
        let label = format!(
            "중심 {:.0},{:.0} · 배율 {:.0}%",
            camera.center().0,
            camera.center().1,
            camera.zoom() * 100.0
        );
        ui.weak(label);
    }
}

/// 레이어·카메라·저장 버튼.
fn controls(ui: &mut Ui, state: &mut AppState) {
    ui.horizontal_wrapped(|ui| {
        let mut changed = false;
        changed |= ui
            .checkbox(&mut state.maprender.options.show_back, "배경")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_front, "앞배경")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_objects, "오브젝트")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_tiles, "타일")
            .changed();
        ui.separator();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_portals, "포탈 표시")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_footholds, "발판 표시")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_bounds, "지도 경계")
            .changed();
        if changed {
            state.maprender.mark_dirty();
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button("맞춤").clicked() {
            state.map_fit_camera();
        }
        if ui.button("확대").clicked() {
            state.map_zoom(1.25);
        }
        if ui.button("축소").clicked() {
            state.map_zoom(0.8);
        }
        if ui.button("PNG 저장").clicked()
            && let Err(error) = state.export_map_png()
        {
            state.status = format!("맵 PNG 저장 실패: {error}");
        }
        if let Some(last) = state.maprender.last_png.clone() {
            ui.weak(format!("마지막 저장: {}", last.display()));
        }
    });
}

/// 오류·참고 문구·통계.
fn status(ui: &mut Ui, state: &AppState) {
    if let Some(error) = state.maprender.error.clone() {
        ui.colored_label(Color32::RED, format!("이 맵을 그리지 못했다: {error}"));
    }
    if let Some(note) = state.maprender.note.clone() {
        ui.weak(note);
    }
    if state.maprender.is_loaded() {
        let stats = &state.maprender.stats;
        ui.label(format!(
            "배경 {} · 앞배경 {} · 오브젝트 {} · 타일 {} · 화면 밖 {} · 그림 없음 {} · 몹/NPC {}",
            stats.backs,
            stats.fronts,
            stats.objects,
            stats.tiles,
            stats.culled,
            stats.missing,
            stats.life
        ));
        if !stats.missing_keys.is_empty() {
            ui.weak(format!(
                "그림을 찾지 못한 키: {}",
                stats.missing_keys.join(", ")
            ));
        }
        if stats.life > 0 {
            ui.weak("몹·NPC 스프라이트는 Slice 2에서 그린다.");
        }
    }
}
