//! 툴팁 PNG 대량 내보내기 (EXP-04/EXP-05) — 백그라운드 워커.
//!
//! 원본 `EasyComparer`는 `String` 비교가 끝나면 모아 둔 ID의 툴팁 PNG를 폴더별로 저장한다
//! (`SaveSkillTooltip`, `SaveGearTooltip` …). 여기서는 **문서 하나**(또는 그 안의 폴더)를 골라
//! `.img`마다 카드를 만들어 PNG로 저장한다. UI 스레드에서 하면 이미지 수천 개에서 창이 멈추므로
//! 검색(SRCH-02)과 같은 방식으로 **자기 문서를 여는 스레드**가 일한다:
//!
//! * 진행률 — `processed / total`(AtomicUsize, 총계는 이미지 수).
//! * 취소 — `AtomicBool`(이미지 하나를 마칠 때마다 확인).
//! * 오류 — 카드 생성·파일 쓰기 실패의 `이름: 이유` 목록(최대 [`MAX_ERRORS`]개, 나머지는 건수만).
//! * 건너뜀 — 모델이 없는 이미지(`ItemOption.img`, `_Canvas` …)는 오류가 아니다.
//!
//! 크레이트 경계: 파일 저장·스레드는 `wcr-app`(AGENTS §1), 카드는 `wcr-core`, 픽셀은 `wcr-render`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use wcr_core::chara::tooltip::TooltipCard;
use wcr_core::string_linker::StringLinker;
use wcr_render::tooltip::{FrameStyle, PaintOptions, paint_card};
use wcr_wz::{WzNode, WzValue};

use crate::charsim::build::build as build_tooltip;
use crate::charsim::{
    CharaSimKind, CharaSimState, detect_area, load_string_wz, resolve_model_root,
};
use crate::document::{Document, ImageBudget};
use crate::path::NodePath;

/// 워커가 들고 있는 이미지 캐시(작게 — 한 장씩 처리한다).
const WORKER_BUDGET: ImageBudget = ImageBudget {
    max_images: 2,
    max_bytes: 32 * 1024 * 1024,
};
/// 오류 목록 상한(나머지는 건수만 남긴다).
pub const MAX_ERRORS: usize = 50;
/// 저장 파일 이름에 쓸 수 없는 문자.
const UNSAFE: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// 내보낼 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BatchFilter {
    /// 문서에서 알아서 고른다(모든 종류).
    #[default]
    All,
    /// 장비.
    Gear,
    /// 아이템.
    Item,
    /// 스킬.
    Skill,
    /// 몹.
    Mob,
    /// NPC.
    Npc,
}

impl BatchFilter {
    /// 화면 표시 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "전체",
            Self::Gear => "장비",
            Self::Item => "아이템",
            Self::Skill => "스킬",
            Self::Mob => "몹",
            Self::Npc => "NPC",
        }
    }

    /// 이 종류를 내보내는가.
    #[must_use]
    pub const fn matches(self, kind: CharaSimKind) -> bool {
        match self {
            Self::All => true,
            Self::Gear => matches!(kind, CharaSimKind::Gear),
            Self::Item => matches!(kind, CharaSimKind::Item),
            Self::Skill => matches!(kind, CharaSimKind::Skill),
            Self::Mob => matches!(kind, CharaSimKind::Mob),
            Self::Npc => matches!(kind, CharaSimKind::Npc),
        }
    }
}

/// 내보내기 요청.
#[derive(Debug, Clone)]
pub struct BatchRequest {
    /// 열 문서(`.wz`·`.ms`·폴더).
    pub document: PathBuf,
    /// 문서 안에서 좁힐 폴더(이름 경로 접두, 빈 문자열이면 전체).
    pub folder: String,
    /// 종류.
    pub filter: BatchFilter,
    /// 저장 폴더.
    pub output: PathBuf,
    /// 카드 수 상한(넘으면 멈춘다).
    pub max_items: usize,
}

/// 진행 상황(워커가 쓰고 UI가 읽는다).
#[derive(Debug)]
pub struct BatchProgress {
    processed: AtomicUsize,
    total: AtomicUsize,
    written: AtomicUsize,
    errors: AtomicUsize,
}

impl BatchProgress {
    fn new() -> Self {
        Self {
            processed: AtomicUsize::new(0),
            total: AtomicUsize::new(0),
            written: AtomicUsize::new(0),
            errors: AtomicUsize::new(0),
        }
    }

