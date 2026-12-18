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
/// 재생 중 다시 그리는 간격(ms) — CPU 합성이라 60fps로 매 프레임 돌리지 않는다.
const ANIMATION_REPAINT_MS: u64 = 33;

/// MapRender 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("MapRender");
    ui.add_space(4.0);

    // 애니메이션 진행(재생 중일 때만) — 결과를 그리기 전에 시각을 옮긴다.
    if state.maprender.playing {
        let delta_ms = ui.ctx().input(|input| input.stable_dt) * 1000.0;
        state.maprender.advance_animation(delta_ms);
        // 애니메이션 프레임(≈30fps)에 맞춰 다시 그린다. 무제한 `request_repaint()`는 CPU 전체
        // 합성·텍스처 업로드를 화면 주사율만큼 반복했다.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(ANIMATION_REPAINT_MS));
    }
    // 몹·NPC AI 진행(재생 + 표시 중일 때만) — 고정 33ms 스텝으로 결정적으로 움직인다.
    if state.maprender.sim_playing && state.maprender.sim_enabled {
        let delta_ms = ui.ctx().input(|input| input.stable_dt) * 1000.0;
        state.advance_map_simulation(delta_ms);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(ANIMATION_REPAINT_MS));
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
    overlays(ui, state);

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
    let mut minimap_area: Option<egui::Rect> = None;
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
        minimap_area = Some(minimap_rect);
    }

    // 끌기·클릭·휠 입력은 결과를 본 뒤에 반영한다(텍스처가 화면에 올라간 뒤).
    // 미리보기를 집었으면 지도를 끌지 않는다(그림을 옮긴다).
    let pointer = ui.ctx().input(|input| input.pointer.interact_pos());
    let local = pointer.map(|position| {
        (
            (position.x - rect.left()).clamp(0.0, width),
            (position.y - rect.top()).clamp(0.0, height),
        )
    });
    if response.drag_started()
        && let Some(local) = local
    {
        let _ = state.map_begin_preview_drag(local);
    }
    let drag = response.drag_delta();
    let mut camera_changed = false;
    if state.maprender.preview_drag.is_some() {
        if let Some(local) = local {
            state.map_drag_preview_to(local);
        }
    } else if drag != egui::Vec2::ZERO
        && let Some(camera) = state.maprender.camera.as_mut()
    {
        camera.pan_screen(drag.x, drag.y);
        camera_changed = true;
    }
    if response.drag_stopped()
        || (state.maprender.preview_drag.is_some()
            && !ui.ctx().input(|input| input.pointer.any_down()))
    {
        state.map_end_preview_drag();
    }
    if response.clicked()
        && state.maprender.preview_armed
        && let Some(local) = local
    {
        let _ = state.map_place_preview_at_screen(local);
    }
    // 포탈이 보일 때만 포탈 클릭·호버 툴팁을 활성화한다.
    let portals_shown = state.maprender.options.show_portals;
    if !portals_shown {
        state.maprender.selected_portal = None;
    }
    // 포탈을 누르면 그 포탈을 고정한다(마우스를 툴바 버튼으로 옮겨도 버튼이 사라지지 않게).
    if portals_shown
        && response.clicked()
        && !state.maprender.preview_armed
        && let Some(local) = local
        && let Some((index, _)) = state.maprender.portal_tooltip_at_screen(local)
    {
        state.maprender.selected_portal = Some(index);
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
    //
    // 히트 테스트는 **화면 좌표**다(포탈 핀은 화면 `y - 16`에 그려진다). 미니맵 위에서는 맵
    // 포탈을 집지 않는다(오버레이가 아래 지도를 가리므로).
    state.maprender.hovered_portal = None;
    if portals_shown
        && response.hovered()
        && let Some(pointer) = ui.ctx().input(|input| input.pointer.hover_pos())
    {
        let over_minimap = minimap_area.is_some_and(|area| area.contains(pointer));
        let local = (
            (pointer.x - rect.left()).clamp(0.0, width),
            (pointer.y - rect.top()).clamp(0.0, height),
        );
        if !over_minimap
            && let Some((index, hint)) = state.maprender.portal_tooltip_at_screen(local)
        {
            state.maprender.hovered_portal = Some(index);
            if !hint.is_empty() {
                let galley = painter.layout_no_wrap(
                    hint.clone(),
                    FontId::proportional(12.0),
                    Color32::WHITE,
                );
                let size = galley.size() + egui::vec2(12.0, 8.0);
                // 결과 사각형의 오른쪽·아래 끝에서 상자가 넘치지 않게 안쪽으로 옮긴다
                // (예전에는 상자만 잘려 글자가 밖으로 나갔다).
                let mut position = pointer + egui::vec2(14.0, 14.0);
                position.x = position
                    .x
                    .min(rect.right() - size.x - 2.0)
                    .max(rect.left() + 2.0);
                position.y = position
                    .y
                    .min(rect.bottom() - size.y - 2.0)
                    .max(rect.top() + 2.0);
                painter.rect_filled(
                    egui::Rect::from_min_size(position, size),
                    3.0,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 210),
                );
                painter.galley(position + egui::vec2(6.0, 4.0), galley, Color32::WHITE);
            }
        }
    }

    // 카메라·통계를 결과 위에 겹쳐 보여 준다. 포탈 문구는 방금 계산한 `hovered_portal`을 그대로
    // 쓴다 — 상태 줄(`status`)은 미리보기 전에 그려서 예전에는 1프레임 늦게 나왔다.
    if let Some(camera) = state.maprender.camera.as_ref() {
        let mut label = format!(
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
        if let Some(index) = state.maprender.hovered_portal
            && let Some(hint) = state.maprender.portal_hint(index)
            && !hint.is_empty()
        {
            label.push_str(&format!(" · 포탈: {hint}"));
        }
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
            .checkbox(&mut state.maprender.options.show_ladders, "사다리 표시")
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
        let mut changed = false;
        changed |= ui
            .checkbox(&mut state.maprender.lightmap_enabled, "라이트맵")
            .changed();
        changed |= ui
            .checkbox(&mut state.maprender.water_enabled, "물 효과")
            .changed();
        if changed {
            state.maprender.mark_dirty();
        }
        ui.separator();
        if let Some(data) = state.maprender.data.as_ref() {
            let light = data.light.as_ref().map_or("없음".to_owned(), |light| {
                format!("조명 {}개", light.lights.len())
            });
            ui.weak(format!(
                "빛: {light} · 물: {}",
                if state.maprender.water_enabled {
                    "waterBack/Front 기본값"
                } else {
                    "끔"
                }
            ));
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
            // 일시정지 상태에서는 repaint 요청이 없으므로, 누른 프레임에 직접 요청한다.
            ui.ctx().request_repaint();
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
        if ui.button("옵션").clicked() {
            state.maprender.show_options = !state.maprender.show_options;
        }
        if ui.button("단축키").clicked() {
            state.maprender.show_hotkeys = !state.maprender.show_hotkeys;
        }
        if ui.button("채팅").clicked() {
            state.maprender.show_chat = !state.maprender.show_chat;
        }
    });
    // 몹·NPC AI 시뮬레이션(MAP-07) — 재생·한 스텝·초기화.
    ui.horizontal_wrapped(|ui| {
        ui.label("시뮬레이션");
        let label = if state.maprender.sim_playing {
            "AI 일시정지"
        } else {
            "AI 재생"
        };
        if ui.button(label).clicked() {
            state.map_sim_toggle();
            ui.ctx().request_repaint();
        }
        if ui.button("AI 한 스텝").clicked() {
            state.map_sim_step();
        }
        if ui.button("AI 초기화").clicked() {
            state.map_sim_reset();
        }
        if ui
            .checkbox(&mut state.maprender.sim_enabled, "몹 AI 표시")
            .changed()
        {
            state.maprender.mark_dirty();
        }
        let (total, moving) = state.maprender.simulation_summary();
        ui.weak(format!(
            "몹·NPC {total} · 걷는 중 {moving} · 스텝 {}",
            state.maprender.sim_steps
        ));
    });
    // 스파인 선택기(MAP-12) — 배경과 애니메이션을 고른다.
    if !state.maprender.spine_items.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label("스파인");
            let mut selected = state.maprender.selected_spine;
            let current = state
                .maprender
                .spine_items
                .get(selected)
                .map(|item| item.label.clone())
                .unwrap_or_default();
            egui::ComboBox::from_label("배경")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (index, item) in state.maprender.spine_items.iter().enumerate() {
                        ui.selectable_value(&mut selected, index, item.label.clone());
                    }
                });
            if selected != state.maprender.selected_spine {
                state.maprender.selected_spine = selected;
                state.maprender.mark_dirty();
            }
            let names = state.maprender.spine_animation_names();
            let mut chosen = state
                .maprender
                .spine_items
                .get(state.maprender.selected_spine)
                .and_then(|item| item.animation.clone());
            egui::ComboBox::from_label("애니메이션")
                .selected_text(chosen.clone().unwrap_or_else(|| "없음".to_owned()))
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(chosen.is_none(), "없음(셋업 포즈)")
                        .clicked()
                    {
                        chosen = None;
                    }
                    for name in &names {
                        ui.selectable_value(&mut chosen, Some(name.clone()), name);
                    }
                });
            if let Some(item) = state
                .maprender
                .spine_items
                .get_mut(state.maprender.selected_spine)
                && item.animation != chosen
            {
                item.animation = chosen;
                state.maprender.mark_dirty();
            }
            ui.weak(format!("{}개", state.maprender.spine_items.len()));
        });
    }
    // 포탈 이동(MAP-08) — 캔버스에서 포탈을 누르면 그 포탈이 고정되고, 버튼으로 이동한다.
    if let Some(index) = state.maprender.selected_portal {
        let destination = state.maprender.portal_destination(index);
        if let Some(destination) = destination {
            let hint = state.maprender.portal_hint(index).unwrap_or("").to_owned();
            ui.horizontal(|ui| {
                if ui
                    .button(format!(
                        "포탈로 이동: {} ({destination})",
                        short_hint(&hint)
                    ))
                    .clicked()
                {
                    match state.teleport_to_map(destination) {
                        Ok(()) => state.maprender.selected_portal = None,
                        Err(error) => state.status = error,
                    }
                }
                if ui.button("선택 해제").clicked() {
                    state.maprender.selected_portal = None;
                }
            });
        }
    }
    // 캡처(MAP-14) — 현재 화면과 전체 맵.
    ui.horizontal_wrapped(|ui| {
        ui.label("캡처");
        if ui.button("현재 화면 PNG").clicked()
            && let Err(error) = state.export_map_png()
        {
            state.status = format!("맵 PNG 저장 실패: {error}");
        }
        if ui.button("전체 맵 PNG").clicked()
            && let Err(error) = state.export_map_full_png()
        {
            state.status = format!("전체 맵 저장 실패: {error}");
        }
        if let Some(last) = state.maprender.last_png.clone() {
            ui.weak(format!("마지막 화면 PNG: {}", last.display()));
        }
        if let Some(last) = state.maprender.last_full_png.clone() {
            ui.weak(format!("마지막 전체 맵: {}", last.display()));
        }
    });
    // 스킬·아바타 미리보기(MAP-13) — 키를 입력하고 지도 클릭으로 놓고, 끌어 옮긴다.
    ui.horizontal_wrapped(|ui| {
        ui.label("미리보기");
        let edit = ui.add(
            egui::TextEdit::singleline(&mut state.maprender.preview_key)
                .hint_text("스프라이트 키(예: Mob/0100100.img/stand/0)")
                .desired_width(260.0),
        );
        let _ = access::label_a11y(edit, egui::Role::TextInput, "미리보기 스프라이트 키");
        let arm_label = if state.maprender.preview_armed {
            "배치 취소"
        } else {
            "배치"
        };
        if ui.button(arm_label).clicked() {
            state.maprender.preview_armed = !state.maprender.preview_armed;
        }
        if ui.button("미리보기 지우기").clicked() {
            state.maprender.remove_last_preview();
        }
        if ui.button("미리보기 모두 지우기").clicked() {
            state.maprender.clear_previews();
        }
        ui.weak(format!(
            "놓은 그림 {}개 · 배치를 누른 뒤 지도를 클릭하세요(끌어서 이동)",
            state.maprender.placed_previews.len()
        ));
    });
}

