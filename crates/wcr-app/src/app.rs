//! 데스크톱 셸: 도킹 레이아웃 + 메뉴/도구 모음/상태 표시줄.
//!
//! 문서는 세 가지 방법으로 연다(APP-02):
//!
//! 1. **파일 열기…** — 앱 안의 대화상자에서 `.wz`/`.ms`를 고른다([`crate::dialog`]).
//! 2. **폴더 열기…** — 같은 대화상자의 폴더 모드(폴더 레이아웃 WZ).
//! 3. **경로 칸** — 경로를 직접 입력한다(헤드리스 테스트·파워 유저용, 이전 단계 그대로).
//!
//! 최근 문서·창 크기·패널 비율·볼륨은 [`crate::settings`]로 저장한다. 종료할 때와
//! 문서를 열 때, 최근 목록을 비울 때, 분할 바를 놓을 때 저장한다.

use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::Ui;
use egui_dock::{DockState, Node, NodeIndex};

use crate::access;
use crate::fonts;
use crate::path::NodePath;
use crate::settings::LayoutFractions;
use crate::state::AppState;
use crate::tabs::{Tab, WcrTabViewer};

/// 앱 상태를 바꾸지 않는 UI 요소(제목·설명)의 접근성 이름.
const WINDOW_TITLE: &str = "WzComparerR2 Rust";

/// `eframe` 애플리케이션.
#[derive(Debug)]
pub struct WcrApp {
    dock: DockState<Tab>,
    state: AppState,
    /// 시작할 때 한 번 적용할 창 크기(설정 복원).
    pending_window: Option<[f32; 2]>,
    /// 마지막으로 저장한 패널 비율(변경 감지용).
    saved_fractions: LayoutFractions,
}

impl WcrApp {
    /// 데모 상태로 앱을 만든다(설정 파일을 건드리지 않는다 — 테스트용).
    #[must_use]
    pub fn demo() -> Self {
        let state = AppState::demo();
        let dock = default_layout_with(state.settings.layout);
        Self {
            dock,
            pending_window: None,
            saved_fractions: state.settings.layout,
            state,
        }
    }

    /// 설정 파일을 읽어 앱을 만든다(테스트가 임시 경로를 준다).
    #[must_use]
    pub fn with_settings_path(path: &Path) -> Self {
        let settings = crate::settings::Settings::load(path);
        let state = AppState::with_settings(settings, Some(path.to_path_buf()));
        Self {
            dock: default_layout_with(state.settings.layout),
            pending_window: state.settings.window_size,
            saved_fractions: state.settings.layout,
            state,
        }
    }

