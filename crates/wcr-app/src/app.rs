//! 데스크톱 셸: 도킹 레이아웃 + 메뉴/도구 모음/상태 표시줄.
//!
//! 문서는 **경로 칸**으로 연다(네이티브 파일 대화상자는 아직 의존성을 늘리지 않으려고 붙이지
//! 않았다 — 다음 단계 후보). 디렉터리를 넣으면 폴더 레이아웃(`loadWzAsFolder`), `.ms`면 MS
//! 컨테이너, 그 밖이면 단일 WZ로 연다.

use std::path::{Path, PathBuf};

use egui::Ui;
use egui_dock::{DockState, NodeIndex};

use crate::access;
use crate::fonts;
use crate::path::NodePath;
use crate::state::AppState;
use crate::tabs::{Tab, WcrTabViewer};

/// `eframe` 애플리케이션.
#[derive(Debug)]
pub struct WcrApp {
    dock: DockState<Tab>,
    state: AppState,
}

impl WcrApp {
    /// 데모 상태로 앱을 만든다.
    #[must_use]
    pub fn demo() -> Self {
        Self {
            dock: default_layout(),
            state: AppState::demo(),
        }
    }

    /// `eframe`이 호출하는 생성자.
    ///
    /// 시작할 때 시스템 한글 폰트를 찾아 붙인다([`fonts::install_korean`]). 못 찾으면 상태 줄에
    /// 그 사실만 남기고 계속 뜬다.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let installed = fonts::install_korean(&cc.egui_ctx);
        let mut app = Self::demo();
        app.state.status = match installed {
            Some(path) => format!("한글 폰트: {}", path.display()),
            None => {
                "한글 폰트를 찾지 못했습니다 — 시스템에 한글 폰트가 없으면 글자가 네모로 보입니다"
                    .to_owned()
            }
        };
        app
    }

    /// 화면 상태(테스트에서 검사).
    #[must_use]
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// 화면 상태(테스트에서 조작).
    pub fn state_mut(&mut self) -> &mut AppState {
        &mut self.state
    }

    /// 상태 표시줄 문구(테스트 편의 접근자).
    #[must_use]
    pub fn status(&self) -> &str {
        &self.state.status
    }

    /// 마지막 비교 결과(테스트 편의 접근자).
    #[must_use]
    pub fn differences(&self) -> &[wcr_core::Difference] {
        &self.state.differences
    }

    /// 선택된 노드 경로(테스트 편의 접근자).
    #[must_use]
    pub fn selected(&self) -> Option<&NodePath> {
        self.state.selected.as_ref()
    }

    /// 선택된 노드의 사람이 읽는 경로.
    #[must_use]
    pub fn selected_path(&self) -> Option<String> {
        self.state
            .selected
            .as_ref()
            .map(crate::path::NodePath::display)
    }

    /// 도킹 상태(테스트에서 레이아웃 검사).
    #[must_use]
    pub fn dock(&self) -> &DockState<Tab> {
        &self.dock
    }

    /// 문서를 연다(실패는 상태 줄에 남긴다).
    ///
    /// # Errors
    ///
    /// [`AppState::open_path`]와 같은 메시지.
    pub fn open_path(&mut self, path: &Path) -> Result<(), String> {
        let result = self.state.open_path(path);
        if let Err(error) = &result {
            self.state.status = format!("열기 실패: {error}");
        }
        result
    }

    /// 경로 칸의 값을 문서로 연다.
    pub fn open_typed_path(&mut self) {
        let input = self.state.open_path_input.trim().to_owned();
        if input.is_empty() {
            self.state.status =
                "경로 칸이 비어 있습니다 — .wz·.ms 파일이나 폴더 경로를 넣으세요.".to_owned();
            return;
        }
        if let Err(error) = self.open_path(&PathBuf::from(input)) {
            self.state.status = format!("열기 실패: {error}");
        }
    }

    /// 열려 있는 문서를 같은 경로에서 다시 연다.
    pub fn reload(&mut self) {
        let Some(path) = self
            .state
            .document()
            .map(|document| document.path().to_path_buf())
        else {
            self.state.status = "다시 열 문서가 없습니다".to_owned();
            return;
        };
        if let Err(error) = self.state.open_path(&path) {
            self.state.status = format!("다시 열기 실패: {error}");
        }
    }

    /// 메뉴 표시줄.
    pub fn menu_bar(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("파일", |ui| {
                if ui.button("경로로 열기…").clicked() {
                    self.state.status =
                        "경로 칸에 .wz·.ms 파일이나 폴더 경로를 넣고 '열기'를 누르세요.".to_owned();
                    ui.close();
                }
                if ui.button("다시 열기").clicked() {
                    self.reload();
                    ui.close();
                }
                ui.separator();
                if ui.button("종료").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("트리", |ui| {
                if ui.button("모두 펼치기").clicked() {
                    self.state.expand_all();
                    ui.close();
                }
                if ui.button("모두 접기").clicked() {
                    self.state.collapse_all();
                    ui.close();
                }
            });

            ui.menu_button("보기", |ui| {
                ui.checkbox(&mut self.state.only_changes, "바뀐 항목만 표시");
            });

            ui.menu_button("도움말", |ui| {
                ui.label("WzComparerR2 Rust 포팅");
                ui.label("기능 지도: docs/feature-map.md");
                ui.label("한글 폰트: 시스템 폰트 탐색(환경 변수 WCR_KOREAN_FONT)");
            });
        });
    }

    /// 도구 모음. 경로 칸·열기·다시 열기·비교 실행.
    ///
    /// (메뉴 안에 두지 않고 별도 줄에 두는 이유: 메뉴 `Ui`는 클릭을 메뉴 전용으로 처리해
    /// 툴바 동작이 예측하기 어려워진다. 툴바는 일반 `horizontal` 레이아웃이면 충분하다.)
    pub fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("경로");
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.state.open_path_input)
                    .hint_text("String.wz · Data/Quest(폴더) · Mob_00000.ms")
                    .desired_width(280.0),
            );
            let _ = access::label_a11y(response, egui::Role::TextInput, "열 파일 경로");
            if ui.button("열기").clicked() {
                self.open_typed_path();
            }
            if ui.button("다시 열기").clicked() {
                self.reload();
            }
            ui.separator();
            if access::icon_button(ui, "\u{1F501}", "비교 실행").clicked() {
                self.state.recompute_diff();
            }
            if let Some(title) = self.state.title() {
                ui.weak(title);
            } else {
                ui.weak("문서 없음");
            }
        });
    }

    /// 도킹 영역.
    pub fn dock_ui(&mut self, ui: &mut Ui) {
        egui_dock::DockArea::new(&mut self.dock)
            .show_close_buttons(false)
            .show_add_buttons(false)
            .show_inside(
                ui,
                &mut WcrTabViewer {
                    state: &mut self.state,
                },
            );
    }

    /// 상태 표시줄.
    pub fn status_bar(&mut self, ui: &mut Ui) {
        let status = self.state.status.clone();
        let differences = self.state.differences.len();
        let document = self.state.document.as_ref().map(|document| {
            (
                document.kind().label(),
                document.opened_image_count(),
                document.warnings().len(),
            )
        });

        ui.horizontal(|ui| {
            ui.label(status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("차이 {differences}건"));
                if let Some((kind, images, warnings)) = document {
                    if warnings > 0 {
                        ui.colored_label(
                            egui::Color32::from_rgb(200, 170, 60),
                            format!("경고 {warnings}건"),
                        );
                    }
                    ui.weak(format!("{kind} · 이미지 {images}개 열림"));
                }
            });
        });
    }

    /// 메뉴 + 도구 모음 + 도킹 + 상태 표시줄을 한 번에 그린다(UI 테스트 진입점).
    pub fn ui_all(&mut self, ui: &mut Ui) {
        self.menu_bar(ui);
        self.toolbar(ui);
        ui.separator();
        self.dock_ui(ui);
        ui.separator();
        self.status_bar(ui);
    }
}