/// 포탈 안내의 첫 줄(버튼에 넣을 짧은 문구).
fn short_hint(hint: &str) -> String {
    hint.split('·').next().unwrap_or(hint).trim().to_owned()
}

/// 인게임 UI(MAP-10) — 채팅·옵션·단축키.
fn overlays(ui: &mut Ui, state: &mut AppState) {
    // 단축키: F1은 안내 창, Esc는 열린 창을 닫는다(안내 문구와 실제 동작을 맞춘다).
    if ui.input(|input| input.key_pressed(egui::Key::F1)) {
        state.maprender.show_hotkeys = true;
    }
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        state.maprender.show_hotkeys = false;
        state.maprender.show_options = false;
    }
    if state.maprender.show_chat {
        let mut open = true;
        egui::Window::new("채팅")
            .id(egui::Id::unique("wcr-map-chat"))
            .anchor(egui::Align2::LEFT_BOTTOM, [10.0, -10.0])
            .default_width(360.0)
            .max_height(220.0)
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(140.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in state.maprender.chat.iter().rev().take(40).rev() {
                            ui.label(line);
                        }
                    });
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut state.maprender.chat_input)
                            .hint_text("명령(예: /map 100000000, /help)")
                            .desired_width(260.0),
                    );
                    let edit = access::label_a11y(edit, egui::Role::TextInput, "채팅 입력");
                    // Enter는 이 입력칸이 포커스를 잃을 때만 명령을 실행한다(다른 칸 입력 중 실행 방지).
                    let pressed =
                        edit.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    let send = ui.button("보내기").clicked();
                    if pressed || send {
                        state.run_map_chat_command();
                    }
                });
            });
        state.maprender.show_chat = open;
    }
    if state.maprender.show_hotkeys {
        let mut open = true;
        egui::Window::new("단축키")
            .id(egui::Id::unique("wcr-map-hotkeys"))
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                for (key, action) in [
                    ("끌기", "지도 이동"),
                    ("휠", "확대·축소"),
                    ("재생", "애니메이션·파티클 진행"),
                    ("F1", "단축키 안내"),
                    ("Esc", "안내 닫기"),
                ] {
                    ui.label(format!("{key} — {action}"));
                }
                ui.separator();
                ui.weak(
                    "채팅 명령: /map <ID> · /minimap · /spine · /light · /water · /reset · /help",
                );
            });
        state.maprender.show_hotkeys = open;
    }
    if state.maprender.show_options {
        let mut open = true;
        egui::Window::new("옵션")
            .id(egui::Id::unique("wcr-map-options"))
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                let mut changed = false;
                changed |= ui
                    .checkbox(&mut state.maprender.options.show_back, "배경")
                    .changed();
                changed |= ui
                    .checkbox(&mut state.maprender.options.show_objects, "오브젝트")
                    .changed();
                changed |= ui
                    .checkbox(&mut state.maprender.options.show_tiles, "타일")
                    .changed();
                changed |= ui
                    .checkbox(&mut state.maprender.options.show_life, "몹/NPC")
                    .changed();
                changed |= ui
                    .checkbox(&mut state.maprender.options.show_particles, "파티클 표식")
                    .changed();
                changed |= ui
                    .checkbox(&mut state.maprender.options.show_minimap, "미니맵")
                    .changed();
                changed |= ui
                    .checkbox(&mut state.maprender.lightmap_enabled, "라이트맵")
                    .changed();
                changed |= ui
                    .checkbox(&mut state.maprender.water_enabled, "물 효과")
                    .changed();
                changed |= tag_toggles(ui, state);
                if changed {
                    state.maprender.mark_dirty();
                }
                ui.separator();
                ui.weak(format!(
                    "파티클 시스템 {}개 · 스파인 {}개",
                    state.maprender.particle_systems.len(),
                    state.maprender.spine_items.len()
                ));
            });
        state.maprender.show_options = open;
    }
}

