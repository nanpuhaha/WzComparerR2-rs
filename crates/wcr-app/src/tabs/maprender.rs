//! MapRender 탭: 선택한 맵 이미지를 합성해 보여 주고, 이동·확대·레이어 토글·애니메이션·미니맵·PNG
//! 저장을 제공한다.
//!
//! 합성은 [`crate::state::AppState::refresh_maprender`]가 한다(상태는 UI 밖 — `egui_kittest`가
//! 검사한다). 여기서는 화면 크기를 알려 주고, 카메라·옵션을 바꾸고, 결과 텍스처를 그린다.
//!
//! 조작(원본 `FrmMapRender2`의 카메라 입력과 같다):
//!
//! * **끌기** — 지도를 움직인다(경계 밖으로 나가지 않는다).
//! * **휠** — 커서 아래 점을 고정한 채 확대·축소(0.02~4배).
//! * 버튼 — `맞춤`(지도 전체), `확대`, `축소`, `재생`/`일시정지`, `시간 초기화`, `PNG 저장`.
//! * **해상도 프리셋** — `screenMode` 판정에 쓰는 화면 크기(원본 `Camera.DisplayMode`).
//! * **포탈에 커서** — 목적지·`Graph.img` 연결 안내(`state.maprender.portal_tooltip_at`).
//!
//! 레이어 토글은 원본 `PatchVisibility`(배경·앞배경·오브젝트·타일·몹/NPC·반응기·파티클·조명)를
//! 1:1로 옮겼다. 포탈·발판·지도 경계·파티클·조명은 **디버그 표식**이라 원본처럼 기본은 꺼 둔다.

use egui::{Color32, FontId, Sense, Ui};

use crate::access;
use crate::state::AppState;

/// 미리보기 영역의 최소 높이(그 아래로는 스크롤).
const MIN_VIEWPORT_HEIGHT: f32 = 240.0;
/// 한 번에 그릴 수 있는 최대 높이(너무 큰 화면에서 메모리를 아낀다).
const MAX_VIEWPORT_HEIGHT: f32 = 900.0;
/// 해상도 프리셋(원본 클라이언트가 쓰는 대표 크기).
const RESOLUTIONS: [(u32, u32); 2] = [(800, 600), (1024, 768)];

/// MapRender 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("MapRender");
    ui.add_space(4.0);

    // 애니메이션 진행(재생 중일 때만) — 결과를 그리기 전에 시각을 옮긴다.
    if state.maprender.playing {
        let delta_ms = ui.ctx().input(|input| input.stable_dt) * 1000.0;
        state.maprender.advance_animation(delta_ms);
        ui.ctx().request_repaint();
    }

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
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 2.0, Color32::from_gray(28));
    painter.image(
        preview.handle.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let minimap_shown = state.maprender.options.show_minimap;
    let label = if minimap_shown {
        format!(
            "맵 미리보기 {}×{} · 미니맵 표시",
            preview.width, preview.height
        )
    } else {
        format!("맵 미리보기 {}×{}", preview.width, preview.height)
    };
    let _ = access::label_a11y(response.clone(), egui::Role::Image, label);

    // 미니맵 오버레이는 결과 위 왼쪽 아래에 얹는다(원본 `UIMiniMap`의 배치와 같은 구석).
    if minimap_shown && let Some(minimap) = state.maprender.minimap.as_ref() {
        let target_width = (minimap.width as f32).min(width * 0.5).max(1.0);
        let target_height = minimap.height as f32 * (target_width / minimap.width.max(1) as f32);
        let margin = 8.0;
        let minimap_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left() + margin, rect.bottom() - margin - target_height),
            egui::vec2(target_width, target_height),
        );
        painter.rect_filled(
            minimap_rect.expand(1.0),
            2.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 180),
        );
        painter.image(
            minimap.handle.id(),
            minimap_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    // 끌기·휠 입력은 결과를 본 뒤에 반영한다(텍스처가 화면에 올라간 뒤).
    let drag = response.drag_delta();
    let mut camera_changed = false;
    if drag != egui::Vec2::ZERO
        && let Some(camera) = state.maprender.camera.as_mut()
    {
        camera.pan_screen(drag.x, drag.y);
        camera_changed = true;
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
                camera_changed = true;
            }
        }
    }
    if camera_changed {
        state.maprender.mark_dirty();
    }

    // 포탈 안내(커서가 포탈 위에 있을 때) — 미리보기 위에 작은 상자로 띄운다.
    state.maprender.hovered_portal = None;
    if response.hovered()
        && let Some(pointer) = ui.ctx().input(|input| input.pointer.hover_pos())
        && let Some(camera) = state.maprender.camera.as_ref()
    {
        let local = (
            (pointer.x - rect.left()).clamp(0.0, width),
            (pointer.y - rect.top()).clamp(0.0, height),
        );
        let world = camera.screen_to_world(local.0, local.1);
        if let Some((index, hint)) = state.maprender.portal_tooltip_at(world.0, world.1) {
            state.maprender.hovered_portal = Some(index);
            if !hint.is_empty() {
                let position = pointer + egui::vec2(14.0, 14.0);
                let text_position = position + egui::vec2(6.0, 4.0);
                let galley = painter.layout_no_wrap(
                    hint.clone(),
                    FontId::proportional(12.0),
                    Color32::WHITE,
                );
                let box_rect =
                    egui::Rect::from_min_size(position, galley.size() + egui::vec2(12.0, 8.0))
                        .intersect(rect);
                painter.rect_filled(box_rect, 3.0, Color32::from_rgba_unmultiplied(0, 0, 0, 210));
                painter.galley(text_position, galley, Color32::WHITE);
            }
        }
    }

    // 카메라·통계를 결과 위에 겹쳐 보여 준다.
    if let Some(camera) = state.maprender.camera.as_ref() {
        let label = format!(
            "중심 {:.0},{:.0} · 배율 {:.0}% · 시각 {:.2}s{}",
            camera.center().0,
            camera.center().1,
            camera.zoom() * 100.0,
            state.maprender.options.time_ms as f32 / 1000.0,
            if state.maprender.playing {
                " · 재생 중"
            } else {
                ""
            }
        );
        ui.weak(label);
    }
}

