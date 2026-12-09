//! 뷰어 애니메이션 패널 — 재생·프레임 이동·멀티프레임·오버레이·녹화 (ANI-01/02/04).
//!
//! 원본 `PictureBoxEx`의 재생 버튼·`AnimationControl`의 프레임 이동·`FrmCaptureAniOptions`의
//! 녹화 옵션을 한 패널로 모은 것이다. 상태는 [`crate::animation::AnimationState`]에 있고
//! (UI 밖), 이 파일은 그리기와 입력만 한다 — `egui_kittest`가 버튼 이름으로 눌러 검증한다.

use std::time::Duration;

use egui::{Align2, Color32, FontId, Sense, Ui};

use crate::animation::{AnimationState, CaptureFormat};
use crate::document::Document;
use crate::state::AppState;

/// 미리보기 최대 높이.
const MAX_PREVIEW_HEIGHT: f32 = 360.0;

/// 선택이 바뀌었으면 애니메이션을 읽고, 재생 중이면 시간을 진행시킨다.
pub fn sync_and_tick(ui: &Ui, state: &mut AppState) {
    let Some(path) = state.selected.clone() else {
        return;
    };
    let Some(document) = state.document.as_ref() else {
        return;
    };
    let revision = document.revision();
    let AppState { animation, .. } = state;
    animation.sync(document, &path, revision);
    let dt = ui.ctx().input(|input| input.stable_dt);
    let playing = animation.playing;
    let before = animation.time();
    animation.tick(dt);
    if playing {
        // 재생 중에는 다음 프레임을 위해 다시 그리기를 요청한다.
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
    if animation.time() != before {
        animation.preview = None;
    }
}

/// 애니메이션 패널 본체(애니메이션이 없으면 안내만).
pub fn show(ui: &mut Ui, state: &mut AppState) {
    // `document`(불변)와 나머지 상태(가변)를 필드 단위로 나눠 빌린다.
    let AppState {
        document,
        animation,
        selected,
        status,
        export_dir,
        last_export,
        ..
    } = state;
    let Some(document) = document.as_ref() else {
        return;
    };
    if !animation.is_ready() {
        if let Some(error) = animation.error.clone() {
            ui.add_space(6.0);
            ui.weak(error);
        }
        return;
    }
    ui.add_space(8.0);
    ui.separator();
    ui.heading("애니메이션");
    header(ui, animation);
    preview(ui, animation, document);
    transport(ui, animation);
    multi_selector(ui, animation);
    overlay_controls(ui, animation, selected.as_ref(), status, document);
    capture_controls(ui, animation, document, export_dir, last_export, status);
}

fn header(ui: &mut Ui, animation: &AnimationState) {
    let length = animation.length();
    let count = animation.frame_count();
    if let Some(multi) = animation.multi.as_ref() {
        let name = animation.multi_animator.selected_name(multi).unwrap_or("?");
        ui.label(format!(
            "멀티프레임 · 애니메이션 \"{name}\" · {count}프레임 · {length}ms · 부위 {}개",
            multi.len()
        ));
    } else {
        ui.label(format!("프레임 {count}장 · 한 바퀴 {length}ms"));
    }
    if let Some(overlay) = animation.overlay.as_ref() {
        ui.label(format!(
            "오버레이 겹침 · 지연 {}ms · 이동 ({}, {}) · 알파 {}%",
            animation.overlay_options.delay_offset,
            animation.overlay_options.move_x,
            animation.overlay_options.move_y,
            animation.overlay_options.alpha
        ));
        ui.weak(format!("겹친 애니메이션: {}프레임", overlay.add.len()));
    }
}

/// 합성한 미리보기 한 장(캐시된 텍스처).
fn preview(ui: &mut Ui, animation: &mut AnimationState, document: &Document) {
    let key = animation.preview_key();
    let needs_upload = match (&animation.preview, key) {
        (Some(preview), Some(key)) => preview.index as u64 != key,
        (None, _) => true,
        _ => false,
    };
    if needs_upload && let Some(image) = animation.compose_preview(document) {
        let size = [image.width as usize, image.height as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, &image.pixels);
        let texture = ui.ctx().load_texture(
            format!("wcr-animation-{}", key.unwrap_or(0)),
            color,
            egui::TextureOptions::NEAREST,
        );
        animation.preview = Some(crate::animation::PreviewFrame {
            index: key.unwrap_or(0) as usize,
            texture,
            width: image.width,
            height: image.height,
        });
    }
    let Some(preview) = animation.preview.as_ref() else {
        return;
    };
    let width = (preview.width as f32).max(1.0);
    let height = (preview.height as f32).max(1.0);
    let max_width = (ui.available_width() - 8.0).max(16.0);
    let fit = (max_width / width).min(MAX_PREVIEW_HEIGHT / height);
    let zoom = if fit < 1.0 {
        fit.max(0.05)
    } else {
        fit.min(4.0).floor().max(1.0)
    };
    let size = egui::vec2((width * zoom).max(1.0), (height * zoom).max(1.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, Color32::from_gray(40));
    painter.image(
        preview.texture.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let show_origin = animation.show_origin;
    let origin = animation.origin_in_preview();
    if show_origin {
        // 원점(0,0)은 합성 이미지의 `-bounds.left/top` 자리다.
        if let Some((x, y)) = origin {
            let point = rect.min + egui::vec2(x * zoom, y * zoom);
            painter.line_segment(
                [point + egui::vec2(-6.0, 0.0), point + egui::vec2(6.0, 0.0)],
                (1.0, Color32::from_rgb(255, 80, 80)),
            );
            painter.line_segment(
                [point + egui::vec2(0.0, -6.0), point + egui::vec2(0.0, 6.0)],
                (1.0, Color32::from_rgb(255, 80, 80)),
            );
        }
    }
    painter.text(
        rect.left_bottom() + egui::vec2(4.0, -4.0),
        Align2::LEFT_BOTTOM,
        format!("{}×{} · ×{zoom:.0}", preview.width, preview.height),
        FontId::monospace(10.0),
        Color32::from_gray(200),
    );
    let _ = crate::access::label_a11y(
        response,
        egui::Role::Image,
        format!("애니메이션 미리보기 {}×{}", preview.width, preview.height),
    );
}

fn transport(ui: &mut Ui, animation: &mut AnimationState) {
    let length = animation.length();
    ui.horizontal(|ui| {
        let play_label = if animation.playing {
            "⏸ 일시정지"
        } else {
            "▶ 재생"
        };
        if ui.button(play_label).clicked() {
            animation.playing = !animation.playing;
        }
        if ui.button("⏮ 처음").clicked() {
            animation.restart();
            animation.playing = true;
        }
        if ui.button("◀ 이전 프레임").clicked() {
            animation.step(-1);
        }
        if ui.button("다음 프레임 ▶").clicked() {
            animation.step(1);
        }
        let mut speed = animation.speed;
        let response = ui.add(
            egui::Slider::new(&mut speed, 0.25..=4.0)
                .step_by(0.25)
                .text("속도"),
        );
        let _ = crate::access::label_a11y(response, egui::Role::Slider, "재생 속도");
        animation.speed = speed;
        ui.checkbox(&mut animation.show_origin, "원점 표시");
    });
    ui.horizontal(|ui| {
        let mut time = animation.time();
        let max = length.max(1);
        let response = ui.add(
            egui::Slider::new(&mut time, 0..=max)
                .show_value(false)
                .text("시각"),
        );
        let _ = crate::access::label_a11y(response, egui::Role::Slider, "재생 시각");
        if time != animation.time() {
            animation.seek(time);
            animation.playing = false;
        }
        ui.label(format!(
            "{:>5}ms / {}ms · 프레임 {}",
            animation.time(),
            length,
            animation.current_index().map_or(0, |index| index + 1)
        ));
    });
}

fn multi_selector(ui: &mut Ui, animation: &mut AnimationState) {
    let Some(data) = animation.multi.clone() else {
        return;
    };
    ui.horizontal(|ui| {
        ui.label("애니메이션");
        let selected = animation.multi_animator.selected().unwrap_or(0);
        let current = data.name_at(selected).unwrap_or("?").to_owned();
        egui::ComboBox::from_label("멀티프레임 애니메이션")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (index, name) in data.animations().enumerate() {
                    if ui.selectable_label(index == selected, name).clicked() {
                        animation.select_multi(index);
                    }
                }
            });
    });
}

fn overlay_controls(
    ui: &mut Ui,
    animation: &mut AnimationState,
    selected: Option<&crate::path::NodePath>,
    status: &mut String,
    document: &Document,
) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.button("현재 선택을 오버레이로 겹치기").clicked() {
            match selected {
                Some(path) => {
                    if let Err(error) = animation.attach_overlay(document, path) {
                        *status = format!("오버레이 실패: {error}");
                    }
                }
                None => *status = "트리에서 노드를 먼저 고르세요".to_owned(),
            }
        }
        if animation.overlay.is_some() && ui.button("오버레이 해제").clicked() {
            animation.clear_overlay();
        }
    });
    if animation.overlay.is_none() {
        return;
    }
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("지연");
        let mut delay = animation.overlay_options.delay_offset;
        if ui
            .add(egui::DragValue::new(&mut delay).speed(10).range(0..=60_000))
            .changed()
        {
            animation.overlay_options.delay_offset = delay;
            changed = true;
        }
        ui.label("ms · 이동");
        let mut x = animation.overlay_options.move_x;
        if ui
            .add(egui::DragValue::new(&mut x).range(i32::MIN..=i32::MAX))
            .changed()
        {
            animation.overlay_options.move_x = x;
            changed = true;
        }
        let mut y = animation.overlay_options.move_y;
        if ui
            .add(egui::DragValue::new(&mut y).range(i32::MIN..=i32::MAX))
            .changed()
        {
            animation.overlay_options.move_y = y;
            changed = true;
        }
        ui.label("· 알파");
        let mut alpha = animation.overlay_options.alpha;
        if ui
            .add(egui::DragValue::new(&mut alpha).range(0..=100).suffix("%"))
            .changed()
        {
            animation.overlay_options.alpha = alpha;
            changed = true;
        }
    });
    if changed {
        animation.rebuild_overlay();
    }
}