/// 이 맵의 조건 태그를 켜고 끈다(이슈 #38 S2a — 원본 옵션 창의 태그 목록).
fn tag_toggles(ui: &mut Ui, state: &mut AppState) -> bool {
    if state.maprender.map_tags.is_empty() {
        return false;
    }
    ui.separator();
    ui.label("태그");
    let mut changed = false;
    let tags = state.maprender.map_tags.clone();
    for tag in &tags {
        let visibility = &mut state.maprender.options.visibility;
        let mut visible = visibility.is_tag_visible(tag);
        if ui.checkbox(&mut visible, format!("태그 {tag}")).changed() {
            visibility.set_tag_visible(tag.clone(), visible);
            changed = true;
        }
    }
    if ui.button("태그 초기화").clicked() {
        state.maprender.options.visibility.reset_tags();
        changed = true;
    }
    changed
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
        // `MapRenderState::map_names`/`areas`를 읽어 맵 이름과 지역을 보여 준다(예전에는 쓰기만
        // 하고 아무도 읽지 않았다).
        let mut identity: Vec<String> = Vec::new();
        if let Some(name) = state.maprender.map_name() {
            identity.push(name.to_owned());
        }
        if let Some(area) = state.maprender.area_label() {
            identity.push(format!("지역 {area}"));
        }
        if !identity.is_empty() {
            ui.weak(format!("맵: {}", identity.join(" · ")));
        }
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
        if stats.particle_sprites > 0 || !state.maprender.particle_systems.is_empty() {
            ui.weak(format!(
                "파티클 {}개(시스템 {} · 표식 {}){}",
                stats.particle_sprites,
                state.maprender.particle_systems.len(),
                stats.particles,
                if stats.lightmap {
                    " · 라이트맵 적용"
                } else {
                    ""
                }
            ));
        }
        if stats.spine > 0 {
            ui.weak(format!(
                "스파인 사각형 {}개{}",
                stats.spine,
                if stats.water {
                    " · 물 오버레이 적용"
                } else {
                    ""
                }
            ));
        } else if stats.water {
            ui.weak("물 오버레이 적용");
        }
        if stats.previews > 0 || !state.maprender.placed_previews.is_empty() {
            ui.weak(format!(
                "미리보기 {}개(그린 것 {}개)",
                state.maprender.placed_previews.len(),
                stats.previews
            ));
        }
        if state.maprender.simulation.is_some() {
            let (total, moving) = state.maprender.simulation_summary();
            ui.weak(format!(
                "AI 몹·NPC {total} · 걷는 중 {moving} · 스텝 {}",
                state.maprender.sim_steps
            ));
        }
        if !stats.missing_keys.is_empty() {
            ui.weak(format!(
                "그림을 찾지 못한 키: {}",
                stats.missing_keys.join(", ")
            ));
        }
    }
}
