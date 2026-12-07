//! 검색 탭(SRCH-02): 조건 입력 · 백그라운드 실행 · 진행률 · 결과 점프 · 내보내기.
//!
//! 모든 상태는 [`AppState`]의 `search`([`crate::search::SearchPanel`])에 있다. 이 파일은
//! 그리기와 버튼 처리만 한다 — `egui_kittest`가 상태로 결과를 검사할 수 있다.

use egui::{Color32, RichText, Ui};

use crate::access;
use crate::path::NodePath;
use crate::search::ExportFormat;
use crate::state::AppState;
use wcr_core::query::{TextMatchMode, TextPattern, ValueKind};

/// 검색 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("이미지 내부 검색");
    ui.weak("열지 않은 .img 안쪽까지 백그라운드로 훑습니다. 결과를 누르면 트리로 이동합니다.");

    let Some(document) = state.document.as_ref() else {
        ui.add_space(8.0);
        ui.label("문서를 열지 않았습니다 — 왼쪽 트리에서 파일을 먼저 여세요.");
        return;
    };
    let title = document.title().to_owned();
    let path = document.path().to_path_buf();
    let running = state.search.is_running();

    conditions(ui, state, running);

    ui.separator();
    let mut start = false;
    let mut cancel = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!running, egui::Button::new("검색 실행"))
            .on_hover_text("조건에 맞는 노드를 컨테이너와 이미지 안쪽에서 찾습니다")
            .clicked()
        {
            start = true;
        }
        if ui
            .add_enabled(running, egui::Button::new("취소"))
            .on_hover_text("이미지 하나를 마치는 대로 멈춥니다")
            .clicked()
        {
            cancel = true;
        }
        ui.weak(&title);
    });
    if start {
        let mut panel = std::mem::take(&mut state.search);
        let result = panel.start(&path, &title);
        state.search = panel;
        if let Err(error) = result {
            state.search.error = Some(error.clone());
            state.status = format!("검색을 시작하지 못했다: {error}");
        } else {
            state.status = format!("검색 시작: {title}");
        }
    }
    if cancel {
        state.search.cancel();
        state.status = "검색을 취소했다".to_owned();
    }

    progress(ui, state);
    if let Some(error) = state.search.error.clone() {
        ui.colored_label(Color32::RED, format!("오류: {error}"));
    }
    ui.add_space(4.0);
    results(ui, state);
}