    /// `eframe`이 호출하는 생성자.
    ///
    /// 시작할 때 시스템 한글 폰트를 찾아 붙이고([`fonts::install_korean`]), 설정 파일에서
    /// 최근 문서·창 크기·패널 비율·볼륨을 복원한다.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let installed = fonts::install_korean(&cc.egui_ctx);
        let mut app = Self::with_settings_path(&crate::settings::Settings::default_path());
        // 실제 출력 장치가 있으면 여기서 cpal로 바꾼다(없으면 무음 모드 유지, MAP-11).
        let audio = match app.state.enable_device_audio() {
            Some(name) => format!("오디오 {name}"),
            None => "오디오 장치 없음(무음 모드)".to_owned(),
        };
        let settings = &app.state.settings;
        let restored = format!(
            "최근 문서 {}개 · 패널 비율 {:.2}/{:.2}/{:.2} 복원",
            settings.recent.len(),
            settings.layout.left,
            settings.layout.right,
            settings.layout.bottom
        );
        app.state.status = match installed {
            Some(path) => format!("한글 폰트: {} · {restored} · {audio}", path.display()),
            None => {
                format!(
                    "한글 폰트를 찾지 못했습니다 — 글자가 네모로 보일 수 있습니다 · {restored} · {audio}"
                )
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
        self.state.compare.differences()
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

    /// 설정을 지금 저장한다(종료·레이아웃 변경·볼륨 변경).
    pub fn save_settings(&mut self) {
        self.state.settings.layout = capture_layout(&self.dock);
        self.saved_fractions = self.state.settings.layout;
        self.state.save_settings();
    }

    /// 메뉴 표시줄.
    pub fn menu_bar(&mut self, ui: &mut Ui) {
        let recent: Vec<PathBuf> = self.state.recent().to_vec();
        let mut open_recent: Option<PathBuf> = None;
        let mut clear_recent = false;

        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("파일", |ui| {
                if ui.button("파일 열기…").clicked() {
                    self.state.open_dialog(crate::dialog::DialogMode::OpenFile);
                    ui.close();
                }
                if ui.button("폴더 열기…").clicked() {
                    self.state
                        .open_dialog(crate::dialog::DialogMode::OpenFolder);
                    ui.close();
                }
                ui.separator();
                ui.menu_button(format!("최근 문서 ({})", recent.len()), |ui| {
                    if recent.is_empty() {
                        ui.weak("최근에 연 문서가 없습니다");
                    }
                    for path in &recent {
                        if ui.button(path.display().to_string()).clicked() {
                            open_recent = Some(path.clone());
                            ui.close();
                        }
                    }
                    if !recent.is_empty() {
                        ui.separator();
                        if ui.button("최근 문서 비우기").clicked() {
                            clear_recent = true;
                        }
                    }
                });
                ui.separator();
                if ui.button("다시 열기").clicked() {
                    self.reload();
                    ui.close();
                }
                ui.separator();
                if ui.button("종료").clicked() {
                    self.save_settings();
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
                let mut only_changes = self.state.only_changes;
                if ui.checkbox(&mut only_changes, "바뀐 항목만 표시").changed() {
                    self.state.set_only_changes(only_changes);
                }
            });

            ui.menu_button("도움말", |ui| {
                ui.label(WINDOW_TITLE);
                ui.label("기능 지도: docs/feature-map.md");
                ui.label("한글 폰트: 시스템 폰트 탐색(환경 변수 WCR_KOREAN_FONT)");
                ui.label("설정 파일: 최근 문서·창 크기·패널 비율·볼륨을 저장합니다");
            });
        });

        if clear_recent {
            self.state.clear_recent();
        }
        if let Some(path) = open_recent
            && let Err(error) = self.open_path(&path)
        {
            self.state.status = format!(
                "최근 문서를 열지 못했다({}): {error} — 목록에서 지울 수 있습니다",
                path.display()
            );
        }
    }

    /// 도구 모음. 경로 칸·열기·파일/폴더 대화상자·다시 열기·비교 실행.
    ///
    /// (메뉴 안에 두지 않고 별도 줄에 두는 이유: 메뉴 `Ui`는 클릭을 메뉴 전용으로 처리해
    /// 툴바 동작이 예측하기 어려워진다. 툴바는 일반 `horizontal` 레이아웃이면 충분하다.)
    pub fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("파일 열기…").clicked() {
                self.state.open_dialog(crate::dialog::DialogMode::OpenFile);
            }
            if ui.button("폴더 열기…").clicked() {
                self.state
                    .open_dialog(crate::dialog::DialogMode::OpenFolder);
            }
            ui.separator();
            ui.label("경로");
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.state.open_path_input)
                    .hint_text("String.wz · Data/Quest(폴더) · Mob_00000.ms")
                    .desired_width(240.0),
            );
            let enter_open =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let _ = access::label_a11y(response, egui::Role::TextInput, "열 파일 경로");
            if enter_open || ui.button("열기").clicked() {
                self.open_typed_path();
            }
            if ui.button("다시 열기").clicked() {
                self.reload();
            }
            ui.separator();
            if access::icon_button(ui, "\u{1F501}", "비교 실행").clicked()
                && let Err(error) = self.state.run_compare()
            {
                self.state.status = error;
            }
            if let Some(title) = self.state.title() {
                ui.weak(title);
            } else {
                ui.weak("문서 없음");
            }
        });
    }

    /// 파일/폴더 열기 대화상자 창(APP-02).
    ///
    /// 창을 그리는 일은 [`crate::dialog::show`]가 하고, 여기서는 결과(확인/취소)만 처리한다.
    pub fn dialog_ui(&mut self, ui: &mut Ui) {
        match crate::dialog::show(ui, &mut self.state.dialog) {
            crate::dialog::DialogAction::Confirm => {
                if let Err(error) = self.state.confirm_dialog() {
                    self.state.dialog.report_error(error);
                }
            }
            crate::dialog::DialogAction::Cancel => self.state.dialog.close(),
            crate::dialog::DialogAction::None => {}
        }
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

        // 텔레포트 등이 요청한 탭으로 옮긴다.
        if let Some(tab) = self.state.pending_tab.take()
            && let Some((node, index)) = self.dock.main_surface().find_tab(&tab)
        {
            let _ = self.dock.main_surface_mut().set_active_tab(node, index);
        }

        // 분할 바를 놓았을 때만 패널 비율을 저장한다(매 프레임 쓰지 않는다).
        if ui.input(|input| input.pointer.any_released()) {
            let fractions = capture_layout(&self.dock);
            if (fractions.left - self.saved_fractions.left).abs() > 0.001
                || (fractions.right - self.saved_fractions.right).abs() > 0.001
                || (fractions.bottom - self.saved_fractions.bottom).abs() > 0.001
            {
                self.state.settings.layout = fractions;
                self.saved_fractions = fractions;
                self.state.save_settings();
            }
        }
    }

    /// 상태 표시줄.
    pub fn status_bar(&mut self, ui: &mut Ui) {
        let status = self.state.status.clone();
        let differences = self.state.compare.differences().len();
        let audio = self.state.audio.status_text();
        let document = self.state.document.as_ref().map(|document| {
            (
                document.kind().label(),
                document.opened_image_count(),
                document.warnings().len(),
            )
        });
        let search = if self.state.search.is_running() {
            Some(format!(
                "검색 중 {}/{}",
                self.state.search.scanned_images, self.state.search.total_images
            ))
        } else {
            None
        };

        ui.horizontal(|ui| {
            ui.label(status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("차이 {differences}건"));
                if let Some(search) = &search {
                    ui.weak(search);
                }
                ui.weak(audio);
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

    /// 프레임 시작 처리(창 크기 복원·백그라운드 폴링·사운드 위치 진행·창 크기 기억).
    pub fn begin_frame(&mut self, ui: &mut Ui) {
        // 설정에서 복원한 창 크기는 첫 프레임에 한 번만 적용한다.
        if let Some(size) = self.pending_window.take() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                    size[0], size[1],
                )));
        }

        // 백그라운드 작업(검색·일괄 내보내기·문자열 사전)을 매 프레임 흡수한다.
        self.state.poll_search();
        self.state.poll_batch();
        self.state.charsim.poll_linker();

        if self.state.search.is_running()
            || self.state.batch.running()
            || self.state.charsim.is_linker_loading()
            || self.state.audio.state() == wcr_render::audio::PlaybackState::Playing
        {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }

        // 사운드 재생 위치는 벽시계가 아니라 프레임 시간으로 흐른다(테스트에서 제어 가능).
        let delta = ui.input(|input| input.stable_dt);
        let safe_delta = if delta.is_finite() {
            delta.clamp(0.0, 0.25)
        } else {
            0.0
        };
        self.state.tick_audio(Duration::from_secs_f32(safe_delta));

        // 창 크기도 기억한다(최소화 시 [0, 0] 덮어쓰기 방지, 저장은 종료·설정 변경 시).
        if let Some(rect) = ui.ctx().input(|input| input.viewport().inner_rect)
            && rect.width() > 0.0
            && rect.height() > 0.0
        {
            self.state.settings.window_size = Some([rect.width(), rect.height()]);
        }
    }

    /// 메뉴 + 도구 모음 + 대화상자 + 도킹 + 상태 표시줄을 한 번에 그린다(UI 테스트 진입점).
    pub fn ui_all(&mut self, ui: &mut Ui) {
        self.begin_frame(ui);

        self.menu_bar(ui);
        self.toolbar(ui);
        ui.separator();
        self.dock_ui(ui);
        self.dialog_ui(ui);
        ui.separator();
        self.status_bar(ui);
    }
}

