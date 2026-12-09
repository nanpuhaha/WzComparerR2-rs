//! 비교 탭 — 실제 문서 두 벌을 골라 차이 목록을 보고 HTML 리포트를 만든다(CMP-01~03).
//!
//! # 화면 순서
//!
//! 1. **A(구버전) 고르기** — 경로 칸에 `.wz`·폴더·`.ms`를 넣고 `A 열기`. 신버전은 지금 열린 문서다.
//! 2. **옵션** — PNG 비교 3단계, `_inlink`/`_outlink` 해석, 하위 `.wz` 무시, 비교할 최상위 이름.
//! 3. **비교 실행** — 컨테이너 수준(이미지는 크기·체크섬) 차이 목록.
//! 4. **HTML 리포트** — 변경된 이미지 안까지 비교해 `index.html`·`<종류>.html`·PNG를 만든다.
//!    이미지 수백 개를 열 수 있어 워커 스레드에서 돌고, 진행률·취소를 여기서 본다.

use egui::Ui;

use crate::access;
use crate::state::AppState;
use wcr_core::compare::tree::PngComparison;

/// 비교 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("비교");
    ui.add_space(4.0);
    state.poll_compare_report();

    egui::ScrollArea::vertical()
        .id_salt("wcr-compare-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            old_document_row(ui, state);
            ui.separator();
            options(ui, state);
            ui.separator();
            run_row(ui, state);
            ui.separator();
            result_list(ui, state);
            ui.separator();
            report_section(ui, state);
        });
}

fn old_document_row(ui: &mut Ui, state: &mut AppState) {
    ui.label("A(구버전) — 신버전은 지금 열린 문서다.");
    ui.horizontal(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.compare.old_path_input)
                .hint_text("예: /data/old/Character/Cap/Cap.wz · Data/String(폴더) · Mob_00000.ms")
                .desired_width(320.0),
        );
        let _ = access::label_a11y(response, egui::Role::TextInput, "구버전 문서 경로");
        if ui.button("A 열기").clicked()
            && let Err(error) = state.open_compare_old()
        {
            state.status = format!("구버전 문서를 열지 못했다: {error}");
        }
        if ui.button("A 비우기").clicked() {
            state.clear_compare_old();
        }
    });
    if let Some(document) = &state.compare.old {
        ui.label(format!(
            "A: {} · {} · 노드 {}개",
            document.title(),
            document.kind().label(),
            document.root().node_count()
        ));
    }
    if let Some(error) = &state.compare.old_error {
        ui.colored_label(egui::Color32::RED, format!("A 열기 실패: {error}"));
    }
    ui.weak(&state.compare.status);
}

fn options(ui: &mut Ui, state: &mut AppState) {
    ui.collapsing("옵션", |ui| {
        let mut settings = state.compare.settings.clone();
        ui.horizontal(|ui| {
            ui.label("PNG 비교");
            let combo = egui::ComboBox::from_id_salt("wcr-compare-png")
                .selected_text(settings.png.label())
                .show_ui(ui, |ui| {
                    for mode in [
                        PngComparison::SizeOnly,
                        PngComparison::SizeAndDataLength,
                        PngComparison::Pixel,
                    ] {
                        ui.selectable_value(&mut settings.png, mode, mode.label());
                    }
                });
            let _ = access::label_a11y(combo.response, egui::Role::ComboBox, "PNG 비교 방식");
            ui.checkbox(
                &mut settings.resolve_links,
                "PNG 링크(_inlink/_outlink) 해석",
            );
            ui.checkbox(&mut settings.ignore_wz_file, "하위 .wz 파일 무시");
        });
        ui.horizontal(|ui| {
            ui.label("리포트");
            ui.checkbox(&mut settings.report_png, "PNG·MP3 포함");
            ui.checkbox(&mut settings.report_added, "추가 이미지 전체 노드");
            ui.checkbox(&mut settings.report_removed, "제거 이미지 전체 노드");
            ui.checkbox(&mut settings.hash_file_names, "파일 이름 해시(MD5)");
        });
        ui.horizontal(|ui| {
            ui.label("추가 CSS");
            let response = ui.add(
                egui::TextEdit::singleline(&mut settings.custom_css)
                    .hint_text("style.css 뒤에 붙일 규칙(선택)")
                    .desired_width(300.0),
            );
            let _ = access::label_a11y(response, egui::Role::TextInput, "추가 CSS");
        });

        ui.add_space(4.0);
        ui.label("비교할 최상위 이름(체크를 끄면 건너뛴다)");
        let names = top_level_names(state);
        if names.is_empty() {
            ui.weak("신버전 문서를 열면 최상위 이름이 나온다.");
        }
        for name in names {
            let mut checked = !settings.skip.contains(&name);
            if ui.checkbox(&mut checked, &name).changed() {
                if checked {
                    settings.skip.remove(&name);
                } else {
                    settings.skip.insert(name.clone());
                }
            }
        }
        state.compare.settings = settings;
    });
}

