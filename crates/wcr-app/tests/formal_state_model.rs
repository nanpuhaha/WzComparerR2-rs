//! `wcr-app`의 **문서 이미지 캐시 + 트리 상태 기계**를 전수 탐색하는 정형 검증(모델 검사).
//!
//! 사람이 쓴 테스트는 "생각해 낸 순서"만 본다. 여기서는 길이 `depth`까지의 **모든 명령 시퀀스**를
//! 실제 코드(`AppState` · `Document` · `VisibleTree`)에 그대로 실행하고, 매 단계마다 불변식을 본다.
//! 모델은 따로 만들지 않는다 — 사용자가 누르는 그 함수들을 그대로 부르므로, 통과는 코드에 대한
//! 통과다(모델과 코드가 어긋날 자리가 없다).
//!
//! ```text
//! cargo test -p wcr-app --test formal_state_model -- --nocapture
//! WCR_FORMAL_DEPTH=5 cargo test -p wcr-app --test formal_state_model -- --nocapture
//! ```
//!
//! 기본 깊이는 3이다(명령 11종 → 시퀀스 1,463개, 디버그 빌드에서 10초 안팎). `cargo xtask gate`의
//! `cargo test --workspace`에 들어가므로 별도 도구·네트워크가 필요 없다.
//!
//! # 불변식과, 깨졌을 때 사용자가 보는 것
//!
//! | # | 불변식 | 깨지면 |
//! |---|---|---|
//! | 1 | `Document::set_pinned`가 고정한 이미지는 축출·해제되지 않는다 | 펼쳐 둔 이미지가 접히고 자식 행이 사라진다 |
//! | 2 | 펼침 집합이 바뀌면 `expanded_rev`가 오르고, 캐시된 행은 같은 입력의 재계산 결과와 같다 | 접은 노드의 자식 행이 화면에 남는다(2단계 리뷰에서 실제로 났던 결함) |
//! | 3 | 상한을 넘으면 고정되지 않은 이미지부터 축출되고, 남는 수는 `max(상한, 고정 수)` 이하다 | 상한이 무의미해져 메모리가 터지거나, 고정된 화면이 밀려난다 |
//! | 4 | 검색 결과 점프는 대상을 행으로 보여 주거나, 못 찾았다고 상태 줄에 남긴다 | 결과를 눌러도 아무 일이 없거나 엉뚱한 행이 선택된다 |
//! | 5 | 이미지 캐시 내용이 바뀌면 `Document::revision`이 오르고, 리비전은 줄지 않는다 | 트리·검색 캐시가 낡은 내용을 계속 보여 준다 |
//! | 6 | 문서를 다시 열면(`AppState::open_path`) 펼침·검색어·선택·캐시가 **모두** 새 문서의 것으로 바뀐다 | 이전 문서의 행·카드·이미지가 새 문서 화면에 남는다 |
//! | 7 | 어느 순간에도(프레임 동기화 뒤 포함) 캐시는 개수·바이트 상한을 지키고, 예외는 방금 연 이미지 하나뿐이다 | 메모리가 상한을 넘거나, 상한을 걸어도 아무것도 축출되지 않는다 |
//! | 8 | 검색어(`AppState::filter`)가 바뀌면 트리 캐시가 그 검색어로 다시 계산한 것과 같다 | 검색어를 바꿔도 예전 행이 그대로 남는다 |
//!
//! # 반례 읽는 법
//!
//! 실패 메시지는 `[Toggle(0), Toggle(1), Budget(1)]`처럼 **사용자가 한 동작 순서**로 나온다.
//! 같은 시퀀스를 `crates/wcr-app/tests/stage2_regressions.rs`의 손 테스트로 옮기면 회귀가 잠긴다.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use wcr_app::document::ImageBudget;
use wcr_app::{AppState, NodePath, VisibleTree};
use wcr_wz::testkit;

