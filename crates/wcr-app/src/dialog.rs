//! 파일·폴더 열기 대화상자 (APP-02).
//!
//! # 왜 운영체제 대화상자가 아니라 앱 안의 대화상자인가
//!
//! 원본은 WinForms `OpenFileDialog`/`FolderBrowserDialog`를 쓴다. Rust에서 같은 것을 하려면
//! `rfd`가 필요하고, Linux에서는 GTK3(시스템 라이브러리 + `pkg-config`)나
//! `xdg-desktop-portal`(실행 중인 D-Bus 세션)을 요구한다. CI(`ubuntu-latest`)에는 GTK3가 없고
//! 헤드리스 세션에는 포털이 없다. 무엇보다 `egui_kittest`로 **클릭 경로를 검증할 수 없다**.
//!
//! 그래서 폴더 목록을 직접 보여 주는 대화상자를 앱 안에 둔다(ADR 0008). 얻는 것:
//!
//! * 의존성 0, 세 OS에서 같은 코드.
//! * 키보드 없이 `egui_kittest`가 폴더를 열고 파일을 골라 여는 흐름을 그대로 검증.
//! * 기존 "경로 직접 입력" 칸은 그대로 남는다(헤드리스 테스트·파워 유저용).
//!
//! 필터는 `.wz`/`.ms`(대소문자 무시)이고, 폴더 모드에서는 디렉터리만 보여 준다.
//! "모든 파일 보기"를 켜면 나머지 파일도 보인다(폴더 레이아웃 밖의 파일을 열 때).

use std::path::{Path, PathBuf};

use egui::Ui;

use crate::access;

/// 대화상자가 무엇을 고르는지.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogMode {
    /// `.wz`/`.ms` 파일 열기.
    OpenFile,
    /// 클라이언트 폴더(폴더 레이아웃 WZ) 열기.
    OpenFolder,
}

impl DialogMode {
    /// 창 제목.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::OpenFile => "WZ·MS 파일 열기",
            Self::OpenFolder => "클라이언트 폴더 열기",
        }
    }

    /// 확인 버튼 이름(도구 모음의 "열기"와 겹치지 않게 다르게 둔다).
    #[must_use]
    pub const fn confirm_label(self) -> &'static str {
        match self {
            Self::OpenFile => "이 파일 열기",
            Self::OpenFolder => "이 폴더 열기",
        }
    }

    /// 파일을 보여 주는 모드인가.
    #[must_use]
    pub const fn shows_files(self) -> bool {
        matches!(self, Self::OpenFile)
    }
}

/// 목록의 한 줄.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// 파일/폴더 이름.
    pub name: String,
    /// 절대(또는 입력 그대로) 경로.
    pub path: PathBuf,
    /// 디렉터리인가.
    pub is_dir: bool,
}

/// 앱 안의 파일/폴더 대화상자 상태.
///
/// UI는 [`FileDialog`]를 읽어 목록을 그리고, 클릭 결과를 여기에 돌려준다. 상태와 화면이
/// 분리되어 있어 `egui_kittest` 없이도 단위 테스트할 수 있다.
#[derive(Debug)]
pub struct FileDialog {
    open: bool,
    mode: DialogMode,
    dir: PathBuf,
    entries: Vec<FileEntry>,
    selected: Option<usize>,
    typed_path: String,
    show_all: bool,
    error: Option<String>,
    /// 매 프레임 `stat()` 호출을 피하기 위한 확인 경로 캐시.
    cached_confirm_key: Option<(DialogMode, PathBuf, Option<usize>, String)>,
    cached_confirm_target: Option<PathBuf>,
}

impl Default for FileDialog {
    fn default() -> Self {
        Self::new()
    }
}

