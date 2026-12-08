//! CharaSim 탭: 선택한 장비/아이템의 툴팁 카드 미리보기 + PNG 저장.
//!
//! 카드는 [`AppState::refresh_charsim`]이 만든다(상태 로직은 UI 밖 — `egui_kittest`가 검사한다).
//! 그리기는 `wcr-render`의 CPU 페인터 결과(RGBA8)를 텍스처로 올린 것이라, 화면과 PNG가 같다.

use egui::{Align2, Color32, FontId, Sense, Ui};

use crate::{access, state::AppState};

/// 미리보기 영역의 최대 높이(스크롤로 넘긴다).
const MAX_PREVIEW_HEIGHT: f32 = 720.0;

/// CharaSim 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("CharaSim");
    ui.add_space(4.0);

    state.refresh_charsim(ui.ctx());
    if state.charsim.linker_loading() {
        // 문자열 사전을 읽는 동안에는 입력이 없어도 계속 그려야 한다(반응형 eframe).
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }

    if let Some(error) = state.charsim.error.clone() {
        ui.colored_label(
            Color32::RED,
            format!("이 항목의 툴팁을 만들지 못했다: {error}"),
        );
    }
    if let Some(error) = state.charsim.font_error.clone() {
        ui.colored_label(Color32::from_rgb(200, 170, 60), format!("폰트: {error}"));
    }
    if let Some(error) = state.charsim.linker_error.clone() {
        ui.weak(error);
    }
    if let Some(source) = state.charsim.linker_source.clone() {
        ui.weak(format!("문자열 사전: {}", source.display()));
    }

    let Some(preview) = state.charsim.preview.as_ref() else {
        if state.charsim.linker_loading() {
            ui.label("문자열 사전(String.wz)을 읽는 중…");
            ui.weak("이미 열어 둔 문서는 그대로 쓸 수 있다 — 읽기가 끝나면 카드가 나온다.");
        } else {
            ui.label(
                "왼쪽 트리에서 장비(예: 01002000.img)나 아이템(예: 02000000.img)을 선택하세요.",
            );
        }
        return;
    };
    // 미리보기에서 필요한 값만 복사해 빌림을 끝낸다(아래에서 `state`를 다시 빌린다).
    let kind = preview.kind.label();
    let card_kind = preview.kind;
    let (width, height) = (preview.width, preview.height);
    let title = preview.title.clone();
    let texture = preview.handle.id();
    let plain = preview.plain.clone();

    ui.label(format!("{kind} · {width}×{height}"));
    if card_kind == crate::CharaSimKind::Skill {
        // `level_cap()`(컴뱃오더스·V스킬 100)은 `skill_max`에 이미 들어 있다. 레벨 0도 고를 수 있다.
        let max = state.charsim.skill_max.max(0);
        let mut level = state.charsim.skill_level.clamp(0, max);
        ui.horizontal(|ui| {
            ui.label("스킬 레벨");
            let response = ui.add(egui::DragValue::new(&mut level).range(0..=max));
            // `DragValue`의 AccessKit 역할은 `Role::SpinButton`이다 — `Role::Button`으로 덮지 않는다.
            let _ = access::label_a11y(response, egui::Role::SpinButton, "스킬 레벨 입력");
            if level != state.charsim.skill_level {
                state.charsim.skill_level = level;
                state.charsim.skill_level_chosen = true;
                state.charsim.invalidate();
            }
        });
    }
    if card_kind == crate::CharaSimKind::Quest {
        // 원본 `QuestTooltipRenderer`는 한 번에 한 상태의 카드를 그린다(`DefaultState`).
        use wcr_core::chara::tooltip::QuestState;
        ui.horizontal(|ui| {
            ui.label("퀘스트 상태");
            let current = state.charsim.quest_state;
            for (label, value) in [
                ("시작 가능", QuestState::Available),
                ("진행 중", QuestState::InProgress),
                ("완료", QuestState::Completed),
            ] {
                if ui.selectable_label(current == value, label).clicked() && current != value {
                    state.charsim.quest_state = value;
                    state.charsim.invalidate();
                }
            }
        });
    }
    ui.label(format!("이름: {title}"));
    if state.charsim.cross_refs > 0 {
        ui.weak(format!(
            "다른 스킬 참조 {}개를 이 문서에서 풀었다",
            state.charsim.cross_refs
        ));
    }

    ui.horizontal(|ui| {
        if ui.button("PNG로 저장").clicked()
            && let Err(error) = state.export_charsim_png()
        {
            state.status = format!("툴팁 PNG 저장 실패: {error}");
        }
        ui.weak(format!("저장 폴더: {}", state.export_dir.display()));
        if let Some(last) = &state.last_export {
            ui.weak(format!("마지막 저장: {}", last.display()));
        }
    });

    ui.add_space(4.0);
    let width = width as f32;
    let height = height as f32;
    let max_width = (ui.available_width() - 12.0).max(64.0);
    // 좁으면 축소(0.5배까지)하되 **넓다고 확대하지는 않는다**(1.0 상한) — 넓은 패널에서 카드가
    // 픽셀을 뚜렷하게 보이도록 부풀어 보이면 실제 크기를 오해한다.
    let zoom = (max_width / width).clamp(0.5, 1.0);
    // 긴 카드도 종횡비를 유지한 채 스크롤한다(예전에는 높이만 잘라 비율이 깨졌다).
    egui::ScrollArea::vertical()
        .id_salt("wcr-charsim-preview")
        .max_height(MAX_PREVIEW_HEIGHT)
        .show(ui, |ui| {
            let size = egui::vec2(width * zoom, height * zoom);
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, 3.0, Color32::from_gray(32));
            painter.image(
                texture,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            painter.text(
                rect.left_bottom() + egui::vec2(4.0, -4.0),
                Align2::LEFT_BOTTOM,
                format!("{width:.0}×{height:.0} RGBA8"),
                FontId::monospace(10.0),
                Color32::from_gray(200),
            );
            let _ = access::label_a11y(
                response,
                egui::Role::Image,
                format!("CharaSim 툴팁 미리보기 {width:.0}×{height:.0}"),
            );
        });

    ui.add_space(6.0);
    egui::CollapsingHeader::new("카드 텍스트로 보기")
        .id_salt("wcr-charsim-plain")
        .show(ui, |ui| {
            ui.monospace(plain.clone());
        });
}