    /// `(처리, 전체, 저장, 오류)`.
    #[must_use]
    pub fn snapshot(&self) -> (usize, usize, usize, usize) {
        (
            self.processed.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
            self.written.load(Ordering::Relaxed),
            self.errors.load(Ordering::Relaxed),
        )
    }

    /// 진행률(0.0~1.0). 전체를 모르면 0.
    #[must_use]
    pub fn fraction(&self) -> f32 {
        let (processed, total, _, _) = self.snapshot();
        if total == 0 {
            return 0.0;
        }
        (processed as f32 / total as f32).clamp(0.0, 1.0)
    }
}

/// 워커 → UI 메시지.
#[derive(Debug)]
pub struct BatchDone {
    /// 걸린 시간(ms).
    pub elapsed_ms: u128,
    /// 저장한 카드 수.
    pub written: usize,
    /// 오류(최대 [`MAX_ERRORS`]개).
    pub errors: Vec<String>,
    /// 오류 총수.
    pub error_count: usize,
    /// 모델이 없어 건너뛴 이미지 수.
    pub skipped: usize,
    /// 상한에 닿아 중단했는가.
    pub truncated: bool,
    /// 취소로 멈췄는가.
    pub cancelled: bool,
}

/// 실행 중인 내보내기 하나.
#[derive(Debug)]
pub struct BatchSession {
    receiver: Receiver<Result<BatchDone, String>>,
    cancel: Arc<AtomicBool>,
    progress: Arc<BatchProgress>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl BatchSession {
    /// 내보내기를 시작한다(스레드가 자기 문서를 연다).
    ///
    /// # Errors
    ///
    /// 스레드를 만들지 못하면 메시지.
    pub fn spawn(request: BatchRequest) -> Result<Self, String> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(BatchProgress::new());
        let worker_cancel = Arc::clone(&cancel);
        let worker_progress = Arc::clone(&progress);
        let handle = std::thread::Builder::new()
            .name("wcr-batch".to_owned())
            .spawn(move || {
                let result = run_worker(&request, &worker_cancel, &worker_progress);
                let _ = sender.send(result);
            })
            .map_err(|error| format!("내보내기 스레드를 만들지 못했다: {error}"))?;
        Ok(Self {
            receiver,
            cancel,
            progress,
            handle: Some(handle),
        })
    }

    /// 진행 상황.
    #[must_use]
    pub fn progress(&self) -> &BatchProgress {
        &self.progress
    }

    /// 취소를 요청한다.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// 끝났으면 결과를 돌려준다(아직이면 `None`).
    ///
    /// # Errors
    ///
    /// 워커가 실패를 보고했거나 결과 없이 끝났으면 메시지.
    pub fn poll(&self) -> Option<Result<BatchDone, String>> {
        match self.receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err("내보내기 스레드가 결과 없이 끝났다".to_owned()))
            }
        }
    }
}

