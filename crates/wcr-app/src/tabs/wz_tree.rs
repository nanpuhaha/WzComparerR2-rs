//! WZ 트리 탭: 접기/펼치기 · 검색 · 패키지 경고 · 항목별 이미지 오류.
//!
//! # 상태를 경로로 두는 이유
//!
//! 실제 WZ에는 같은 이름의 자식이 여럿 있다. 이름으로 펼침 상태를 두면 두 번째 `dup`을 펼칠 때
//! 첫 번째도 같이 펼쳐지고 egui `Id`도 충돌한다. 그래서 [`NodePath`](crate::path::NodePath)를 그대로 키로 쓴다.
//!
//! # 이미지 노드
//!
//! 디렉터리 `.img`의 내용은 파일에 미리 들어 있지 않다(`Document`가 필요할 때 연다).
//! 펼치기 전에는 `document.children()`이 `None`이라 안쪽이 보이지 않고, 펼치면 연 뒤에 보인다.
//! 열기에 실패한 이미지는 **그 행에만** "이미지 오류"가 붙고 나머지 트리는 그대로 동작한다.
//!
//! # 가상화
//!
//! 화면에 보이는 행은 [`crate::tree::show`]가 `ScrollArea::show_rows`로 그린다. 여기서는
//! 평탄화 캐시([`crate::tree::VisibleTree`])를 최신으로 맞추고 사용자 동작(클릭/토글)만 처리한다.

use egui::Ui;

use crate::access;
use crate::state::AppState;
use crate::tree;

/// 트리 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("WZ 트리");
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.filter)
                .hint_text("이름 검색")
                .desired_width(150.0),
        );
        let _ = access::label_a11y(response, egui::Role::TextInput, "노드 이름 검색");
        if ui.button("모두 펼치기").clicked() {
            state.expand_all();
        }
        if ui.button("모두 접기").clicked() {
            state.collapse_all();
        }
    });

    if state.document.is_none() {
        start_screen(ui, state);
        return;
    }

    if state.ensure_expanded_images() {
        // 남은 이미지는 다음 프레임에 연다(한 프레임에 몰아 열지 않는다).
        ui.ctx().request_repaint();
    }

    // 평탄화(캐시가 맞으면 아무 일도 하지 않는다).
    state.ensure_tree_rows();

    // 경고는 문서를 빌리지 않고 복사해 온다(아래에서 트리 상태를 가변으로 쓴다).
    let warnings = state.warnings().to_vec();
    warnings_section(ui, &warnings);

    ui.horizontal(|ui| {
        let rows = state.tree.len();
        let builds = state.tree.builds();
        ui.weak(format!("행 {rows}개 · 평탄화 {builds}회"));
        if let Some((images, bytes)) = state.image_cache_stats() {
            ui.weak(format!("이미지 캐시 {images}개 / {}", format_bytes(bytes)));
        }
    });

    let jump_index = state.locate_jump();
    if state.pending_jump.is_some() {
        // 행 목록이 아직 대상을 담지 못했다 — 다음 프레임에 다시 찾는다.
        ui.ctx().request_repaint();
    }
    let selected = state.selected.clone();

    // 대여 충돌을 피하려고 행 목록을 잠깐 꺼낸다(프레임마다 경로를 복제하지 않는다).
    let rows = state.tree.take_rows();
    let action = tree::show(ui, &rows, selected.as_ref(), jump_index);
    state.tree.restore_rows(rows);

    if let Some(path) = action.toggled {
        state.toggle(&path);
    }
    if let Some(path) = action.clicked {
        state.select(&path);
    }
}

/// 바이트를 사람이 읽는 단위로.
fn format_bytes(bytes: usize) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    let value = bytes as f64;
    if value >= MIB {
        format!("{:.1}MB", value / MIB)
    } else if value >= KIB {
        format!("{:.0}KB", value / KIB)
    } else {
        format!("{bytes}B")
    }
}

/// 문서를 열지 않았을 때: 안내 + 최근 문서(APP-02).
fn start_screen(ui: &mut Ui, state: &mut AppState) {
    ui.add_space(6.0);
    ui.label("문서를 열지 않았습니다.");
    ui.weak("도구 모음의 '파일 열기…'·'폴더 열기…'를 누르거나, 경로 칸에 .wz·.ms 파일이나 폴더 경로를 넣고 '열기'를 누르세요.");
    ui.add_space(10.0);

    let recent: Vec<std::path::PathBuf> = state.recent().to_vec();
    if recent.is_empty() {
        ui.weak("최근에 연 문서가 없습니다.");
        return;
    }

    ui.heading("최근 문서");
    let mut open: Option<std::path::PathBuf> = None;
    for path in &recent {
        if ui
            .button(format!("최근: {}", path.display()))
            .on_hover_text(path.display().to_string())
            .clicked()
        {
            open = Some(path.clone());
        }
    }
    if ui.button("최근 문서 비우기").clicked() {
        state.clear_recent();
    }
    if let Some(path) = open
        && let Err(error) = state.open_path(&path)
    {
        state.status = format!("최근 문서를 열지 못했다: {error}");
    }
}

/// 패키지 병합 경고(폴더 연결 실패·분할 조각 누락 등).
fn warnings_section(ui: &mut Ui, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(format!("패키지 경고 {}건", warnings.len()))
        .id_salt("wcr-package-warnings")
        .show(ui, |ui| {
            for warning in warnings {
                ui.label(format!("• {warning}"));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::format_bytes;
    use crate::path::NodePath;
    use crate::state::AppState;

    #[test]
    fn byte_units_are_readable() {
        assert_eq!(format_bytes(512), "512B");
        assert_eq!(format_bytes(2048), "2KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.0MB");
    }

    #[test]
    fn jump_sets_pending_scroll_target() {
        let mut state = AppState::empty();
        let path = NodePath::root().join(0, "Mob.img");
        state.jump_to(&path);
        assert_eq!(state.take_jump(), Some(path));
        assert!(state.take_jump().is_none(), "한 번만 쓰인다");
    }
}