/// 스킵 체크박스에 올릴 최상위 이름 — WZ 타입(`String`, `Character.wz` …)만.
///
/// 이미지 목록(`01000000.img` …)은 원본 `SelectedNodes`처럼 타입 단위로 거르는 대상이 아니고,
/// 수천 개를 체크박스로 늘어놓으면 화면이 쓸모없어진다.
fn top_level_names(state: &AppState) -> Vec<String> {
    state.document.as_ref().map_or_else(Vec::new, |document| {
        document
            .root()
            .children
            .iter()
            .filter(|child| {
                matches!(child.value, wcr_wz::WzValue::None)
                    || child.name.to_ascii_lowercase().ends_with(".wz")
            })
            .take(64)
            .map(|child| child.name.clone())
            .collect()
    })
}

fn run_row(ui: &mut Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        if ui.button("차이 계산").clicked()
            && let Err(error) = state.run_compare()
        {
            state.status = error;
        }
        let counts = state.compare.counts();
        ui.label(format!(
            "변경 {} · 추가 {} · 제거 {}",
            counts[0], counts[1], counts[2]
        ));
        if let Some(result) = &state.compare.result
            && !result.errors.is_empty()
        {
            ui.colored_label(
                egui::Color32::from_rgb(200, 170, 60),
                format!("오류 {}건", result.errors.len()),
            );
        }
    });
}

fn result_list(ui: &mut Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        ui.label("경로 검색");
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.compare.filter)
                .hint_text("예: Cap/0100200")
                .desired_width(200.0),
        );
        let _ = access::label_a11y(response, egui::Role::TextInput, "차이 경로 검색");
        ui.checkbox(&mut state.compare.show[0], "변경");
        ui.checkbox(&mut state.compare.show[1], "추가");
        ui.checkbox(&mut state.compare.show[2], "제거");
    });

    if state.compare.result.is_none() {
        ui.weak("'차이 계산'을 누르면 차이 목록이 나온다.");
        return;
    }
    let visible = state.compare.visible();
    if visible.is_empty() {
        ui.label("조건에 맞는 차이가 없다 — 완전히 같은 문서이거나 필터가 좁다.");
        return;
    }
    ui.weak(format!(
        "{}건 표시 (전체 {}건)",
        visible.len(),
        state.compare.differences().len()
    ));
    egui::ScrollArea::vertical()
        .id_salt("wcr-compare-list")
        .max_height(260.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for difference in visible {
                let badge = match difference.kind {
                    wcr_core::DifferenceKind::Changed => "변경",
                    wcr_core::DifferenceKind::Added => "추가",
                    wcr_core::DifferenceKind::Removed => "제거",
                };
                let image = if difference.image { " [img]" } else { "" };
                let old = difference.old.as_deref().unwrap_or("-");
                let new = difference.new.as_deref().unwrap_or("-");
                ui.label(format!(
                    "[{badge}]{image} {}  {old} → {new}",
                    difference.path
                ));
            }
        });
}

fn report_section(ui: &mut Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        if ui.button("HTML 리포트 내보내기").clicked()
            && let Err(error) = state.start_compare_report()
        {
            state.status = error;
        }
        if state.compare.report_running() {
            if ui.button("취소").clicked() {
                state.cancel_compare_report();
            }
            if let Some(job) = &state.compare.report {
                // 애니메이션 스피너는 매 프레임 다시 그리게 만든다 — 헤드리스 테스트가
                // `Harness::run`에서 끝나지 않으므로 진행 문구만 보여 준다.
                ui.label(format!("진행: {}", job.progress_text()));
            }
        }
        ui.weak(format!("저장 폴더: {}", state.export_dir.display()));
    });
    if !state.compare.report_status.is_empty() {
        ui.label(&state.compare.report_status);
    }
    if let Some(path) = &state.compare.last_report {
        ui.label(format!("마지막 리포트: {}", path.display()));
        ui.weak("폴더의 index.html을 열면 파일 → 이미지 → 노드 순서로 이어진다.");
    }
    if let Some(job) = &state.compare.report
        && job.started.elapsed().as_secs() > 1
    {
        ui.weak("이미지가 많으면 몇 분 걸린다 — 취소하면 폴더에 아무것도 쓰지 않는다.");
    }
}

#[cfg(test)]
mod tests {
    use crate::state::AppState;

    #[test]
    fn compare_state_starts_with_all_kinds_visible() {
        let state = AppState::empty();
        assert_eq!(state.compare.show, [true, true, true]);
        assert!(state.compare.differences().is_empty());
    }

    #[test]
    fn running_compare_without_documents_reports_what_is_missing() {
        let mut state = AppState::empty();
        let error = state.run_compare().expect_err("문서가 없다");
        assert!(error.contains("신버전"));
        assert!(state.compare.result.is_none());
    }
}
