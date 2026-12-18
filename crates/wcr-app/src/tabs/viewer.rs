//! 뷰어 탭: 선택 노드의 요약 + 캔버스 미리보기/PNG 저장 · 사운드 재생/내보내기 · UOL 해석.
//!
//! 캔버스는 `WzImage::decode_canvas`(WZ-07)가 만든 RGBA8을 `egui::TextureHandle`로 올려 그대로
//! 그린다. 픽셀을 흐리지 않도록 `NEAREST` 샘플링을 쓰고, 정수 배율로만 확대한다(픽셀 아트).
//! 같은 RGBA8 버퍼를 PNG로 저장한다(EXP-02).
//!
//! 사운드는 `WzImage::extract_sound`(WZ-08)의 바이트를 ① WAV/MP3 파일로 저장하고
//! ② 재생 엔진(`wcr_render::audio`, MAP-11)에 올려 재생/일시정지/정지·볼륨을 조절한다.

use egui::{Align2, Color32, FontId, Sense, Ui};

use crate::{access, state::AppState};

/// 미리보기를 확대할 때 허용하는 최대 배율(픽셀 아트가 흐려지지 않는 선).
const MAX_ZOOM: f32 = 8.0;
/// 미리보기 영역의 최대 높이.
const MAX_PREVIEW_HEIGHT: f32 = 360.0;

/// XML 덤프(EXP-01)와 애니메이션 GIF/APNG(EXP-03) 버튼.
///
/// XML은 원본처럼 **이미지 안쪽**(또는 이미지 노드 자체)만 내보낸다. 애니메이션은
/// `stand/0`,`stand/1`,… 처럼 프레임이 2장 이상인 노드에서만 나온다(아니면 상태 줄에 이유).
fn image_exports(ui: &mut Ui, state: &mut AppState) {
    let Some(path) = state.selected.clone() else {
        return;
    };
    let Some(document) = state.document.as_ref() else {
        return;
    };
    let inside_image = document.image_ancestor(&path).is_some();
    if !inside_image {
        return;
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.button("XML로 저장").clicked()
            && let Err(error) = state.export_selected_xml()
        {
            state.status = format!("XML 내보내기 실패: {error}");
        }
        if ui.button("GIF로 저장").clicked()
            && let Err(error) =
                state.export_selected_animation(crate::media_export::AnimationFormat::Gif)
        {
            state.status = format!("GIF 내보내기 실패: {error}");
        }
        if ui.button("APNG로 저장").clicked()
            && let Err(error) =
                state.export_selected_animation(crate::media_export::AnimationFormat::Apng)
        {
            state.status = format!("APNG 내보내기 실패: {error}");
        }
        ui.weak(format!("저장 폴더: {}", state.export_dir.display()));
    });
}

/// 뷰어 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("뷰어");
    ui.add_space(4.0);

    state.sync_preview(ui.ctx());
    crate::tabs::animation::sync_and_tick(ui, state);

    let Some(info) = state.selection_info() else {
        ui.label("왼쪽 트리에서 노드를 선택하세요.");
        return;
    };

    egui::ScrollArea::vertical()
        .id_salt("wcr-viewer-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.label(format!("경로: {}", info.path));
            ui.label(format!("값: {}", info.summary));
            if let Some(count) = info.children {
                ui.label(format!("자식: {count}개"));
            }
            ui.separator();

            if state.preview.is_ready() {
                canvas_preview(ui, state);
            } else if let Some(error) = state.preview.error().map(str::to_owned) {
                ui.colored_label(
                    Color32::RED,
                    format!("이 캔버스만 미리보기에 실패했다: {error}"),
                );
            }

            if info.canvas.is_some() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("PNG로 저장").clicked()
                        && let Err(error) = state.export_selected_canvas_png()
                    {
                        state.status = format!("PNG 저장 실패: {error}");
                    }
                    ui.weak(format!("저장 폴더: {}", state.export_dir.display()));
                    if let Some(last) = &state.last_export {
                        ui.weak(format!("마지막 저장: {}", last.display()));
                    }
                });
            }

            image_exports(ui, state);

            crate::tabs::animation::show(ui, state);

            if let Some(sound) = &info.sound {
                ui.add_space(6.0);
                ui.label(format!(
                    "사운드: {} · {}바이트 · {}ms",
                    sound_type_label(sound.sound_type()),
                    sound.data_length,
                    sound.duration_ms
                ));
                if let Some(format) = sound.wave_format {
                    ui.weak(format!(
                        "{}ch · {}Hz · {}bit",
                        format.channels, format.samples_per_sec, format.bits_per_sample
                    ));
                }
                sound_controls(ui, state);
                ui.horizontal(|ui| {
                    if ui.button("사운드 내보내기").clicked()
                        && let Err(error) = state.export_selected_sound()
                    {
                        state.status = format!("사운드 내보내기 실패: {error}");
                    }
                    ui.weak(format!("저장 폴더: {}", state.export_dir.display()));
                });
            }

            if let Some(uol) = &info.uol {
                ui.add_space(6.0);
                ui.label(format!("UOL: \"{}\"", uol.source));
                if uol.escaped {
                    ui.colored_label(
                        Color32::from_rgb(200, 170, 60),
                        "트리 밖 참조 — 이미지·패키지 경계를 벗어나 이 문서에서는 더 따라가지 않는다",
                    );
                } else {
                    ui.label(format!("해석: {}", uol.status));
                    if let Some(target) = &uol.target {
                        ui.label(format!("대상: {target}"));
                    }
                    if let Some(summary) = &uol.target_summary {
                        ui.label(format!("대상 값: {summary}"));
                    }
                }
            }

            if let Some(error) = &info.image_error {
                ui.add_space(6.0);
                ui.colored_label(Color32::RED, format!("이미지 오류: {error}"));
            }

            ui.add_space(8.0);
            // 렌더 계층(`wcr-render`)의 씬 그래프를 그대로 읽어 표시한다. 실제 wgpu 텍스처
            // (툴팁·아바타·맵)는 MAP-03에서 이 자리에 들어온다.
            let layers: Vec<&str> = state
                .scene
                .draw_order()
                .iter()
                .map(|layer| layer.name.as_str())
                .collect();
            ui.weak(format!("씬 레이어: {}", layers.join(" → ")));
        });
}