/// 조건 입력 묶음.
fn conditions(ui: &mut Ui, state: &mut AppState, running: bool) {
    egui::Grid::new("wcr-search-conditions")
        .num_columns(6)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            // 이름 조건
            ui.label("이름");
            pattern_row(ui, state, running, Field::Name);
            ui.end_row();

            // 값 조건
            ui.label("값");
            pattern_row(ui, state, running, Field::Value);
            ui.end_row();

            ui.label("값 종류");
            let mut kind = state.search.spec.value_kind;
            let combo = egui::ComboBox::from_id_salt("wcr-search-value-kind")
                .selected_text(kind.label())
                .show_ui(ui, |ui| {
                    for option in ValueKind::ALL {
                        ui.selectable_value(&mut kind, option, option.label());
                    }
                });
            let _ = access::label_a11y(combo.response, egui::Role::ComboBox, "값 종류");
            state.search.spec.value_kind = kind;

            ui.label("숫자 범위");
            let _ = access::label_a11y(
                ui.add(
                    egui::TextEdit::singleline(&mut state.search.number_min_text)
                        .hint_text("하한")
                        .desired_width(70.0),
                ),
                egui::Role::TextInput,
                "숫자 하한",
            );
            let _ = access::label_a11y(
                ui.add(
                    egui::TextEdit::singleline(&mut state.search.number_max_text)
                        .hint_text("상한")
                        .desired_width(70.0),
                ),
                egui::Role::TextInput,
                "숫자 상한",
            );
            ui.end_row();

            ui.label("최대 깊이");
            let _ = access::label_a11y(
                ui.add(
                    egui::TextEdit::singleline(&mut state.search.depth_text)
                        .hint_text("제한 없음")
                        .desired_width(70.0),
                ),
                egui::Role::TextInput,
                "최대 깊이",
            );
            ui.label("결과 상한");
            let _ = access::label_a11y(
                ui.add(
                    egui::TextEdit::singleline(&mut state.search.limit_text)
                        .hint_text("50000")
                        .desired_width(90.0),
                ),
                egui::Role::TextInput,
                "결과 상한",
            );
            ui.end_row();

            ui.label("범위");
            ui.checkbox(&mut state.search.spec.include_images, "이미지 내부 포함")
                .on_hover_text(
                    "끄면 컨테이너 트리의 이름·값만 봅니다(이미지를 열지 않아 빠릅니다)",
                );
            ui.end_row();
        });

    ui.horizontal(|ui| {
        ui.label("조건 파일");
        let _ = access::label_a11y(
            ui.add(
                egui::TextEdit::singleline(&mut state.search.conditions_path)
                    .hint_text("예: /tmp/query.wq")
                    .desired_width(260.0),
            ),
            egui::Role::TextInput,
            "조건 파일 경로",
        );
        let path_text = state.search.conditions_path.trim().to_owned();
        if ui.button("조건 저장").clicked() {
            let path = if path_text.is_empty() {
                state.export_dir.join("query.wq")
            } else {
                std::path::PathBuf::from(&path_text)
            };
            state.search.conditions_path = path.display().to_string();
            match state.search.save_conditions(&path) {
                Ok(written) => {
                    state.status = format!("검색 조건을 저장했다: {}", written.display())
                }
                Err(error) => {
                    state.search.error = Some(error.clone());
                    state.status = format!("조건 저장 실패: {error}");
                }
            }
        }
        if ui.button("조건 불러오기").clicked() {
            let path = std::path::PathBuf::from(&path_text);
            if path.as_os_str().is_empty() {
                state.status = "조건 파일 경로를 넣으세요".to_owned();
            } else {
                match state.search.load_conditions(&path) {
                    Ok(()) => state.status = format!("검색 조건을 불러왔다: {}", path.display()),
                    Err(error) => {
                        state.search.error = Some(error.clone());
                        state.status = format!("조건 불러오기 실패: {error}");
                    }
                }
            }
        }
        let _ = running;
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Value,
}

/// 한 줄: 비교 방식 + 문자열 + 대소문자.
fn pattern_row(ui: &mut Ui, state: &mut AppState, running: bool, field: Field) {
    let slot = match field {
        Field::Name => &mut state.search.spec.name,
        Field::Value => &mut state.search.spec.value,
    };
    if slot.is_none() {
        *slot = Some(TextPattern::contains(String::new()));
    }
    let Some(pattern) = slot.as_mut() else {
        return;
    };

    let (combo_label, input_label, case_label) = match field {
        Field::Name => ("이름 비교 방식", "이름 조건", "이름 대소문자 구분"),
        Field::Value => ("값 비교 방식", "값 조건", "값 대소문자 구분"),
    };

    let mut mode = pattern.mode;
    let combo = egui::ComboBox::from_id_salt(combo_label)
        .selected_text(mode.label())
        .show_ui(ui, |ui| {
            for option in TextMatchMode::ALL {
                ui.selectable_value(&mut mode, option, option.label());
            }
        });
    let _ = access::label_a11y(combo.response, egui::Role::ComboBox, combo_label);
    pattern.mode = mode;

    let _ = access::label_a11y(
        ui.add_enabled(
            !running,
            egui::TextEdit::singleline(&mut pattern.text)
                .hint_text(match pattern.mode {
                    TextMatchMode::Regex => r"정규식 (예: ^Mob.+\.img$)",
                    TextMatchMode::Wildcard => "와일드카드 (예: Mob*.img)",
                    _ => "문자열",
                })
                .desired_width(220.0),
        ),
        egui::Role::TextInput,
        input_label,
    );
    ui.checkbox(&mut pattern.case_sensitive, case_label);
}

/// 진행률·요약.
fn progress(ui: &mut Ui, state: &mut AppState) {
    state.poll_search();
    let (scanned, total) = (state.search.scanned_images, state.search.total_images);
    let running = state.search.is_running();
    let fraction = if total > 0 {
        scanned as f32 / total as f32
    } else {
        0.0
    };
    ui.horizontal(|ui| {
        ui.add(
            egui::ProgressBar::new(fraction)
                .desired_width(220.0)
                .text(if total > 0 {
                    format!("이미지 {scanned}/{total}")
                } else if running {
                    "이미지 세는 중…".to_owned()
                } else {
                    "대기".to_owned()
                }),
        );
        if running {
            ui.weak("검색 중…");
        } else if state.search.finished {
            ui.weak(format!(
                "완료: {}건 · 노드 {}개 · 이미지 {}개 · {}ms",
                state.search.results.len(),
                state.search.scanned_nodes,
                state.search.scanned_images,
                state.search.elapsed_ms
            ));
            if state.search.truncated {
                ui.colored_label(
                    Color32::from_rgb(200, 150, 40),
                    "결과 상한에 닿아 중단했다(상한을 올려 다시 실행)",
                );
            }
            if state.search.failed_images > 0 {
                ui.colored_label(
                    Color32::from_rgb(200, 150, 40),
                    format!("열지 못한 이미지 {}개", state.search.failed_images),
                );
            }
        } else {
            ui.weak("조건을 넣고 '검색 실행'을 누르세요");
        }
        if !state.search.note.is_empty() {
            ui.weak(&state.search.note);
        }
    });
    if running {
        // 진행률을 계속 갱신한다(워커가 보내는 메시지는 다음 프레임에 읽는다).
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// 결과 목록(페이지 단위)과 내보내기.
fn results(ui: &mut Ui, state: &mut AppState) {
    let page_count = state.search.page_count();
    let page = state.search.page + 1;
    let mut jump: Option<wcr_core::query::SearchHit> = None;
    let mut next = false;
    let mut prev = false;
    let mut export: Option<ExportFormat> = None;

    ui.horizontal(|ui| {
        if ui
            .add_enabled(state.search.page > 0, egui::Button::new("이전 페이지"))
            .clicked()
        {
            prev = true;
        }
        ui.label(format!("{page} / {page_count}"));
        if ui
            .add_enabled(page < page_count, egui::Button::new("다음 페이지"))
            .clicked()
        {
            next = true;
        }
        ui.separator();
        if ui.button("TXT 내보내기").clicked() {
            export = Some(ExportFormat::Txt);
        }
        if ui.button("JSON 내보내기").clicked() {
            export = Some(ExportFormat::Json);
        }
        if ui.button("XML 내보내기").clicked() {
            export = Some(ExportFormat::Xml);
        }
        ui.weak(format!("결과 {}건", state.search.results.len()));
    });

    if prev {
        state.search.prev_page();
    }
    if next {
        state.search.next_page();
    }
    if let Some(format) = export {
        let dir = state.export_dir.clone();
        match state.search.export(&dir, format) {
            Ok(written) => state.status = format!("검색 결과를 저장했다: {}", written.display()),
            Err(error) => {
                state.search.error = Some(error.clone());
                state.status = format!("검색 결과 저장 실패: {error}");
            }
        }
    }

    let hits = state.search.page_slice();
    egui::ScrollArea::vertical()
        .id_salt("wcr-search-results")
        .auto_shrink([false, false])
        .max_height(ui.available_height().max(120.0))
        .show(ui, |ui| {
            if hits.is_empty() {
                ui.weak("결과가 없습니다.");
                return;
            }
            for hit in hits {
                let label = format!("{}  —  {}", hit.name_path, hit.value);
                let response = ui.selectable_label(false, RichText::new(label).monospace());
                if response.clicked() {
                    jump = Some(hit.clone());
                }
                response.on_hover_text(format!("타입: {}", hit.type_name));
            }
        });

    if let Some(hit) = jump {
        state.jump_to_search_hit(&hit);
    }
}

/// 결과 한 줄의 색인·이름으로 트리 경로를 복원한다.
#[must_use]
pub fn path_from_hit(hit: &wcr_core::query::SearchHit) -> NodePath {
    let names: Vec<&str> = if hit.name_path.is_empty() {
        Vec::new()
    } else {
        hit.name_path.split('/').collect()
    };
    let mut path = NodePath::root();
    for (name, index) in names.iter().zip(hit.indices.iter()) {
        path = path.join(*index, *name);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::path_from_hit;
    use wcr_core::query::SearchHit;

    #[test]
    fn hit_paths_keep_duplicate_indexes() {
        let hit = SearchHit {
            name_path: "Mob.img/dup".to_owned(),
            indices: vec![3, 7],
            type_name: "int".to_owned(),
            value: "9".to_owned(),
        };
        let path = path_from_hit(&hit);
        assert_eq!(path.display(), "Mob.img/dup");
        assert_eq!(path.key(), "Mob.img#3/dup#7");
    }

    #[test]
    fn root_hit_is_empty_path() {
        let hit = SearchHit {
            name_path: String::new(),
            indices: Vec::new(),
            type_name: "none".to_owned(),
            value: String::new(),
        };
        assert!(path_from_hit(&hit).is_root());
    }
}