impl eframe::App for WcrApp {
    // egui 0.37부터 `App::ui`가 뿌리 `Ui`를 받는다. 패널도 `Context`가 아니라 `Ui` 안에 그린다.
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.begin_frame(ui);
        egui::Panel::top("wcr-top").show(ui, |ui| {
            self.menu_bar(ui);
            self.toolbar(ui);
        });
        egui::Panel::bottom("wcr-status").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default().show(ui, |ui| self.dock_ui(ui));
        self.dialog_ui(ui);
    }

    fn on_exit(&mut self) {
        self.save_settings();
    }
}

/// 기본 레이아웃: 좌 WZ 트리 / 중앙 뷰어 / 우 프로퍼티 / 우하 비교.
#[must_use]
pub fn default_layout() -> DockState<Tab> {
    default_layout_with(LayoutFractions::default())
}

/// 저장된 패널 비율로 레이아웃을 만든다.
///
/// `fraction`은 **기존(먼저 있던) 노드가 차지할 비율**이다(egui_dock 규약). 그래서
/// `split_left`에는 트리가 아니라 가운데가 `left`를 받도록 넘긴다.
#[must_use]
pub fn default_layout_with(fractions: LayoutFractions) -> DockState<Tab> {
    let fractions = fractions.sanitized();
    let mut dock = DockState::new(vec![
        Tab::Viewer,
        Tab::CharaSim,
        Tab::EasyCompare,
        Tab::MapRender,
        Tab::WorldMap,
    ]);

    let surface = dock.main_surface_mut();
    let [center, _properties] =
        surface.split_right(NodeIndex::root(), fractions.right, vec![Tab::Properties]);
    // 비교 탭 옆에 검색 탭(SRCH-02)을 둔다 — 같은 아래 패널에서 결과를 보며 트리로 점프한다.
    let [_center, _compare] = surface.split_below(
        center,
        fractions.bottom,
        vec![Tab::Compare, Tab::Catalog, Tab::Batch, Tab::Search],
    );
    let [_tree, _center] = surface.split_left(NodeIndex::root(), fractions.left, vec![Tab::WzTree]);

    dock
}