impl Drop for BatchSession {
    fn drop(&mut self) {
        self.cancel();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run_worker(
    request: &BatchRequest,
    cancel: &AtomicBool,
    progress: &BatchProgress,
) -> Result<BatchDone, String> {
    let started = std::time::Instant::now();
    let mut document = Document::open(&request.document)?;
    document.set_image_budget(WORKER_BUDGET);

    let mut charsim = CharaSimState::default();
    charsim.ensure_data_root(&request.document);
    if let Some(string_path) = crate::charsim::find_string_wz(&request.document) {
        let mut linker = StringLinker::new();
        if load_string_wz(&string_path, &mut linker).is_ok() {
            charsim.linker = linker;
        }
    }
    charsim.ensure_font();

    let mut images: Vec<NodePath> = Vec::new();
    collect_images(
        document.root(),
        &NodePath::root(),
        &request.folder,
        cancel,
        &mut images,
        8,
    );
    progress.total.store(images.len(), Ordering::Relaxed);

    std::fs::create_dir_all(&request.output)
        .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;

    let title = document.path().to_path_buf();
    let title_name = title_name(&title);
    let mut written = 0_usize;
    let mut cards = 0_usize;
    let mut skipped = 0_usize;
    let mut errors = Vec::new();
    let mut error_count = 0_usize;
    let mut truncated = false;

    for (index, image_path) in images.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if cards >= request.max_items {
            truncated = true;
            break;
        }
        progress.processed.store(index + 1, Ordering::Relaxed);
        let image_name = image_path
            .last()
            .map_or(String::new(), |step| step.name.clone());
        let root_name = image_path
            .steps()
            .next()
            .map_or(String::new(), |step| step.name.clone());
        // 폴더 문서(`DATA`)는 문서 이름이 종류를 말하지 않는다 — 트리 첫 폴더로 한 번 더 본다.
        let area = detect_area(&title_name, Some(&root_name), Some(&image_name))
            .or_else(|| detect_area("", Some(&root_name), None));
        let Some(area) = area else {
            skipped += 1;
            continue;
        };
        if !request.filter.matches(area) {
            skipped += 1;
            continue;
        }

        let inners = model_candidates(&mut document, image_path, area, &image_name);
        let mut produced = 0_usize;
        for inner in inners {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if cards >= request.max_items {
                // 상한에 닿았고 **더 만들 후보가 있다** — 잘림으로 알린다.
                truncated = true;
                break;
            }
            let path = if inner.is_empty() {
                image_path.clone()
            } else {
                // 후보는 이미지 안쪽 **다단계** 이름 경로다(`skill/1001002`).
                let joined = document
                    .open_image_for(image_path)
                    .ok()
                    .and_then(|image| join_inner(image_path, &image.root, &inner));
                match joined {
                    Some(path) => path,
                    None => continue,
                }
            };
            let card = match build_tooltip(&mut document, &mut charsim, &path, area, &title) {
                Ok((card, title_text, kind, grade)) => (card, title_text, kind, grade),
                Err(error) => {
                    // 모델이 없는 이미지는 오류가 아니다(이미지 단위로 한 번만 건너뛴다).
                    if !error.contains("모델을 찾지 못했다") {
                        push_error(
                            &mut errors,
                            &mut error_count,
                            format!("{image_name}: {error}"),
                        );
                        progress.errors.store(error_count, Ordering::Relaxed);
                    }
                    continue;
                }
            };
            produced += 1;
            cards += 1;
            let (card, name, kind, grade) = card;
            match save_card(&request.output, &card, &name, kind, grade, &charsim) {
                Ok(_) => written += 1,
                Err(error) => {
                    push_error(
                        &mut errors,
                        &mut error_count,
                        format!("{image_name}: {error}"),
                    );
                    progress.errors.store(error_count, Ordering::Relaxed);
                }
            }
            progress.written.store(written, Ordering::Relaxed);
        }
        if produced == 0 && !truncated && !cancel.load(Ordering::Relaxed) {
            // 모델 후보가 하나도 없던 이미지(`ItemOption.img` …)는 건너뛴 것으로 센다.
            skipped += 1;
        }
        document.release_images();
    }

    Ok(BatchDone {
        elapsed_ms: started.elapsed().as_millis(),
        written,
        errors,
        error_count,
        skipped,
        truncated,
        cancelled: cancel.load(Ordering::Relaxed),
    })
}

/// 문서 제목(파일 이름) — `detect_area`가 보는 값.
fn title_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into())
}

fn push_error(errors: &mut Vec<String>, count: &mut usize, message: String) {
    *count += 1;
    if errors.len() < MAX_ERRORS {
        errors.push(message);
    }
}

/// 이미지 안에서 모델이 될 수 있는 안쪽 경로들(빈 문자열 = 이미지 루트).
///
/// 실제 `Item/Etc/Etc.wz`는 분류 이미지(`0200.img`) **안쪽 노드**가 아이템이다(progress CHR-02).
/// 스킬은 한 단계 더 들어간다 — `Skill/100.img`의 `skill/<ID>`가 모델이라 후보가
/// `skill/1001002` 같은 두 마디 경로가 된다(EXP-05).
fn model_candidates(
    document: &mut Document,
    image_path: &NodePath,
    area: CharaSimKind,
    image_name: &str,
) -> Vec<String> {
    let mut candidates = vec![String::new()];
    let Ok(image) = document.open_image_for(image_path) else {
        return candidates;
    };
    if resolve_model_root(area, &image.root, image_name, "").is_some() {
        return candidates;
    }
    if area == CharaSimKind::Skill
        && let Some(skills) = image.root.find(SKILL_FOLDER)
    {
        let found: Vec<String> = skills
            .children
            .iter()
            .filter(|child| numeric_name(&child.name))
            .map(|child| format!("{SKILL_FOLDER}/{}", child.name))
            .collect();
        if !found.is_empty() {
            return found;
        }
    }
    for child in &image.root.children {
        if numeric_name(&child.name) {
            candidates.push(child.name.clone());
        }
    }
    candidates
}

/// 스킬 모델이 들어 있는 이미지 안 폴더 이름(`100.img/skill/1001002`).
const SKILL_FOLDER: &str = "skill";