impl FileDialog {
    /// 닫힌 대화상자(현재 폴더에서 시작).
    #[must_use]
    pub fn new() -> Self {
        let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            open: false,
            mode: DialogMode::OpenFile,
            dir,
            entries: Vec::new(),
            selected: None,
            typed_path: String::new(),
            show_all: false,
            error: None,
            cached_confirm_key: None,
            cached_confirm_target: None,
        }
    }

    /// 대화상자를 열고 `start`(파일이면 그 부모)를 보여 준다.
    ///
    /// `start`가 없거나 폴더가 아니면 현재 폴더를 쓴다(대화상자가 열리지 않는 일은 없다).
    pub fn open(&mut self, mode: DialogMode, start: &Path) {
        let dir = if start.is_dir() {
            start.to_path_buf()
        } else if start.is_file() {
            match start.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
                Some(_) => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
                None => self.dir.clone(),
            }
        } else {
            self.dir.clone()
        };
        self.open = true;
        self.mode = mode;
        self.dir = dir;
        self.selected = None;
        self.show_all = false;
        self.cached_confirm_key = None;
        self.cached_confirm_target = None;
        self.refresh();
    }

    /// 닫는다.
    pub fn close(&mut self) {
        self.open = false;
        self.selected = None;
        self.error = None;
        self.cached_confirm_key = None;
        self.cached_confirm_target = None;
    }

    /// 열려 있는가.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 무엇을 고르는 모드인가.
    #[must_use]
    pub fn mode(&self) -> DialogMode {
        self.mode
    }

    /// 지금 보고 있는 폴더.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// 목록(폴더 먼저, 이름순).
    #[must_use]
    pub fn entries(&self) -> &[FileEntry] {
        &self.entries
    }

    /// 선택된 줄.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// 목록을 읽지 못한 이유(있으면 목록은 비어 있다).
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// "모든 파일 보기" 상태(UI 체크박스가 직접 만진다).
    pub fn show_all_files(&mut self) -> &mut bool {
        &mut self.show_all
    }

    /// 직접 입력한 경로(UI 텍스트 상자).
    pub fn typed_path(&mut self) -> &mut String {
        &mut self.typed_path
    }

    /// 오류 문구를 남긴다(선택한 경로를 열지 못했을 때 등).
    pub fn report_error(&mut self, message: impl Into<String>) {
        self.error = Some(message.into());
    }

    /// 줄 하나를 고른다.
    pub fn select(&mut self, index: usize) {
        if index < self.entries.len() {
            self.selected = Some(index);
            self.cached_confirm_key = None;
        }
    }

    /// 상위 폴더로 이동한다(루트에서는 아무 일도 하지 않는다).
    pub fn go_up(&mut self) {
        let Some(parent) = self.dir.parent() else {
            return;
        };
        if parent.as_os_str().is_empty() || parent == self.dir {
            return;
        }
        self.dir = parent.to_path_buf();
        self.selected = None;
        self.refresh();
    }

    /// 목록을 다시 읽는다.
    ///
    /// 읽기에 실패하면 목록을 비우고 [`FileDialog::error`]에 이유를 남긴다(패닉 없음).
    pub fn refresh(&mut self) {
        self.typed_path = self.dir.display().to_string();
        self.cached_confirm_key = None;
        match list_dir(&self.dir, self.mode, self.show_all) {
            Ok(entries) => {
                self.entries = entries;
                self.error = None;
            }
            Err(message) => {
                self.entries.clear();
                self.selected = None;
                self.error = Some(message);
            }
        }
    }

    /// 줄을 "연다": 폴더면 들어가고(`None`), 파일이면 확정할 경로를 돌려준다.
    pub fn enter(&mut self, index: usize) -> Option<PathBuf> {
        let entry = self.entries.get(index)?.clone();
        if entry.is_dir {
            self.dir = entry.path;
            self.selected = None;
            self.refresh();
            return None;
        }
        self.selected = Some(index);
        self.cached_confirm_key = None;
        Some(entry.path)
    }

    /// 확인 버튼이 고른 경로.
    ///
    /// * 폴더 모드: 직접 입력한 경로가 폴더면 그 폴더, 아니면 지금 폴더.
    /// * 파일 모드: 직접 입력한 경로가 파일이면 그 경로, 아니면 선택한 파일.
    ///   선택한 줄이 폴더면 `None`(먼저 들어가야 한다).
    #[must_use]
    pub fn confirm(&self) -> Option<PathBuf> {
        let typed = self.typed_path.trim();
        match self.mode {
            DialogMode::OpenFolder => {
                if !typed.is_empty() {
                    let path = PathBuf::from(typed);
                    if path != self.dir && path.is_dir() {
                        return Some(path);
                    }
                }
                if let Some(entry) = self.selected.and_then(|index| self.entries.get(index))
                    && entry.is_dir
                {
                    return Some(entry.path.clone());
                }
                Some(self.dir.clone())
            }
            DialogMode::OpenFile => {
                if !typed.is_empty() {
                    let path = PathBuf::from(typed);
                    if path != self.dir && path.is_file() {
                        return Some(path);
                    }
                }
                let entry = self.entries.get(self.selected?)?;
                if entry.is_dir {
                    return None;
                }
                Some(entry.path.clone())
            }
        }
    }

    /// UI 표시용 캐시 확인(`typed_path`·폴더·선택이 바뀔 때만 파일시스템을 본다).
    fn confirm_cached(&mut self) -> Option<PathBuf> {
        let key = (
            self.mode,
            self.dir.clone(),
            self.selected,
            self.typed_path.clone(),
        );
        if self.cached_confirm_key.as_ref() != Some(&key) {
            self.cached_confirm_target = self.confirm();
            self.cached_confirm_key = Some(key);
        }
        self.cached_confirm_target.clone()
    }
}