/// 현재 도킹 상태에서 패널 비율을 읽는다(저장용).
///
/// 노드 저장소는 이진 힙 배열이다(`0`이 루트, 자식은 `2i+1`·`2i+2`).
/// 분할 노드의 **왼쪽(위)과 오른쪽(아래) 자식 하위 트리**를 각각 확인해 어느 분할이
/// 트리·프로퍼티·비교 영역을 나누는지 판별한다.
#[must_use]
pub fn capture_layout(dock: &DockState<Tab>) -> LayoutFractions {
    let surface = dock.main_surface();
    let nodes: Vec<&Node<Tab>> = surface.iter().collect();
    let mut fractions = LayoutFractions::default();

    for (index, node) in nodes.iter().enumerate() {
        let first = subtree_tabs(&nodes, index * 2 + 1);
        let second = subtree_tabs(&nodes, index * 2 + 2);
        match node {
            Node::Horizontal(split) => {
                if first.contains(&Tab::WzTree) && !second.contains(&Tab::WzTree) {
                    fractions.left = split.fraction;
                } else if second.contains(&Tab::Properties)
                    && !first.contains(&Tab::Properties)
                    && !first.is_empty()
                {
                    fractions.right = split.fraction;
                }
            }
            Node::Vertical(split) => {
                if second.contains(&Tab::Compare) && !first.contains(&Tab::Compare) {
                    fractions.bottom = split.fraction;
                }
            }
            Node::Empty | Node::Leaf(_) => {}
        }
    }

    fractions.sanitized()
}

/// `index` 하위 트리에 들어 있는 탭(최대 32개).
fn subtree_tabs(nodes: &[&Node<Tab>], index: usize) -> Vec<Tab> {
    let mut out = Vec::new();
    collect_tabs(nodes, index, &mut out);
    out
}

fn collect_tabs(nodes: &[&Node<Tab>], index: usize, out: &mut Vec<Tab>) {
    if out.len() >= 32 {
        return;
    }
    match nodes.get(index).copied() {
        None | Some(Node::Empty) => {}
        Some(Node::Leaf(leaf)) => out.extend_from_slice(&leaf.tabs),
        Some(Node::Horizontal(_) | Node::Vertical(_)) => {
            collect_tabs(nodes, index * 2 + 1, out);
            collect_tabs(nodes, index * 2 + 2, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{WcrApp, capture_layout, default_layout, default_layout_with};
    use crate::settings::LayoutFractions;

    #[test]
    fn default_layout_splits_into_four_panes() {
        let dock = default_layout();
        let surface = dock.main_surface();
        // 루트 + 좌/우 분할 + 가운데 세로 분할 = 4개 리프.
        assert!(surface.iter().count() >= 4);
    }

    #[test]
    fn layout_roundtrips_through_capture() {
        let fractions = LayoutFractions {
            left: 0.62,
            right: 0.66,
            bottom: 0.44,
        };
        let dock = default_layout_with(fractions);
        let captured = capture_layout(&dock);
        assert!(
            (captured.left - fractions.left).abs() < 1e-3,
            "{captured:?}"
        );
        assert!(
            (captured.right - fractions.right).abs() < 1e-3,
            "{captured:?}"
        );
        assert!(
            (captured.bottom - fractions.bottom).abs() < 1e-3,
            "{captured:?}"
        );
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

    #[test]
    fn begin_frame_preserves_window_size_when_viewport_is_zero() {
        let mut app = WcrApp::demo();
        app.pending_window = None;
        app.state.settings.window_size = Some([1024.0, 768.0]);

        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                inner_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::ZERO,
                )),
                ..egui::ViewportInfo::default()
            },
        );
        let mut output = ctx.run_ui(raw, |ui| {
            app.begin_frame(ui);
        });
        output.textures_delta.clear();
        assert_eq!(app.state.settings.window_size, Some([1024.0, 768.0]));
    }
}