/// 합성 픽스처의 이미지 수. 같은 이름(`dup.img`)이 중복으로 들어간다.
const IMAGES: usize = 4;
/// 기본 탐색 깊이(명령 11종 × 길이 3 = 1,463 시퀀스, 디버그 빌드에서 약 11초).
///
/// `WCR_FORMAL_DEPTH=4`로 16,104 시퀀스·62,810 단계(약 2분)까지 넓힌다. 시퀀스마다 WZ를 다시
/// 여는 비용이 대부분이라(디버그 빌드에서 파일 하나 열기가 약 5ms) 기본값은 게이트용으로 짧게 둔다.
const DEFAULT_DEPTH: usize = 3;
/// 깊이 상한(오타로 몇 시간짜리 탐색을 시작하지 않게).
const MAX_DEPTH: usize = 6;
/// 한 프레임에 열 수 있는 이미지 수 상한(`state::IMAGE_OPENS_PER_FRAME`).
/// 프레임 동기화를 몇 번 돌릴지 정할 때만 쓴다.
const SYNC_ROUNDS: usize = 4;

/// 탐색할 명령 하나. 전부 **사용자가 할 수 있는 동작**이다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    /// 트리에서 이미지 행의 펼치기/접기(`AppState::toggle`).
    Toggle(usize),
    /// 이미지 안쪽 잎 노드 선택(`AppState::select` — 조상을 펼치고 이미지를 연다).
    Select(usize),
    /// 검색 결과 점프(`AppState::jump_to` + `locate_jump`).
    Jump(usize),
    /// 트리 모두 펼치기(`AppState::expand_all` — 컨테이너만).
    ExpandAll,
    /// 트리 모두 접기(`AppState::collapse_all`).
    CollapseAll,
    /// 이미지 캐시 상한을 1개로(`Document::set_image_budget`).
    Budget(usize),
    /// 고정되지 않은 이미지 놓아주기(`Document::release_images` — 검색 워커가 부른다).
    Release,
    /// 같은 파일을 다시 연다(`AppState::open_path` — 도구 모음 "다시 열기").
    Reopen,
    /// 검색어를 켠다/끈다(`AppState::filter` — 비었으면 `itemIcon`, 아니면 비운다).
    Filter,
    /// 바이트 상한을 0으로 조인다(`Document::set_image_budget` — 개수는 그대로).
    ByteBudget,
}

/// 탐색 명령 집합(순서가 곧 보고되는 반례의 모양이다).
const ALPHABET: [Op; 11] = [
    Op::Toggle(0),
    Op::Toggle(1),
    Op::Select(2),
    Op::Jump(1),
    Op::ExpandAll,
    Op::CollapseAll,
    Op::Budget(1),
    Op::Release,
    Op::Reopen,
    Op::Filter,
    Op::ByteBudget,
];

/// 불변식 위반 하나.
#[derive(Debug)]
struct Failure {
    invariant: &'static str,
    detail: String,
    sequence: Vec<Op>,
}

impl Failure {
    fn new(invariant: &'static str, detail: impl Into<String>, sequence: &[Op]) -> Self {
        Self {
            invariant,
            detail: detail.into(),
            sequence: sequence.to_vec(),
        }
    }

    /// 사람이 읽는 반례(동작 이름 + 경로 + 이유).
    fn render(&self) -> String {
        let steps: Vec<String> = self
            .sequence
            .iter()
            .map(|op| match op {
                Op::Toggle(index) => format!("Toggle({index})"),
                Op::Select(index) => format!("Select({index})"),
                Op::Jump(index) => format!("Jump({index})"),
                Op::ExpandAll => "ExpandAll".to_owned(),
                Op::CollapseAll => "CollapseAll".to_owned(),
                Op::Budget(max) => format!("Budget({max})"),
                Op::Release => "Release".to_owned(),
                Op::Reopen => "Reopen".to_owned(),
                Op::Filter => "Filter".to_owned(),
                Op::ByteBudget => "ByteBudget".to_owned(),
            })
            .collect();
        format!(
            "불변식 '{}' 위반 — {}\n  반례 시퀀스: [{}]\n  (이미지 i = 루트의 i번째 `dup.img` 행, Select/Jump i = 그 이미지 안쪽 노드)",
            self.invariant,
            self.detail,
            steps.join(" → ")
        )
    }
}