/// 대화상자에서 사용자가 누른 것.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAction {
    /// 아직 아무 것도 누르지 않았다.
    None,
    /// 확인(선택한 파일/폴더를 열어 달라).
    Confirm,
    /// 취소 또는 창 닫기.
    Cancel,
}

enum EntryRowAction {
    EnterDir(usize),
    SelectFile(usize),
    ConfirmFile(usize),
}

/// 대화상자 창을 그린다. 누른 결과만 돌려주고, 실제 열기는 호출자(`AppState`)가 한다.
///
/// 목록 클릭: 폴더 → 들어가기, 파일 → 선택(더블클릭은 확인).
pub fn show(ui: &mut Ui, dialog: &mut FileDialog) -> DialogAction {
    if !dialog.is_open() {
        return DialogAction::None;
    }
    let title = dialog.mode.title();
    let shows_files = dialog.mode.shows_files();
    let mut open = true;
    let mut action = DialogAction::None;

    egui::Window::new(title)
        .id(egui::Id::unique("wcr-file-dialog"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([560.0, 420.0])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("상위 폴더").clicked() {
                    dialog.go_up();
                }
                if ui.button("새로 고침").clicked() {
                    dialog.refresh();
                }
                ui.weak(dialog.dir.display().to_string());
            });

            let width = ui.available_width();
            let response = ui.add(
                egui::TextEdit::singleline(&mut dialog.typed_path)
                    .hint_text("경로를 직접 입력해도 됩니다")
                    .desired_width(width),
            );
            let typed_enter =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let _ = access::label_a11y(response, egui::Role::TextInput, "대화상자 경로");
            if typed_enter {
                let typed = dialog.typed_path.trim().to_owned();
                if !typed.is_empty() {
                    let path = PathBuf::from(&typed);
                    if path.is_dir() {
                        dialog.dir = path;
                        dialog.selected = None;
                        dialog.refresh();
                        if dialog.mode == DialogMode::OpenFolder {
                            action = DialogAction::Confirm;
                        }
                    } else if dialog.mode == DialogMode::OpenFile && path.is_file() {
                        action = DialogAction::Confirm;
                    }
                }
            }

            if shows_files
                && ui
                    .checkbox(&mut dialog.show_all, "모든 파일 보기")
                    .changed()
            {
                dialog.refresh();
            }
            if let Some(error) = dialog.error.as_deref() {
                ui.colored_label(egui::Color32::RED, error);
            }
            ui.separator();

            let mut row_action: Option<EntryRowAction> = None;
            let selected = dialog.selected;
            egui::ScrollArea::vertical()
                .id_salt("wcr-file-dialog-list")
                .max_height(240.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if dialog.entries.is_empty() {
                        ui.weak("표시할 항목이 없습니다");
                    }
                    for (index, entry) in dialog.entries.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let response =
                                ui.selectable_label(selected == Some(index), &entry.name);
                            if response.clicked() {
                                if entry.is_dir {
                                    row_action = Some(EntryRowAction::EnterDir(index));
                                } else {
                                    row_action = Some(EntryRowAction::SelectFile(index));
                                }
                            }
                            if response.double_clicked() && !entry.is_dir {
                                row_action = Some(EntryRowAction::ConfirmFile(index));
                            }
                            if entry.is_dir {
                                ui.weak("[폴더]");
                            }
                        });
                    }
                });

            match row_action {
                Some(EntryRowAction::EnterDir(index)) => {
                    dialog.enter(index);
                }
                Some(EntryRowAction::SelectFile(index)) => {
                    dialog.select(index);
                }
                Some(EntryRowAction::ConfirmFile(index)) => {
                    dialog.select(index);
                    action = DialogAction::Confirm;
                }
                None => {}
            }

            ui.separator();
            let preview_confirm = dialog.confirm_cached();
            ui.horizontal(|ui| {
                if ui.button(dialog.mode.confirm_label()).clicked() {
                    action = DialogAction::Confirm;
                }
                if ui.button("취소").clicked() {
                    action = DialogAction::Cancel;
                }
                if let Some(path) = preview_confirm {
                    ui.weak(format!("선택: {}", path.display()));
                }
            });
        });

    if !open {
        return DialogAction::Cancel;
    }
    action
}

