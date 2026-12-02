//! 데스크톱 셸: 도킹 레이아웃 + 메뉴/상태 표시줄.

use egui::Ui;
use egui_dock::{DockState, NodeIndex};

use crate::access;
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
    /// 지금은 폰트·설정·세션 복원을 하지 않는다(APP-02/APP-05에서 붙인다).
    #[must_use]
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self::demo()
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
    pub fn selected(&self) -> Option<&str> {
        self.state.selected.as_deref()
    }

    /// 도킹 상태(테스트에서 레이아웃 검사).
    #[must_use]
    pub fn dock(&self) -> &DockState<Tab> {
        &self.dock
    }

    /// 메뉴 표시줄.
    pub fn menu_bar(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("파일", |ui| {
                if ui.button("WZ 열기…").clicked() {
                    self.state.status =
                        "WZ 열기: WZ-01이 붙으면 파일 대화상자를 연결한다".to_owned();
                    ui.close();
                }
                if ui.button("종료").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("보기", |ui| {
                ui.checkbox(&mut self.state.only_changes, "바뀐 항목만 표시");
            });

            ui.menu_button("도움말", |ui| {
                ui.label("WzComparerR2 Rust 포팅 스타터");
                ui.label("기능 지도: docs/feature-map.md");
            });
        });
    }

    /// 도구 모음. 아이콘만 보이는 버튼의 접근성 이름을 강제하는 자리다.
    ///
    /// (메뉴 안에 두지 않고 별도 줄에 두는 이유: 메뉴 `Ui`는 클릭을 메뉴 전용으로 처리해
    /// 툴바 동작이 예측하기 어려워진다. 툴바는 일반 `horizontal` 레이아웃이면 충분하다.)
    pub fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if access::icon_button(ui, "\u{1F4C2}", "폴더 열기").clicked() {
                self.state.status = "WZ 열기: WZ-01이 붙으면 파일 대화상자를 연결한다".to_owned();
            }
            if access::icon_button(ui, "\u{1F501}", "비교 실행").clicked() {
                self.state.recompute_diff();
            }
            ui.separator();
            ui.label("WZ 파일을 열거나 비교를 실행하세요.");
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
        let count = self.state.differences.len();

        ui.horizontal(|ui| {
            ui.label(status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("차이 {count}건"));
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
    fn demo_app_starts_ready() {
        let mut app = WcrApp::demo();
        assert!(app.state().selected.is_none());
        app.state_mut().select("String.wz/Mob.img/100100");
        assert!(app.state().selected.is_some());
    }
}