/// 탐색 통계(보고용).
#[derive(Debug, Default)]
struct Stats {
    sequences: usize,
    steps: usize,
    elapsed: Duration,
}

/// 임시 폴더 하나(테스트가 끝나면 지운다).
struct Fixture {
    dir: PathBuf,
    path: PathBuf,
}

impl Fixture {
    fn new(images: usize) -> Self {
        // 같은 바이너리의 두 테스트가 병렬로 만들 수 있다 — 시각 나노초만 쓰면 Windows의 거친 타이머에서
        // 이름이 겹쳐, 먼저 끝난 쪽의 `Drop`이 다른 쪽 폴더를 지워 "path not found"로 실패한다(Windows CI 재현).
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "wcr-formal-{}-{sequence}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join("Formal.wz");
        std::fs::write(&path, testkit::many_images_wz_bytes(images)).expect("픽스처 쓰기");
        Self { dir, path }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// 루트의 `index`번째 이미지 경로.
fn image_path(index: usize) -> NodePath {
    NodePath::root().join(index, "dup.img")
}

/// 이미지 안쪽 잎 노드 경로(`Item` 이미지의 두 번째 자식).
fn leaf_path(index: usize) -> NodePath {
    image_path(index).join(1, "itemIcon")
}

/// 한 단계 전에 기억해 두는 것(불변식 비교용).
struct Before {
    expanded: HashSet<NodePath>,
    expanded_rev: u64,
    revision: u64,
    open: BTreeSet<String>,
    pins: BTreeSet<String>,
}

impl Before {
    fn capture(state: &AppState) -> Self {
        let document = state.document().expect("문서");
        Self {
            expanded: state.expanded.clone(),
            expanded_rev: state.expanded_rev,
            revision: document.revision(),
            open: document.open_image_keys().map(str::to_owned).collect(),
            pins: document.pinned_keys().map(str::to_owned).collect(),
        }
    }
}

/// 불변식 1: 계속 고정된 이미지는 축출·해제되지 않는다.
fn check_pin_promise(before: &Before, state: &AppState, sequence: &[Op]) -> Result<(), Failure> {
    let document = state.document().expect("문서");
    let open: BTreeSet<&str> = document.open_image_keys().collect();
    let after_pins: BTreeSet<&str> = document.pinned_keys().collect();
    for key in before
        .pins
        .iter()
        .filter(|key| before.open.contains(*key) && after_pins.contains(key.as_str()))
    {
        if !open.contains(key.as_str()) {
            return Err(Failure::new(
                "pinned 이미지는 축출되지 않는다",
                format!("고정된 이미지 `{key}`가 열린 채였다가 닫혔다(캐시 {open:?})"),
                sequence,
            ));
        }
    }
    Ok(())
}

/// 불변식 2·5: 펼침 세대와 캐시 리비전.
fn check_revisions(before: &Before, state: &AppState, sequence: &[Op]) -> Result<(), Failure> {
    let document = state.document().expect("문서");
    if document.revision() < before.revision {
        return Err(Failure::new(
            "캐시 리비전은 줄지 않는다",
            format!("revision {} → {}", before.revision, document.revision()),
            sequence,
        ));
    }
    let open: BTreeSet<&str> = document.open_image_keys().collect();
    let before_open: BTreeSet<&str> = before.open.iter().map(String::as_str).collect();
    if open != before_open && document.revision() == before.revision {
        return Err(Failure::new(
            "캐시 내용이 바뀌면 revision이 오른다",
            format!(
                "열린 이미지 {before_open:?} → {open:?} 인데 revision이 {} 그대로다",
                document.revision()
            ),
            sequence,
        ));
    }
    if state.expanded != before.expanded && state.expanded_rev == before.expanded_rev {
        return Err(Failure::new(
            "펼침 집합이 바뀌면 expanded_rev가 오른다",
            format!(
                "펼침 {}개 → {}개 인데 expanded_rev가 {} 그대로다(평탄화 캐시가 낡은 채로 남는다)",
                before.expanded.len(),
                state.expanded.len(),
                state.expanded_rev
            ),
            sequence,
        ));
    }
    Ok(())
}

/// 프레임 동기화: 앱의 트리 탭이 매 프레임 하는 일(이미지 열기 → 행 재계산).
fn frame_sync(state: &mut AppState) {
    for _ in 0..SYNC_ROUNDS {
        if !state.ensure_expanded_images() {
            break;
        }
    }
    state.ensure_tree_rows();
}

/// 불변식 1(프레임 뒤): 펼쳐 둔 이미지는 열려 있어야 한다(화면이 접히지 않는다).
fn check_expanded_images_open(state: &AppState, sequence: &[Op]) -> Result<(), Failure> {
    let document = state.document().expect("문서");
    for path in &state.expanded {
        if !document.is_image_node(path) {
            continue;
        }
        if document.image_error(path).is_some() {
            continue;
        }
        if !document.is_open(path) {
            return Err(Failure::new(
                "펼친 이미지는 열려 있다",
                format!(
                    "`{}`가 펼쳐져 있는데 이미지 캐시에 없다(캐시 {:?})",
                    path.display(),
                    document.open_image_keys().collect::<Vec<_>>()
                ),
                sequence,
            ));
        }
    }
    Ok(())
}

/// 불변식 2(프레임 뒤): 캐시된 행은 같은 입력의 재계산 결과와 같다.
fn check_tree_cache(state: &AppState, sequence: &[Op]) -> Result<(), Failure> {
    let document = state.document().expect("문서");
    let mut fresh = VisibleTree::default();
    fresh.rebuild(
        document,
        &state.expanded,
        &state.filter,
        state.expanded_rev,
        document.revision(),
    );
    if fresh.rows() != state.tree.rows() {
        let cached: Vec<String> = state
            .tree
            .rows()
            .iter()
            .map(|row| row.label.clone())
            .collect();
        let expected: Vec<String> = fresh.rows().iter().map(|row| row.label.clone()).collect();
        return Err(Failure::new(
            "캐시된 트리 행 == 같은 입력의 재계산",
            format!("캐시 {cached:?} 와 재계산 {expected:?} 가 다르다(평탄화 캐시가 낡았다)"),
            sequence,
        ));
    }
    Ok(())
}

/// 불변식 7: 캐시 상한(개수·바이트)은 명령 직후와 프레임 동기화 뒤 모두 지켜진다.
///
/// 예외는 `Document::evict_images`의 `keep` 하나다 — 방금 연 이미지는 상한이 0이어도 남아야
/// 호출자가 그 자식을 읽을 수 있다. 그래서 상한을 넘는 캐시에는 **고정된 이미지와 방금 연
/// 하나**만 남을 수 있다. 그보다 많이 남으면 축출이 실제로 일어나지 않은 것이다.
fn check_budget(
    state: &AppState,
    budget: ImageBudget,
    phase: &str,
    sequence: &[Op],
) -> Result<(), Failure> {
    let document = state.document().expect("문서");
    let (count, bytes) = document.image_cache_stats();
    let open: BTreeSet<&str> = document.open_image_keys().collect();
    let pinned_open = open
        .iter()
        .filter(|key| document.pinned_keys().any(|pin| pin == **key))
        .count();
    let unpinned = open.len().saturating_sub(pinned_open);

    // 개수: 상한과 고정 수 중 큰 값 + keep 하나.
    let allowed = budget.max_images.max(pinned_open) + 1;
    if count > allowed {
        return Err(Failure::new(
            "캐시 상한(개수)은 프레임 뒤에도 지켜진다",
            format!(
                "{phase}: 상한 {} · 고정 {pinned_open} 인데 {count}개가 열려 있다: {open:?}",
                budget.max_images
            ),
            sequence,
        ));
    }

    // 바이트: 넘었다면 고정되지 않은 것은 keep 하나뿐이어야 한다.
    let over = count > budget.max_images.max(pinned_open) || bytes > budget.max_bytes;
    if over && unpinned > 1 {
        return Err(Failure::new(
            "캐시 상한을 넘으면 고정되지 않은 것부터 축출한다",
            format!(
                "{phase}: 상한 {}개/{}바이트 · {count}개 열림(고정 안 된 것 {unpinned}개, {bytes}바이트)",
                budget.max_images, budget.max_bytes
            ),
            sequence,
        ));
    }
    Ok(())
}

/// 불변식 6: 문서를 다시 열면 펼침·검색어·선택·이미지 캐시가 **모두** 새 문서의 것이 된다.
///
/// 하나라도 남으면 화면에 이전 문서의 행·카드·이미지가 남는다(`AppState::open_path`의
/// 원자적 교체). 이 검사는 그 원자성을 시퀀스 어느 지점에서든 본다.
fn check_document_reset(state: &AppState, sequence: &[Op]) -> Result<(), Failure> {
    let document = state.document().expect("문서");
    let mut stale = Vec::new();
    if state.expanded.len() != 1 || !state.expanded.contains(&NodePath::root()) {
        stale.push(format!("펼침 {}개", state.expanded.len()));
    }
    if !state.filter.is_empty() {
        stale.push(format!("검색어 `{}`", state.filter));
    }
    if state.pending_jump.is_some() {
        stale.push("대기 중인 점프".to_owned());
    }
    if document.opened_image_count() != 0 {
        stale.push(format!("열린 이미지 {}개", document.opened_image_count()));
    }
    if state.selected.as_ref() != Some(&NodePath::root()) {
        stale.push("선택".to_owned());
    }
    if !state.tree.is_empty() {
        stale.push(format!("캐시된 행 {}개", state.tree.len()));
    }
    if stale.is_empty() {
        Ok(())
    } else {
        Err(Failure::new(
            "문서를 다시 열면 이전 문서 상태가 남지 않는다",
            format!("새 문서인데 이전 상태가 남았다: {}", stale.join(", ")),
            sequence,
        ))
    }
}

/// 불변식 3(매 단계): 열린 이미지 수는 `max(상한, 열린 고정 수)`를 넘을 수 없다.
fn check_budget_bound(state: &AppState, sequence: &[Op]) -> Result<(), Failure> {
    let document = state.document().expect("문서");
    let max_images = document.image_budget().max_images;
    let open: BTreeSet<&str> = document.open_image_keys().collect();
    let pinned_open = open
        .iter()
        .filter(|key| document.pinned_keys().any(|pin| pin == **key))
        .count();
    let allowed = max_images.max(pinned_open);
    if open.len() > allowed {
        return Err(Failure::new(
            "고정 해제 뒤에도 상한을 초과해 이미지가 남아 있다",
            format!(
                "상한 {max_images} · 고정 {pinned_open} 인데 {}개가 열려 있다: {open:?}",
                open.len()
            ),
            sequence,
        ));
    }
    Ok(())
}

/// 불변식 4: 점프는 대상을 보여 주거나, 못 찾았다고 남긴다.
fn check_jump(state: &mut AppState, sequence: &[Op]) -> Result<(), Failure> {
    let mut located = None;
    for _ in 0..3 {
        located = state.locate_jump();
        if located.is_some() {
            break;
        }
    }
    state.ensure_tree_rows();

    match located {
        Some(index) => {
            let Some(row) = state.tree.rows().get(index) else {
                return Err(Failure::new(
                    "점프한 행이 트리에 있다",
                    format!("행 색인 {index}가 행 수 {}를 벗어났다", state.tree.len()),
                    sequence,
                ));
            };
            let target = state
                .pending_jump
                .clone()
                .or_else(|| state.selected.clone())
                .expect("선택");
            if row.path != target {
                return Err(Failure::new(
                    "점프한 행이 트리에 있다",
                    format!(
                        "색인 {index}의 행이 `{}`인데 대상은 `{}`다",
                        row.path.display(),
                        target.display()
                    ),
                    sequence,
                ));
            }
        }
        None => {
            if state.pending_jump.is_some() {
                return Err(Failure::new(
                    "점프를 조용히 잃지 않는다",
                    "점프를 세 번 시도했는데 대기 상태가 남아 있다".to_owned(),
                    sequence,
                ));
            }
            if state.filter.is_empty() && !state.status.contains("찾지 못했다") {
                return Err(Failure::new(
                    "점프를 조용히 잃지 않는다",
                    format!(
                        "대상을 못 찾았는데 상태 줄이 알리지 않는다: {}",
                        state.status
                    ),
                    sequence,
                ));
            }
        }
    }
    Ok(())
}

/// 명령 하나를 실제 코드로 실행한다(모델 없이 그대로).
///
/// `budget`은 모델이 기억하는 캐시 상한이다. 문서의 상한과 어긋나지 않게 **항상 같이** 바꾼다.
fn apply(
    state: &mut AppState,
    path: &Path,
    budget: &mut ImageBudget,
    op: Op,
    sequence: &[Op],
) -> Result<(), Failure> {
    match op {
        Op::Toggle(index) => state.toggle(&image_path(index)),
        Op::Select(index) => state.select(&leaf_path(index)),
        Op::Jump(index) => {
            state.jump_to(&leaf_path(index));
            return check_jump(state, sequence);
        }
        Op::ExpandAll => state.expand_all(),
        Op::CollapseAll => state.collapse_all(),
        Op::Budget(max_images) => {
            budget.max_images = max_images;
            state
                .document
                .as_mut()
                .expect("문서")
                .set_image_budget(*budget);
        }
        Op::ByteBudget => {
            budget.max_bytes = 0;
            state
                .document
                .as_mut()
                .expect("문서")
                .set_image_budget(*budget);
        }
        Op::Release => {
            state.document.as_mut().expect("문서").release_images();
        }
        Op::Reopen => {
            // 도구 모음 "다시 열기": 문서가 새로 만들어지므로 상한도 기본값으로 돌아간다.
            state
                .open_path(path)
                .map_err(|error| Failure::new("픽스처를 다시 연다", error, sequence))?;
            *budget = ImageBudget::default();
        }
        Op::Filter => {
            if state.filter.is_empty() {
                state.filter = "itemIcon".to_owned();
            } else {
                state.filter.clear();
            }
        }
    }
    Ok(())
}

/// 한 시퀀스를 처음부터 재생하며 매 단계의 불변식을 본다.
fn replay(path: &Path, sequence: &[Op]) -> Result<usize, Failure> {
    let mut state = AppState::empty();
    state
        .open_path(path)
        .map_err(|error| Failure::new("픽스처를 연다", error, sequence))?;
    let mut budget = ImageBudget::default();

    let mut steps = 0;
    for (position, op) in sequence.iter().enumerate() {
        let prefix = &sequence[..=position];
        let before = Before::capture(&state);
        apply(&mut state, path, &mut budget, *op, prefix)?;
        if matches!(op, Op::Reopen) {
            // 새 문서다 — 이전 문서의 리비전·pin과 비교하면 안 되고, 초기화가 먼저다.
            check_document_reset(&state, prefix)?;
        } else {
            check_pin_promise(&before, &state, prefix)?;
            check_revisions(&before, &state, prefix)?;
        }
        check_budget(&state, budget, "명령 직후", prefix)?;
        check_budget_bound(&state, prefix)?;
        frame_sync(&mut state);
        check_budget_bound(&state, prefix)?;
        check_expanded_images_open(&state, prefix)?;
        check_tree_cache(&state, prefix)?;
        // 프레임 동기화가 이미지를 열어 상한을 넘길 수 있으므로 **뒤에도** 본다.
        check_budget(&state, budget, "프레임 동기화 뒤", prefix)?;
        steps += 1;
    }
    Ok(steps)
}

/// 길이 `depth`까지의 모든 시퀀스를 사전 순으로 탐색한다(DFS, 결정적).
fn explore(path: &Path, depth: usize) -> Result<Stats, (Failure, Stats)> {
    let started = Instant::now();
    let mut stats = Stats::default();
    let mut sequence: Vec<Op> = Vec::new();

    fn walk(
        path: &Path,
        depth: usize,
        sequence: &mut Vec<Op>,
        stats: &mut Stats,
    ) -> Result<(), Failure> {
        if sequence.len() == depth {
            return Ok(());
        }
        for op in ALPHABET {
            sequence.push(op);
            stats.sequences += 1;
            stats.steps += replay(path, sequence)?;
            walk(path, depth, sequence, stats)?;
            sequence.pop();
        }
        Ok(())
    }

    match walk(path, depth, &mut sequence, &mut stats) {
        Ok(()) => {
            stats.elapsed = started.elapsed();
            Ok(stats)
        }
        Err(failure) => {
            stats.elapsed = started.elapsed();
            Err((failure, stats))
        }
    }
}

fn depth_from_env() -> usize {
    match std::env::var("WCR_FORMAL_DEPTH") {
        Ok(value) => value
            .parse::<usize>()
            .ok()
            .filter(|depth| (1..=MAX_DEPTH).contains(depth))
            .unwrap_or(DEFAULT_DEPTH),
        Err(_) => DEFAULT_DEPTH,
    }
}

#[test]
fn every_command_sequence_keeps_document_and_tree_invariants() {
    let depth = depth_from_env();
    let fixture = Fixture::new(IMAGES);
    match explore(&fixture.path, depth) {
        Ok(stats) => {
            println!(
                "정형 검증 PASS: 깊이 {depth} · 시퀀스 {} · 단계 {} · {:?}",
                stats.sequences, stats.steps, stats.elapsed
            );
            assert!(stats.sequences > 0);
        }
        Err((failure, stats)) => {
            panic!(
                "{}\n\n탐색: 깊이 {depth} · {} 시퀀스 · {} 단계 · {:?}",
                failure.render(),
                stats.sequences,
                stats.steps,
                stats.elapsed
            );
        }
    }
}

/// 모델이 가정한 픽스처 모양(경로 색인·이름)이 실제와 같은지 먼저 확인한다.
///
/// 픽스처가 바뀌면 위의 경로가 조용히 다른 노드를 가리킬 수 있으므로, 탐색 전에 여기서 실패한다.
#[test]
fn fixture_matches_the_explored_paths() {
    let fixture = Fixture::new(IMAGES);
    let mut state = AppState::empty();
    state.open_path(&fixture.path).expect("픽스처 열기");

    {
        let document = state.document().expect("문서");
        assert_eq!(document.root().children.len(), IMAGES);
        for index in 0..IMAGES {
            let path = image_path(index);
            assert!(document.is_image_node(&path), "{}", path.display());
            assert!(
                !document.is_open(&path),
                "처음에는 어떤 이미지도 열려 있지 않다"
            );
        }
    }

    state.toggle(&image_path(1));
    let document = state.document().expect("문서");
    let children = document
        .children(&image_path(1))
        .expect("이미지를 펼치면 안이 보인다");
    assert_eq!(
        children.get(1).map(|node| node.name.as_str()),
        Some("itemIcon"),
        "Jump가 가리키는 두 번째 자식이 itemIcon이어야 한다"
    );
}