/// 이름이 숫자(또는 `숫자.img`, 음수)인가 — 모델 노드 이름 규약.
fn numeric_name(name: &str) -> bool {
    let stem = name.strip_suffix(".img").unwrap_or(name);
    let digits = stem.strip_prefix('-').unwrap_or(stem);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// 이미지 안쪽 이름 경로(`skill/1001002`)를 문서 경로로 잇는다(색인까지 담는다).
fn join_inner(base: &NodePath, root: &WzNode, inner: &str) -> Option<NodePath> {
    let mut node = root;
    let mut path = base.clone();
    for component in inner.split('/').filter(|part| !part.is_empty()) {
        let index = node
            .children
            .iter()
            .position(|child| child.name == component)?;
        node = &node.children[index];
        path = path.join(index, node.name.clone());
    }
    Some(path)
}

/// 카드를 PNG로 저장한다(이름이 겹치면 `-2`).
fn save_card(
    output: &Path,
    card: &TooltipCard,
    name: &str,
    kind: CharaSimKind,
    grade: Option<wcr_core::chara::GearGrade>,
    charsim: &CharaSimState,
) -> Result<PathBuf, String> {
    let mut options = PaintOptions::default();
    if let Some(grade) = grade {
        options.frame = FrameStyle::for_grade(grade);
    }
    let image = paint_card(card, charsim.glyph(), &options);
    let bytes = image
        .to_png()
        .map_err(|error| format!("PNG를 만들지 못했다: {error}"))?;
    let folder = output.join(kind_folder(kind));
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
    let stem = sanitize(name);
    let mut target = folder.join(format!("{stem}.png"));
    let mut suffix = 2;
    while target.exists() {
        target = folder.join(format!("{stem}-{suffix}.png"));
        suffix += 1;
        if suffix > 9_999 {
            return Err("같은 이름의 파일이 너무 많다".to_owned());
        }
    }
    std::fs::write(&target, &bytes).map_err(|error| format!("PNG를 저장하지 못했다: {error}"))?;
    Ok(target)
}

const fn kind_folder(kind: CharaSimKind) -> &'static str {
    match kind {
        CharaSimKind::Gear => "gear",
        CharaSimKind::Item => "item",
        CharaSimKind::Skill => "skill",
        CharaSimKind::Mob => "mob",
        CharaSimKind::Npc => "npc",
        CharaSimKind::SetItem => "setitem",
    }
}

/// 파일 이름에 쓸 수 없는 문자를 `_`로 바꾼다.
#[must_use]
pub fn sanitize(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|ch| {
            if UNSAFE.contains(&ch) || ch.is_control() {
                '_'
            } else {
                ch
            }
        })
        .collect();
    out = out.trim().trim_matches('.').to_owned();
    if out.chars().count() > 80 {
        out = out.chars().take(80).collect();
        out = out.trim_end_matches([' ', '.']).to_owned();
    }
    if out.is_empty() {
        "tooltip".to_owned()
    } else if is_windows_device(&out) {
        format!("{out}_")
    } else {
        out
    }
}

/// 윈도에서 파일 이름으로 쓸 수 없는 **예약 장치 이름**인가(`CON`, `NUL`, `COM1` …).
///
/// 예약 이름은 확장자가 붙어도(`CON.png`) 만들 수 없다. 뒤에 `_`를 붙여 피한다.
fn is_windows_device(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let bytes = upper.as_bytes();
    bytes.len() == 4
        && (bytes[..3] == *b"COM" || bytes[..3] == *b"LPT")
        && bytes[3].is_ascii_digit()
        && bytes[3] != b'0'
}

/// 폴더 접두 아래의 이미지 노드를 모은다(전위 순회).
///
/// `folder`는 **경로 마디 단위** 접두다 — `Cap`은 `Cap/01002000.img`를 넣고
/// `Cape/01003000.img`는 넣지 않는다(예전에는 문자열 접두라 `Cap`이 `Cape`까지 잡았다).
/// `cancel`이 켜지면 순회도 곷 멈춘다(큰 폴더에서 취소가 즉시 먹히도록).
fn collect_images(
    node: &WzNode,
    path: &NodePath,
    folder: &str,
    cancel: &AtomicBool,
    out: &mut Vec<NodePath>,
    depth_limit: usize,
) {
    if out.len() >= 1_000_000 || cancel.load(Ordering::Relaxed) {
        return;
    }
    for (index, child) in node.children.iter().enumerate() {
        if index % 256 == 0 && cancel.load(Ordering::Relaxed) {
            return;
        }
        let child_path = path.join(index, child.name.clone());
        if matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_)) {
            if matches_folder(&child_path.name_path(), folder) {
                out.push(child_path);
            }
            continue;
        }
        if child_path.len() <= depth_limit {
            collect_images(child, &child_path, folder, cancel, out, depth_limit);
        }
    }
}

