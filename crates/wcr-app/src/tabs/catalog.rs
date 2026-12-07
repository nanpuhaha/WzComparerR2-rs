//! 카탈로그 탭 — 문자열 사전으로 항목을 찾아 미리보기·비교로 넘긴다(Slice 3).
//!
//! 화면은 목록 하나뿐이다(이름·ID·종류). 항목을 누르면:
//!
//! * `미리보기` — 트리에서 그 모델 노드를 선택한다(CharaSim 탭이 카드를 만든다).
//! * `A`/`B` — 같은 이동을 한 뒤 EasyComparer 스냅샷으로 고정한다.
//!
//! 사전은 워커가 읽으므로, 아직이면 "읽는 중"만 보여 준다(`AppState::refresh_catalog`).

use egui::Ui;

use crate::catalog::CatalogKind;
use crate::easycompare::CompareSide;
use crate::state::AppState;

/// 카탈로그 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("카탈로그");
    ui.add_space(2.0);
    ui.label("이름으로 장비·아이템·스킬·몹·NPC를 찾는다(문자열 사전 기준).");

    ui.horizontal(|ui| {
        ui.label("종류");
        let combo = egui::ComboBox::from_id_salt("wcr-catalog-kind")
            .selected_text(state.catalog.kind.label())
            .show_ui(ui, |ui| {
                for kind in [
                    CatalogKind::All,
                    CatalogKind::Gear,
                    CatalogKind::Item,
                    CatalogKind::Skill,
                    CatalogKind::Mob,
                    CatalogKind::Npc,
                ] {
                    if ui
                        .selectable_label(state.catalog.kind == kind, kind.label())
                        .clicked()
                    {
                        state.set_catalog_kind(kind);
                    }
                }
            });
        let _ = crate::access::label_a11y(combo.response, egui::Role::ComboBox, "카탈로그 종류");
        ui.label("이름");
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.catalog.filter)
                .hint_text("이름 일부")
                .desired_width(180.0),
        );
        let _ = crate::access::label_a11y(response, egui::Role::TextInput, "카탈로그 이름 필터");
    });

    state.refresh_catalog();
    let status = state.catalog.status.clone();
    ui.weak(status);
    if state.charsim.linker_loading() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
        ui.label("문자열 사전을 읽는 중…");
        return;
    }
    if state.catalog.entries.is_empty() {
        ui.label("찾는 항목이 없다.");
        return;
    }

    ui.separator();
    // 목록은 복사해 둔다(아래에서 `state`를 다시 빌려 점프·고정을 한다).
    let kind_is_all = state.catalog.kind == CatalogKind::All;
    let entries: Vec<crate::catalog::CatalogEntry> = state.catalog.entries.clone();
    let row_height = ui
        .text_style_height(&egui::TextStyle::Body)
        .max(ui.spacing().interact_size.y)
        .max(20.0);
    egui::ScrollArea::vertical()
        .id_salt("wcr-catalog-list")
        .auto_shrink([false, false])
        .show_rows(ui, row_height, entries.len(), |ui, range| {
            for entry in &entries[range] {
                let id_prefix = if kind_is_all {
                    format!("{} ", entry.kind.label())
                } else {
                    String::new()
                };
                ui.push_id((entry.kind.label(), entry.id), |ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_height(row_height);
                        let text = format!("{} {} {}", entry.kind.label(), entry.id, entry.name);
                        let label = ui.label(text);
                        let _ = crate::access::label_a11y(
                            label,
                            egui::Role::Label,
                            format!(
                                "카탈로그 항목 {} {} {}",
                                entry.kind.label(),
                                entry.id,
                                entry.name
                            ),
                        );
                        if crate::access::icon_button(
                            ui,
                            "→",
                            &format!("{id_prefix}{} 미리보기", entry.id),
                        )
                        .clicked()
                            && let Err(error) = state.catalog_jump(entry.kind, entry.id)
                        {
                            state.status = error;
                        }
                        if crate::access::icon_button(
                            ui,
                            "A",
                            &format!("{id_prefix}{} A로 고정", entry.id),
                        )
                        .clicked()
                            && let Err(error) =
                                state.catalog_capture(entry.kind, entry.id, CompareSide::Left)
                        {
                            state.status = error;
                        }
                        if crate::access::icon_button(
                            ui,
                            "B",
                            &format!("{id_prefix}{} B로 고정", entry.id),
                        )
                        .clicked()
                            && let Err(error) =
                                state.catalog_capture(entry.kind, entry.id, CompareSide::Right)
                        {
                            state.status = error;
                        }
                    });
                });
            }
        });
}