/// 폴더를 읽어 목록을 만든다(폴더 먼저, 이름 대소문자 무시 순).
fn list_dir(dir: &Path, mode: DialogMode, show_all: bool) -> Result<Vec<FileEntry>, String> {
    let reader = std::fs::read_dir(dir)
        .map_err(|error| format!("폴더를 읽지 못했다({}): {error}", dir.display()))?;

    let mut entries = Vec::new();
    for item in reader {
        let Ok(item) = item else {
            continue;
        };
        let path = item.path();
        let Ok(file_type) = item.file_type() else {
            continue;
        };
        let is_dir = file_type.is_dir()
            || (file_type.is_symlink() && std::fs::metadata(&path).is_ok_and(|meta| meta.is_dir()));
        let name = item.file_name().to_string_lossy().into_owned();
        if name.is_empty() {
            continue;
        }
        if !is_dir {
            if !mode.shows_files() {
                continue;
            }
            if !show_all && !is_wz_or_ms(&path) {
                continue;
            }
        }
        entries.push(FileEntry { name, path, is_dir });
    }

    entries.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    Ok(entries)
}

/// `.wz`/`.ms`(대소문자 무시).
fn is_wz_or_ms(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("wz") || extension.eq_ignore_ascii_case("ms")
        })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{DialogMode, FileDialog};

    /// 임시 폴더에 트리를 만든다.
    fn tree(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        // 시각만으로는 병렬 테스트가 같은 폴더를 받아 서로의 픽스처를 지울 수 있다(맥 해상도 ~1µs).
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "wcr-dialog-{tag}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("Data")).expect("하위 폴더");
        std::fs::write(root.join("String.wz"), b"wz").expect("wz");
        std::fs::write(root.join("MOB_00000.MS"), b"ms").expect("ms");
        std::fs::write(root.join("notes.txt"), b"txt").expect("txt");
        std::fs::write(root.join("Data").join("Quest.ini"), b"ini").expect("ini");
        root
    }

    #[test]
    fn file_mode_lists_dirs_and_wz_ms_only() {
        let root = tree("list");
        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFile, &root);

        let names: Vec<&str> = dialog
            .entries()
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, vec!["Data", "MOB_00000.MS", "String.wz"]);
        assert!(dialog.error().is_none());
        assert_eq!(dialog.dir(), root);

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn show_all_files_reveals_everything() {
        let root = tree("all");
        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFile, &root);
        *dialog.show_all_files() = true;
        dialog.refresh();
        let count = dialog.entries().len();
        assert_eq!(count, 4, "폴더 + 모든 파일 3개");

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn folder_mode_lists_only_directories() {
        let root = tree("folder");
        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFolder, &root);
        assert_eq!(dialog.entries().len(), 1);
        assert!(dialog.entries()[0].is_dir);
        assert_eq!(dialog.confirm(), Some(root.clone()));

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn entering_folders_and_going_up() {
        let root = tree("walk");
        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFile, &root);

        let index = dialog
            .entries()
            .iter()
            .position(|entry| entry.name == "Data")
            .expect("Data");
        assert_eq!(dialog.enter(index), None, "폴더에 들어간다");
        assert_eq!(dialog.dir(), root.join("Data"));
        assert_eq!(dialog.entries().len(), 0, "기본 필터는 .ini를 숨긴다");

        dialog.go_up();
        assert_eq!(dialog.dir(), root);
        assert!(!dialog.entries().is_empty());

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn selecting_a_file_returns_its_path() {
        let root = tree("pick");
        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFile, &root);

        let index = dialog
            .entries()
            .iter()
            .position(|entry| entry.name == "String.wz")
            .expect("String.wz");
        assert_eq!(dialog.enter(index), Some(root.join("String.wz")));
        assert_eq!(dialog.selected(), Some(index));
        assert_eq!(dialog.confirm(), Some(root.join("String.wz")));

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn typed_path_wins_when_it_points_to_a_file() {
        let root = tree("typed");
        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFile, &root);
        *dialog.typed_path() = root.join("notes.txt").display().to_string();
        assert_eq!(dialog.confirm(), Some(root.join("notes.txt")));

        // 없는 경로는 무시하고 선택을 따른다(선택이 없으면 None).
        *dialog.typed_path() = root.join("missing.wz").display().to_string();
        assert_eq!(dialog.confirm(), None);

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn opening_from_a_file_starts_in_its_folder() {
        let root = tree("fromfile");
        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFile, &root.join("String.wz"));
        assert_eq!(dialog.dir(), root);
        assert!(dialog.is_open());

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn unreadable_folder_reports_error_without_panicking() {
        let root = tree("missing");
        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFile, &root);
        // 폴더를 지우고 다시 읽는다.
        std::fs::remove_dir_all(&root).ok();
        dialog.refresh();
        assert!(dialog.entries().is_empty());
        assert!(
            dialog
                .error()
                .is_some_and(|message| message.contains("읽지 못했다"))
        );
        assert_eq!(dialog.confirm(), None, "선택이 없으면 확정하지 않는다");
        dialog.close();
        assert!(!dialog.is_open());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_directory_is_listed_as_directory() {
        let root = tree("symlink-dir");
        let real = root.join("real_dir");
        std::fs::create_dir_all(&real).expect("실제 폴더");
        let link = root.join("link_dir");
        std::os::unix::fs::symlink(&real, &link).expect("심볼릭 링크");

        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFolder, &root);
        assert!(
            dialog
                .entries()
                .iter()
                .any(|entry| entry.name == "link_dir" && entry.is_dir),
            "심볼릭 링크 디렉터리가 목록에 없다: {:?}",
            dialog.entries()
        );

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn folder_mode_confirm_honors_typed_path() {
        let root = tree("folder-typed");
        let a = root.join("a");
        let b = root.join("b");
        std::fs::create_dir_all(&a).expect("a");
        std::fs::create_dir_all(&b).expect("b");

        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFolder, &a);
        *dialog.typed_path() = b.display().to_string();
        assert_eq!(dialog.confirm(), Some(b));

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn single_component_relative_path_uses_non_empty_dir() {
        let mut dialog = FileDialog::new();
        dialog.open(DialogMode::OpenFile, std::path::Path::new("Cargo.toml"));
        assert!(!dialog.dir().as_os_str().is_empty());
        assert!(dialog.dir().is_dir());
    }
}