/// `name_path`가 `folder` 아래인가(경로 마디 단위 접두).
#[must_use]
fn matches_folder(name_path: &str, folder: &str) -> bool {
    let folder = folder.trim_matches('/');
    if folder.is_empty() {
        return true;
    }
    name_path
        .strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::{BatchFilter, matches_folder, sanitize};
    use crate::charsim::CharaSimKind;

    #[test]
    fn filters_match_their_kind() {
        assert!(BatchFilter::All.matches(CharaSimKind::Gear));
        assert!(BatchFilter::Mob.matches(CharaSimKind::Mob));
        assert!(!BatchFilter::Mob.matches(CharaSimKind::Npc));
    }

    /// 폴더 접두는 경로 마디 단위다 — `Cap`이 `Cape`까지 잡으면 안 된다.
    #[test]
    fn folder_prefix_stops_at_a_path_segment() {
        assert!(matches_folder("Cap/01002000.img", "Cap"));
        assert!(matches_folder("Cap/01002000.img", "Cap/"));
        assert!(matches_folder("Cap/01002000.img", ""));
        assert!(matches_folder(
            "Character/Cap/01002000.img",
            "Character/Cap"
        ));
        assert!(!matches_folder("Cape/01003000.img", "Cap"));
        assert!(matches_folder("Cape/01003000.img", "Cape/"));
        assert!(!matches_folder("Cap/01002000.img", "Ca"));
    }

    #[test]
    fn sanitize_removes_path_separators() {
        assert_eq!(sanitize("빨간 모자"), "빨간 모자");
        assert_eq!(sanitize("a/b\\c:d*e?f"), "a_b_c_d_e_f");
        assert_eq!(sanitize("  "), "tooltip");
        assert_eq!(sanitize("..."), "tooltip");
    }

    /// 윈도 예약 이름(`CON`, `NUL`, `COM1` …)은 `.png`이 붙어도 파일을 만들 수 없다.
    #[test]
    fn sanitize_escapes_windows_device_names() {
        for name in ["CON", "nul", "Com1", "lpt9", "PRN", "AUX"] {
            let out = sanitize(name);
            assert_ne!(out, name, "{name}이 그대로 남았다");
            assert!(!out.is_empty());
        }
        assert_eq!(sanitize("CONSOLE"), "CONSOLE");
    }
}

/// 일괄 내보내기 탭 상태(UI 밖 — `egui_kittest`가 검사한다).
#[derive(Debug)]
pub struct BatchPanel {
    /// 실행 중인 작업(없으면 대기).
    pub session: Option<BatchSession>,
    /// 문서 안에서 좁힐 폴더(이름 경로 접두).
    pub folder: String,
    /// 종류.
    pub filter: BatchFilter,
    /// 저장 폴더.
    pub output: PathBuf,
    /// 카드 수 상한.
    pub max_items: usize,
    /// 마지막으로 읽은 진행 상황 `(처리, 전체, 저장, 오류)`.
    pub progress: (usize, usize, usize, usize),
    /// 오류(최대 [`MAX_ERRORS`]개).
    pub errors: Vec<String>,
    /// 오류 총수.
    pub error_count: usize,
    /// 상태 표시줄 문구.
    pub status: String,
    /// 마지막 완료 결과 요약.
    pub last: Option<String>,
}

impl Default for BatchPanel {
    fn default() -> Self {
        Self {
            session: None,
            folder: String::new(),
            filter: BatchFilter::All,
            output: PathBuf::new(),
            max_items: 2_000,
            progress: (0, 0, 0, 0),
            errors: Vec::new(),
            error_count: 0,
            status: "내보낼 폴더를 확인하고 '내보내기 시작'을 누르세요.".to_owned(),
            last: None,
        }
    }
}

impl BatchPanel {
    /// 실행 중인가.
    #[must_use]
    pub fn running(&self) -> bool {
        self.session.is_some()
    }

    /// 진행률(0~1).
    #[must_use]
    pub fn fraction(&self) -> f32 {
        let (processed, total, _, _) = self.progress;
        if total == 0 {
            return 0.0;
        }
        (processed as f32 / total as f32).clamp(0.0, 1.0)
    }

    /// 취소를 요청한다.
    pub fn cancel(&self) {
        if let Some(session) = self.session.as_ref() {
            session.cancel();
        }
    }
}