fn capture_controls(
    ui: &mut Ui,
    animation: &mut AnimationState,
    document: &Document,
    export_dir: &std::path::Path,
    last_export: &mut Option<std::path::PathBuf>,
    status: &mut String,
) {
    ui.add_space(4.0);
    egui::CollapsingHeader::new("녹화")
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("형식");
                let current = animation.format;
                egui::ComboBox::from_label("녹화 형식")
                    .selected_text(current.label())
                    .show_ui(ui, |ui| {
                        for format in CaptureFormat::ALL {
                            if ui
                                .selectable_label(format == current, format.label())
                                .clicked()
                            {
                                animation.format = format;
                            }
                        }
                    });
                ui.label("프레임 간격");
                let mut delay = animation.preferred_delay;
                let response = ui.add(
                    egui::DragValue::new(&mut delay)
                        .range(1..=1000)
                        .speed(1)
                        .suffix("ms"),
                );
                let _ = crate::access::label_a11y(response, egui::Role::Slider, "프레임 간격");
                if delay != animation.preferred_delay {
                    animation.preferred_delay = delay;
                }
            });
            let mut max_separate = animation.max_frame_delay;
            let mut enabled = max_separate.is_some();
            ui.horizontal(|ui| {
                ui.checkbox(&mut enabled, "정지 프레임 최대 간격으로 나눔");
                if enabled {
                    let mut value = max_separate.unwrap_or(100);
                    if ui
                        .add(
                            egui::DragValue::new(&mut value)
                                .range(1..=10_000)
                                .suffix("ms"),
                        )
                        .changed()
                    {
                        max_separate = Some(value);
                    }
                } else {
                    max_separate = None;
                }
            });
            animation.max_frame_delay = max_separate;

            let length = animation.length();
            ui.horizontal(|ui| {
                let mut start = animation.clip.start_ms.unwrap_or(0);
                let mut stop = animation.clip.stop_ms.unwrap_or(length as u32);
                let changed_start = ui
                    .add(
                        egui::DragValue::new(&mut start)
                            .range(0..=length as u32)
                            .prefix("시작 ")
                            .suffix("ms"),
                    )
                    .changed();
                let changed_stop = ui
                    .add(
                        egui::DragValue::new(&mut stop)
                            .range(0..=length as u32)
                            .prefix("끝 ")
                            .suffix("ms"),
                    )
                    .changed();
                if changed_start {
                    animation.clip.start_ms = Some(start);
                }
                if changed_stop {
                    animation.clip.stop_ms = Some(stop);
                }
            });

            ui.horizontal(|ui| {
                ui.label("자르기");
                let mut left = animation.clip.left.unwrap_or(0);
                let mut top = animation.clip.top.unwrap_or(0);
                let mut right = animation.clip.right.unwrap_or(0);
                let mut bottom = animation.clip.bottom.unwrap_or(0);
                let mut changed = false;
                for (value, label) in [
                    (&mut left, "L"),
                    (&mut top, "T"),
                    (&mut right, "R"),
                    (&mut bottom, "B"),
                ] {
                    let response = ui.add(
                        egui::DragValue::new(value)
                            .range(-8_000..=8_000)
                            .prefix(format!("{label} ")),
                    );
                    changed |= response.changed();
                }
                if changed {
                    animation.clip.left = Some(left);
                    animation.clip.top = Some(top);
                    animation.clip.right = Some(right);
                    animation.clip.bottom = Some(bottom);
                }
                if animation.clip.crop_rect().is_none() && left + top + right + bottom != 0 {
                    ui.weak("자르기는 R>L, B>T일 때만 적용됩니다");
                }
            });
            ui.horizontal(|ui| {
                let mut width = animation.clip.output_width;
                let mut height = animation.clip.output_height;
                let mut enabled = width.is_some() && height.is_some();
                ui.checkbox(&mut enabled, "출력 크기");
                if enabled {
                    let mut w = width.unwrap_or(1);
                    let mut h = height.unwrap_or(1);
                    let changed = ui
                        .add(egui::DragValue::new(&mut w).range(1..=8_000).prefix("W "))
                        .changed()
                        | ui.add(egui::DragValue::new(&mut h).range(1..=8_000).prefix("H "))
                            .changed();
                    if changed {
                        width = Some(w);
                        height = Some(h);
                    }
                } else {
                    width = None;
                    height = None;
                }
                animation.clip.output_width = width;
                animation.clip.output_height = height;
                ui.checkbox(&mut animation.opaque_background, "흰 바탕");
                ui.checkbox(&mut animation.gif_mix, "GIF 색 섞기");
            });

            ui.horizontal(|ui| {
                if ui.button("녹화 저장").clicked() {
                    let stem = "animation".to_owned();
                    match animation.export(document, export_dir, &stem) {
                        Ok(path) => {
                            *last_export = Some(path.clone());
                            *status = format!("녹화 저장: {}", path.display());
                        }
                        Err(error) => *status = format!("녹화 실패: {error}"),
                    }
                }
                ui.weak(format!("저장 폴더: {}", export_dir.display()));
            });
        });
}