/// 사운드 재생 컨트롤(MAP-11): 재생·일시정지·정지 + 볼륨 + 상태.
fn sound_controls(ui: &mut Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        if ui.button("재생").clicked()
            && let Err(error) = state.play_selected_sound()
        {
            state.status = format!("사운드 재생 실패: {error}");
        }
        if ui.button("일시정지").clicked() {
            state.pause_sound();
        }
        if ui.button("정지").clicked() {
            state.stop_sound();
        }
        ui.label("볼륨");
        let mut volume = state.audio.volume();
        let response = ui.add(
            egui::Slider::new(&mut volume, 0.0..=1.0)
                .show_value(false)
                .clamping(egui::SliderClamping::Always),
        );
        let response = access::label_a11y(response, egui::Role::Slider, "볼륨");
        if (volume - state.audio.volume()).abs() > f32::EPSILON {
            state.set_volume(volume);
        }
        if response.drag_stopped() || (response.changed() && !response.dragged()) {
            state.save_settings();
        }
        ui.weak(format!("{:.0}%", state.audio.volume() * 100.0));
    });
    ui.weak(state.audio.status_text());
    if !state.audio.device_available() {
        ui.colored_label(
            Color32::from_rgb(200, 170, 60),
            "오디오 출력 장치 없음 — 무음 모드(재생 상태만 진행합니다)",
        );
    }
    if let Some(error) = state.audio.last_error().map(str::to_owned) {
        ui.colored_label(Color32::RED, format!("오디오 오류: {error}"));
    }
}

/// 캔버스 미리보기(큰 그림은 축소, 작은 그림은 정수 배율로 그린다).
fn canvas_preview(ui: &mut Ui, state: &AppState) {
    let Some(preview) = state.preview.ready() else {
        return;
    };
    let width = (preview.width as f32).max(1.0);
    let height = (preview.height as f32).max(1.0);
    let max_width = (ui.available_width() - 8.0).max(16.0);
    let fit = (max_width / width).min(MAX_PREVIEW_HEIGHT / height);
    let zoom = if fit < 1.0 {
        fit.max(0.05)
    } else {
        fit.min(MAX_ZOOM).floor().max(1.0)
    };
    let size = egui::vec2((width * zoom).max(1.0), (height * zoom).max(1.0));
    let zoom_label = if zoom < 1.0 {
        format!("×{zoom:.2}")
    } else {
        format!("×{zoom:.0}")
    };

    ui.label(format!(
        "캔버스 {} × {} · 표시 {zoom_label}",
        preview.width, preview.height
    ));

    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, Color32::from_gray(40));
    painter.image(
        preview.handle.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    painter.text(
        rect.left_bottom() + egui::vec2(4.0, -4.0),
        Align2::LEFT_BOTTOM,
        format!("{}×{} RGBA8", preview.width, preview.height),
        FontId::monospace(10.0),
        Color32::from_gray(200),
    );
    let _ = access::label_a11y(
        response,
        egui::Role::Image,
        format!("캔버스 미리보기 {}×{}", preview.width, preview.height),
    );
}

/// 사운드 종류 라벨(상태 표시·뷰어 공용).
fn sound_type_label(kind: wcr_wz::WzSoundType) -> &'static str {
    match kind {
        wcr_wz::WzSoundType::Mp3 => "MP3",
        wcr_wz::WzSoundType::Pcm => "PCM (WAV)",
        wcr_wz::WzSoundType::Binary => "바이너리",
        wcr_wz::WzSoundType::Unknown => "알 수 없음",
    }
}