/// 레이어·카메라·애니메이션·저장 버튼.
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
            .checkbox(&mut state.maprender.options.show_life, "몹/NPC")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_mobs, "몹")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_npcs, "NPC")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_reactors, "리액터")
            .changed();
        if changed {
            state.maprender.mark_dirty();
        }
    });
    ui.horizontal_wrapped(|ui| {
        let mut changed = false;
        changed |= ui
            .checkbox(&mut state.maprender.options.show_portals, "포탈 표시")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_footholds, "발판 표시")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_bounds, "지도 경계")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_particles, "파티클 표시")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_lights, "조명 표시")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.options.show_minimap, "미니맵")
            .changed();
        if changed {
            state.maprender.mark_dirty();
        }
    });
    ui.horizontal_wrapped(|ui| {
        let play_label = if state.maprender.playing {
            "일시정지"
        } else {
            "재생"
        };
        if ui.button(play_label).clicked() {
            state.maprender.playing = !state.maprender.playing;
        }
        if ui.button("시간 초기화").clicked() {
            state.maprender.reset_animation();
        }
        ui.label(format!(
            "시각 {:.2}s",
            state.maprender.options.time_ms as f32 / 1000.0
        ));
        ui.separator();
        // 해상도 프리셋 — `screenMode` 판정에 쓰는 화면 크기(원본 `Camera.DisplayMode`).
        let mut chosen = state.maprender.options.screen;
        egui::ComboBox::from_label("해상도")
            .selected_text(resolution_label(chosen))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut chosen, None, resolution_label(None));
                for (width, height) in RESOLUTIONS {
                    ui.selectable_value(
                        &mut chosen,
                        Some((width, height)),
                        resolution_label(Some((width, height))),
                    );
                }
            });
        if chosen != state.maprender.options.screen {
            state.maprender.options.screen = chosen;
            state.maprender.mark_dirty();
        }
        ui.separator();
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

/// 해상도 프리셋 이름.
fn resolution_label(screen: Option<(u32, u32)>) -> String {
    match screen {
        Some((width, height)) => format!("{width}×{height}"),
        None => "창 크기".to_owned(),
    }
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
            "배경 {} · 앞배경 {} · 오브젝트 {} · 타일 {} · 몹 {} · NPC {} · 리액터 {} · 화면 밖 {} · 그림 없음 {}",
            stats.backs,
            stats.fronts,
            stats.objects,
            stats.tiles,
            stats.mobs,
            stats.npcs,
            stats.reactors,
            stats.culled,
            stats.missing
        ));
        if stats.particles > 0 || stats.lights > 0 {
            ui.weak(format!(
                "파티클 표식 {} · 조명 표식 {} (실제 시스템·빛 계산은 Slice 4)",
                stats.particles, stats.lights
            ));
        }
        if !stats.missing_keys.is_empty() {
            ui.weak(format!(
                "그림을 찾지 못한 키: {}",
                stats.missing_keys.join(", ")
            ));
        }
        // 포탈 안내(커서가 포탈 위에 있을 때만).
        if let Some(index) = state.maprender.hovered_portal
            && let Some(hint) = state.maprender.portal_hint(index)
            && !hint.is_empty()
        {
            ui.label(format!("포탈: {hint}"));
        }
    }
}