impl eframe::App for WcrApp {
    // egui 0.37부터 `App::ui`가 뿌리 `Ui`를 받는다. 패널도 `Context`가 아니라 `Ui` 안에 그린다.
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("wcr-top").show(ui, |ui| {
            self.menu_bar(ui);
            self.toolbar(ui);
        });
        egui::Panel::bottom("wcr-status").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default().show(ui, |ui| self.dock_ui(ui));
    }
}

/// 기본 레이아웃: 좌 WZ 트리 / 중앙 뷰어 / 우 프로퍼티 / 우하 비교.
///
/// `fraction`은 **기존(먼저 있던) 노드가 차지할 비율**이다. 그래서 `split_left`에는
/// 트리가 아니라 가운데가 0.78을 받도록 넘긴다.
#[must_use]
pub fn default_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Viewer]);

    let surface = dock.main_surface_mut();
    let [center, _properties] = surface.split_right(NodeIndex::root(), 0.72, vec![Tab::Properties]);
    let [_center, _compare] = surface.split_below(center, 0.70, vec![Tab::Compare]);
    let [_tree, _center] = surface.split_left(NodeIndex::root(), 0.78, vec![Tab::WzTree]);

    dock
}

#[cfg(test)]
mod tests {
    use super::{WcrApp, default_layout};

    #[test]
    fn default_layout_splits_into_four_panes() {
        let dock = default_layout();
        let surface = dock.main_surface();
        // 루트 + 좌/우 분할 + 가운데 세로 분할 = 4개 리프.
        assert!(surface.iter().count() >= 4);
    }

    #[test]
    fn demo_app_starts_without_document() {
        let mut app = WcrApp::demo();
        assert!(app.state().document.is_none());
        assert!(app.selected().is_none());

        app.open_typed_path();
        assert!(app.status().contains("경로 칸이 비어"));
    }

    #[test]
    fn opening_a_missing_path_keeps_status_message() {
        let mut app = WcrApp::demo();
        let error = app
            .open_path(std::path::Path::new("/no/such/String.wz"))
            .expect_err("없는 파일");
        assert!(error.contains("열지 못했다") || error.contains("없"));
        assert!(app.status().starts_with("열기 실패"));
    }
}
