//! 이미지 내부 검색(SRCH-02): 열지 않은 `.img`까지 백그라운드로 훑는다.
//!
//! # 왜 스레드인가
//!
//! `QuestData.wz`처럼 이미지 1.9만 개짜리 파일은 이미지를 하나씩 열어 노드를 훑는 데
//! 수 초~수십 초가 걸린다. UI 스레드에서 하면 창이 멈추므로 별도 스레드가 **자기 문서**를
//! 열어(경로만 넘긴다) 순회하고, 결과는 채널로 보낸다.
//!
//! * 진행률 — `scanned_images / total_images`(AtomicUsize). UI는 매 프레임 읽는다.
//! * 취소 — `AtomicBool`. 이미지 하나를 끝낼 때마다 확인한다(수십 ms 안에 멈춘다).
//! * 결과 — 512개씩 묶어 보낸다. 상한(기본 5만)에 닿으면 그만두고 "잘림"으로 알린다.
//! * 메모리 — 워커 문서는 이미지 캐시를 작게 잡고(2개/32MB) 이미지마다 놓아준다.
//!   덕분에 이미지가 큰 파일에서도 OOM이 나지 않는다.
//!
//! # 결과 점프
//!
//! [`SearchHit`]은 사람이 읽는 경로와 **색인 목록**을 함께 들고 온다. 색인이 있어야 중복
//! 이름(`dup` 둘) 중 정확한 노드로 트리를 펼칠 수 있다([`crate::path::NodePath`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use wcr_core::export::search::{SearchExport, to_json, to_txt, to_xml};
use wcr_core::query::{CompiledQuery, QuerySpec, SearchHit};
use wcr_wz::{WzNode, WzValue};

use crate::document::{Document, ImageBudget};
use crate::path::NodePath;

/// 결과를 UI로 보내는 묶음 크기.
const BATCH: usize = 512;
/// 진행률 갱신 주기(이미지 수).
const PROGRESS_EVERY: usize = 8;
/// 워커가 한 번에 들고 있는 이미지 캐시(작게 — 순회는 캐시가 필요 없다).
const WORKER_BUDGET: ImageBudget = ImageBudget {
    max_images: 2,
    max_bytes: 32 * 1024 * 1024,
};

/// 진행 상황(워커가 쓰고 UI가 읽는다).
#[derive(Debug)]
pub struct SearchProgress {
    /// 지금까지 연 이미지 수.
    pub scanned_images: AtomicUsize,
    /// 전체 이미지 수(순회 시작 때 센다).
    pub total_images: AtomicUsize,
    /// 지금까지 본 노드 수.
    pub scanned_nodes: AtomicUsize,
}

impl SearchProgress {
    fn new() -> Self {
        Self {
            scanned_images: AtomicUsize::new(0),
            total_images: AtomicUsize::new(0),
            scanned_nodes: AtomicUsize::new(0),
        }
    }

    /// `(본 이미지, 전체 이미지, 본 노드)`.
    #[must_use]
    pub fn snapshot(&self) -> (usize, usize, usize) {
        (
            self.scanned_images.load(Ordering::Relaxed),
            self.total_images.load(Ordering::Relaxed),
            self.scanned_nodes.load(Ordering::Relaxed),
        )
    }
}

/// 워커 → UI 메시지.
#[derive(Debug)]
pub enum SearchMessage {
    /// 새 결과 묶음.
    Batch(Vec<SearchHit>),
    /// 끝났다.
    Done {
        /// 걸린 시간(ms).
        elapsed_ms: u128,
        /// 결과 상한에 닿아 중단했는가.
        truncated: bool,
        /// 열지 못한 이미지 수.
        failed_images: usize,
    },
    /// 시작 자체가 실패했다(문서 열기 등).
    Failed(String),
}

/// 실행 중인 검색 하나.
#[derive(Debug)]
pub struct SearchSession {
    receiver: Receiver<SearchMessage>,
    cancel: Arc<AtomicBool>,
    progress: Arc<SearchProgress>,
}

impl SearchSession {
    /// 검색을 시작한다(문서를 스레드가 직접 연다).
    ///
    /// # Errors
    ///
    /// 스레드를 만들지 못하면 메시지.
    pub fn spawn(path: &Path, query: CompiledQuery) -> Result<Self, String> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(SearchProgress::new());
        let worker_path = path.to_path_buf();
        let worker_cancel = Arc::clone(&cancel);
        let worker_progress = Arc::clone(&progress);
        let _handle = std::thread::Builder::new()
            .name("wcr-search".to_owned())
            .spawn(move || {
                run_worker(worker_path, query, worker_cancel, worker_progress, sender);
            })
            .map_err(|error| format!("검색 스레드를 만들지 못했다: {error}"))?;
        Ok(Self {
            receiver,
            cancel,
            progress,
        })
    }

    /// 진행 상황.
    #[must_use]
    pub fn progress(&self) -> &SearchProgress {
        &self.progress
    }

    /// 취소를 요청한다(워커가 다음 검사 지점에서 멈춘다).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for SearchSession {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn run_worker(
    path: PathBuf,
    query: CompiledQuery,
    cancel: Arc<AtomicBool>,
    progress: Arc<SearchProgress>,
    sender: Sender<SearchMessage>,
) {
    let started = std::time::Instant::now();
    if cancel.load(Ordering::Relaxed) {
        let _ = sender.send(SearchMessage::Done {
            elapsed_ms: started.elapsed().as_millis(),
            truncated: false,
            failed_images: 0,
        });
        return;
    }
    let mut document = match Document::open(&path) {
        Ok(document) => document,
        Err(error) => {
            let _ = sender.send(SearchMessage::Failed(error));
            return;
        }
    };
    if cancel.load(Ordering::Relaxed) {
        let _ = sender.send(SearchMessage::Done {
            elapsed_ms: started.elapsed().as_millis(),
            truncated: false,
            failed_images: 0,
        });
        return;
    }
    document.set_image_budget(WORKER_BUDGET);

    let mut collector = Collector::new(query.limit());
    let mut images: Vec<(NodePath, usize)> = Vec::new();

    // 1단계: 컨테이너 트리(디렉터리·이미지 노드 이름)와 이미지 목록.
    {
        let root = document.root();
        let mut nodes = 0usize;
        walk_container(
            root,
            &NodePath::root(),
            0,
            &query,
            &mut collector,
            &mut images,
            &mut nodes,
            &sender,
            &cancel,
        );
        progress.scanned_nodes.fetch_add(nodes, Ordering::Relaxed);
    }
    progress.total_images.store(images.len(), Ordering::Relaxed);

    // 2단계: 이미지마다 열어 안쪽 노드를 훑고 바로 놓아준다(메모리 상한 유지).
    //
    // 상한에 닿았다고 바로 멈추지 않는다. "상한과 정확히 같은 결과"와 "상한을 넘는 결과가 더 있음"
    // 을 구분하려면 상한을 넘는 첫 일치를 만날 때까지(또는 끝까지) 훑어야 한다.
    let mut failed_images = 0usize;
    let mut scanned = 0usize;
    for (image_path, depth) in &images {
        if cancel.load(Ordering::Relaxed) || collector.dropped() {
            break;
        }
        if document.ensure_open(image_path).is_ok() {
            if let Some(children) = document.children(image_path) {
                let mut nodes = 0usize;
                walk_image(
                    children,
                    image_path,
                    depth + 1,
                    &query,
                    &mut collector,
                    &mut nodes,
                    &sender,
                    &cancel,
                );
                progress.scanned_nodes.fetch_add(nodes, Ordering::Relaxed);
            }
        } else {
            failed_images += 1;
        }
        document.release_images();
        scanned += 1;
        if scanned.is_multiple_of(PROGRESS_EVERY) {
            progress.scanned_images.store(scanned, Ordering::Relaxed);
        }
    }
    progress.scanned_images.store(scanned, Ordering::Relaxed);
    // 마지막 묶음을 보낸다.
    collector.flush(&sender);

    let _ = sender.send(SearchMessage::Done {
        elapsed_ms: started.elapsed().as_millis(),
        // 상한과 **정확히 같은** 결과 수는 잘림이 아니다. 상한 뒤에 실제로 버린 항목이 있어야 한다.
        truncated: collector.dropped(),
        failed_images,
    });
}

/// 결과를 모아 상한을 지키고, 일정 개수마다 UI로 보낸다.
struct Collector {
    count: usize,
    pending: Vec<SearchHit>,
    limit: usize,
    /// 상한을 넘어 **버린** 결과가 있는가.
    ///
    /// `count == limit`만으로는 "상한과 정확히 같음"과 "그 뒤에 더 있음"을 구분할 수 없다.
    /// 그래서 상한을 넘긴 일치를 처음 만났을 때만 표시한다(그 순간 순회도 끝낸다).
    dropped: bool,
}

impl Collector {
    fn new(limit: usize) -> Self {
        Self {
            count: 0,
            pending: Vec::new(),
            limit: limit.max(1),
            dropped: false,
        }
    }

    fn push(&mut self, hit: SearchHit, sender: &Sender<SearchMessage>) {
        if self.count >= self.limit {
            self.dropped = true;
            return;
        }
        self.count += 1;
        self.pending.push(hit);
        if self.pending.len() >= BATCH {
            let _ = sender.send(SearchMessage::Batch(std::mem::take(&mut self.pending)));
        }
    }

    /// 상한을 넘는 결과를 실제로 버렸는가(순회를 멈출 시점).
    fn dropped(&self) -> bool {
        self.dropped
    }

    fn flush(&mut self, sender: &Sender<SearchMessage>) {
        if !self.pending.is_empty() {
            let _ = sender.send(SearchMessage::Batch(std::mem::take(&mut self.pending)));
        }
    }
}

/// 컨테이너 트리를 훑어 일치 결과와 이미지 목록을 모은다.
#[allow(clippy::too_many_arguments)]
fn walk_container(
    root: &WzNode,
    root_path: &NodePath,
    root_depth: usize,
    query: &CompiledQuery,
    collector: &mut Collector,
    images: &mut Vec<(NodePath, usize)>,
    nodes: &mut usize,
    sender: &Sender<SearchMessage>,
    cancel: &AtomicBool,
) -> bool {
    #[allow(clippy::too_many_arguments)]
    fn visit(
        node: &WzNode,
        path: &NodePath,
        depth: usize,
        query: &CompiledQuery,
        collector: &mut Collector,
        images: &mut Vec<(NodePath, usize)>,
        nodes: &mut usize,
        sender: &Sender<SearchMessage>,
        cancel: &AtomicBool,
    ) -> bool {
        if collector.dropped() {
            return true;
        }
        if query.max_depth().is_some_and(|max| depth > max) {
            return false;
        }
        *nodes += 1;
        if nodes.is_multiple_of(4096) && cancel.load(Ordering::Relaxed) {
            return true;
        }
        if query.matches(node, depth) {
            collector.push(hit(node, path), sender);
            if collector.dropped() {
                return true;
            }
        }
        if matches!(node.value, WzValue::Image(_) | WzValue::MsImage(_)) {
            let within_depth = query.max_depth().is_none_or(|max| depth < max);
            if query.include_images() && within_depth {
                images.push((path.clone(), depth));
            }
            // 이미지 안쪽은 2단계에서 연다(컨테이너 트리에는 자식이 없다).
            return false;
        }
        if query.max_depth().is_some_and(|max| depth >= max) {
            return false;
        }
        for (index, child) in node.children.iter().enumerate() {
            let child_path = path.join(index, child.name.clone());
            if visit(
                child,
                &child_path,
                depth + 1,
                query,
                collector,
                images,
                nodes,
                sender,
                cancel,
            ) {
                return true;
            }
        }
        false
    }

    if cancel.load(Ordering::Relaxed) || collector.dropped() {
        return true;
    }
    *nodes += 1;
    if query.matches(root, root_depth) {
        collector.push(hit(root, root_path), sender);
        if collector.dropped() {
            return true;
        }
    }
    if query.max_depth().is_some_and(|max| root_depth >= max) {
        return false;
    }
    for (index, child) in root.children.iter().enumerate() {
        let path = root_path.join(index, child.name.clone());
        if visit(
            child,
            &path,
            root_depth + 1,
            query,
            collector,
            images,
            nodes,
            sender,
            cancel,
        ) {
            return true;
        }
    }
    false
}

/// 이미지 안쪽 노드를 훑는다.
#[allow(clippy::too_many_arguments)]
fn walk_image(
    children: &[WzNode],
    image_path: &NodePath,
    depth: usize,
    query: &CompiledQuery,
    collector: &mut Collector,
    nodes: &mut usize,
    sender: &Sender<SearchMessage>,
    cancel: &AtomicBool,
) -> bool {
    #[allow(clippy::too_many_arguments)]
    fn visit(
        node: &WzNode,
        path: &NodePath,
        depth: usize,
        query: &CompiledQuery,
        collector: &mut Collector,
        nodes: &mut usize,
        sender: &Sender<SearchMessage>,
        cancel: &AtomicBool,
    ) -> bool {
        if collector.dropped() {
            return true;
        }
        if query.max_depth().is_some_and(|max| depth > max) {
            return false;
        }
        *nodes += 1;
        if nodes.is_multiple_of(4096) && cancel.load(Ordering::Relaxed) {
            return true;
        }
        if query.matches(node, depth) {
            collector.push(hit(node, path), sender);
            if collector.dropped() {
                return true;
            }
        }
        if query.max_depth().is_some_and(|max| depth >= max) {
            return false;
        }
        for (index, child) in node.children.iter().enumerate() {
            let child_path = path.join(index, child.name.clone());
            if visit(
                child,
                &child_path,
                depth + 1,
                query,
                collector,
                nodes,
                sender,
                cancel,
            ) {
                return true;
            }
        }
        false
    }

    if cancel.load(Ordering::Relaxed) || collector.dropped() {
        return true;
    }
    if query.max_depth().is_some_and(|max| depth > max) {
        return false;
    }
    for (index, child) in children.iter().enumerate() {
        let path = image_path.join(index, child.name.clone());
        if visit(child, &path, depth, query, collector, nodes, sender, cancel) {
            return true;
        }
    }
    false
}

/// `Option<f64>` 입력칸 파서.
fn parse_optional(text: &str, label: &str) -> Result<Option<f64>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let parsed = trimmed
        .parse::<f64>()
        .map_err(|_| format!("{label}이 숫자가 아닙니다: {trimmed}"))?;
    if !parsed.is_finite() {
        return Err(format!("{label}은 유한한 숫자여야 합니다: {trimmed}"));
    }
    Ok(Some(parsed))
}

/// 입력칸에 넣을 숫자 표기(정확한 정수 범위에서만 소수점을 뗀다).
fn format_number(value: f64) -> String {
    if value.is_finite()
        && value.fract() == 0.0
        && (-9_007_199_254_740_992.0..=9_007_199_254_740_992.0).contains(&value)
    {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn hit(node: &WzNode, path: &NodePath) -> SearchHit {
    let indices: Vec<usize> = path.steps().map(|step| step.index).collect();
    SearchHit::new(path.display(), indices, node)
}

/// 검색 결과 내보내기 형식.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// 탭 구분 텍스트.
    Txt,
    /// JSON.
    Json,
    /// XML.
    Xml,
}

impl ExportFormat {
    /// 파일 확장자.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Json => "json",
            Self::Xml => "xml",
        }
    }
}

/// 검색 탭의 상태(UI 밖에 두어 테스트가 직접 검사한다).
#[derive(Debug)]
pub struct SearchPanel {
    /// 편집 중인 조건.
    pub spec: QuerySpec,
    /// 실행 중인 검색(끝나면 `None`).
    pub session: Option<SearchSession>,
    /// 지금까지 모은 결과(페이지와 무관하게 전부).
    pub results: Vec<SearchHit>,
    /// 결과 상한에 닿아 중단했는가.
    pub truncated: bool,
    /// 열지 못한 이미지 수.
    pub failed_images: usize,
    /// 본 이미지·전체 이미지·본 노드.
    pub scanned_images: usize,
    /// 전체 이미지 수.
    pub total_images: usize,
    /// 본 노드 수.
    pub scanned_nodes: usize,
    /// 마지막 실행 시간(ms).
    pub elapsed_ms: u128,
    /// 마지막 실행이 끝났는가.
    pub finished: bool,
    /// 마지막 오류(패턴·문서 열기 등).
    pub error: Option<String>,
    /// 현재 페이지(0부터).
    pub page: usize,
    /// 페이지 크기.
    pub page_size: usize,
    /// 조건 저장/불러오기 경로.
    pub conditions_path: String,
    /// 내보내기·저장 결과 안내.
    pub note: String,
    /// 검색한 문서 이름(내보내기 머리말).
    pub source: String,
    /// 숫자 하한 입력칸(비면 제한 없음).
    pub number_min_text: String,
    /// 숫자 상한 입력칸.
    pub number_max_text: String,
    /// 최대 깊이 입력칸.
    pub depth_text: String,
    /// 결과 상한 입력칸.
    pub limit_text: String,
}

impl Default for SearchPanel {
    fn default() -> Self {
        Self {
            spec: QuerySpec::default(),
            session: None,
            results: Vec::new(),
            truncated: false,
            failed_images: 0,
            scanned_images: 0,
            total_images: 0,
            scanned_nodes: 0,
            elapsed_ms: 0,
            finished: false,
            error: None,
            page: 0,
            page_size: 200,
            conditions_path: String::new(),
            note: String::new(),
            source: String::new(),
            number_min_text: String::new(),
            number_max_text: String::new(),
            depth_text: String::new(),
            limit_text: "50000".to_owned(),
        }
    }
}

impl SearchPanel {
    /// 검색을 시작한다(진행 중이면 취소하고 새로 시작).
    ///
    /// # Errors
    ///
    /// 조건이 비었거나(모든 노드와 일치) 정규식이 틀리면 메시지.
    pub fn start(&mut self, path: &Path, title: &str) -> Result<(), String> {
        // 숫자·깊이·상한 입력칸을 먼저 조건으로 옮긴다. 예전에는 이 검사보다 뒤에 옮겨서
        // **숫자 범위만 넣은 첫 검색**이 "조건이 비었다"로 거부됐다.
        self.sync_from_texts()?;
        if self.spec.is_unconditional() {
            return Err(
                "조건이 비어 있습니다 — 이름·값·값 종류·숫자 범위 중 하나를 지정하세요(모든 노드가 결과가 됩니다)."
                    .to_owned(),
            );
        }
        let query = self.spec.compile().map_err(|error| error.to_string())?;
        self.cancel();
        self.results.clear();
        self.page = 0;
        self.truncated = false;
        self.failed_images = 0;
        self.scanned_images = 0;
        self.total_images = 0;
        self.scanned_nodes = 0;
        self.elapsed_ms = 0;
        self.finished = false;
        self.error = None;
        self.note.clear();
        self.source = title.to_owned();
        let session = SearchSession::spawn(path, query)?;
        self.session = Some(session);
        self.note = format!("{title} 검색 중…");
        Ok(())
    }

    /// 진행 중인 검색을 취소한다(결과는 남긴다).
    pub fn cancel(&mut self) {
        if let Some(session) = self.session.take() {
            session.cancel();
            self.finished = true;
        }
    }

    /// 문서 전환 시 진행 중인 검색을 취소하고 이전 결과·오류를 비운다(입력 조건은 유지).
    pub fn reset_for_document(&mut self) {
        self.cancel();
        self.results.clear();
        self.page = 0;
        self.truncated = false;
        self.failed_images = 0;
        self.scanned_images = 0;
        self.total_images = 0;
        self.scanned_nodes = 0;
        self.elapsed_ms = 0;
        self.finished = false;
        self.error = None;
        self.note.clear();
        self.source.clear();
    }

    /// 실행 중인가.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.session.is_some()
    }

    /// 워커 메시지를 비운다(프레임마다 호출).
    pub fn poll(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let (scanned, total, nodes) = session.progress().snapshot();
        self.scanned_images = scanned;
        self.total_images = total;
        self.scanned_nodes = nodes;
        let mut finished = false;
        loop {
            match session.receiver.try_recv() {
                Ok(SearchMessage::Batch(batch)) => self.results.extend(batch),
                Ok(SearchMessage::Done {
                    elapsed_ms,
                    truncated,
                    failed_images,
                }) => {
                    self.elapsed_ms = elapsed_ms;
                    self.truncated = truncated;
                    self.failed_images = failed_images;
                    finished = true;
                    break;
                }
                Ok(SearchMessage::Failed(error)) => {
                    self.error = Some(error);
                    finished = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            // 남은 메시지를 한 번 더 비운다(끝 신호 뒤에 올 수 없다는 것이 채널 규칙이다).
            while let Ok(SearchMessage::Batch(batch)) = session.receiver.try_recv() {
                self.results.extend(batch);
            }
            self.session = None;
            self.finished = true;
            self.note = if self.error.is_some() {
                "검색 실패".to_owned()
            } else {
                format!("검색 완료: {}건", self.results.len())
            };
        }
    }

    /// 페이지 수(최소 1).
    #[must_use]
    pub fn page_count(&self) -> usize {
        self.results.len().div_ceil(self.page_size.max(1)).max(1)
    }

    /// 현재 페이지의 결과.
    #[must_use]
    pub fn page_slice(&self) -> &[SearchHit] {
        let page_size = self.page_size.max(1);
        let start = self.page.saturating_mul(page_size);
        let end = start.saturating_add(page_size).min(self.results.len());
        self.results.get(start..end).unwrap_or(&[])
    }

    /// 다음 페이지.
    pub fn next_page(&mut self) {
        if self.page + 1 < self.page_count() {
            self.page += 1;
        }
    }

    /// 이전 페이지.
    pub fn prev_page(&mut self) {
        self.page = self.page.saturating_sub(1);
    }

    /// 결과를 파일로 내보낸다(`export_dir/search-<unix>.<ext>`).
    ///
    /// # Errors
    ///
    /// 저장 폴더·파일 쓰기가 실패하면 메시지.
    pub fn export(&mut self, dir: &Path, format: ExportFormat) -> Result<PathBuf, String> {
        let export = SearchExport::new(
            self.source.clone(),
            self.query_summary(),
            self.results.clone(),
        );
        let text = match format {
            ExportFormat::Txt => to_txt(&export),
            ExportFormat::Json => to_json(&export),
            ExportFormat::Xml => to_xml(&export),
        };
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or_default();
        let name = format!("search-{stamp}.{}", format.extension());
        let target = crate::export_path::unique_export_path(dir, &name);
        std::fs::write(&target, text)
            .map_err(|error| format!("검색 결과를 저장하지 못했다: {error}"))?;
        self.note = format!("결과를 저장했다: {}", target.display());
        Ok(target)
    }

    /// 입력칸의 숫자·깊이·상한을 조건으로 옮긴다(비었으면 제한 없음).
    ///
    /// # Errors
    ///
    /// 숫자가 아닌 값이 들어 있으면 메시지.
    pub fn sync_from_texts(&mut self) -> Result<(), String> {
        self.spec.number_min = parse_optional(&self.number_min_text, "숫자 하한")?;
        self.spec.number_max = parse_optional(&self.number_max_text, "숫자 상한")?;
        self.spec.max_depth = match self.depth_text.trim() {
            "" => None,
            text => Some(
                text.parse::<usize>()
                    .map_err(|_| format!("최대 깊이는 0 이상의 정수여야 합니다: {text}"))?,
            ),
        };
        let limit_trimmed = self.limit_text.trim();
        if limit_trimmed.is_empty() {
            self.spec.result_limit = QuerySpec::default().result_limit;
        } else {
            self.spec.result_limit = limit_trimmed
                .parse::<usize>()
                .map_err(|_| format!("결과 상한은 정수여야 합니다: {}", self.limit_text))?;
            if self.spec.result_limit == 0 {
                return Err("결과 상한은 1 이상이어야 합니다".to_owned());
            }
        }
        Ok(())
    }

    /// 조건을 입력칸으로 되돌린다(불러오기 뒤).
    pub fn refresh_texts(&mut self) {
        self.number_min_text = self.spec.number_min.map(format_number).unwrap_or_default();
        self.number_max_text = self.spec.number_max.map(format_number).unwrap_or_default();
        self.depth_text = self
            .spec
            .max_depth
            .map(|depth| depth.to_string())
            .unwrap_or_default();
        self.limit_text = self.spec.result_limit.to_string();
    }

    /// 조건을 파일에 저장한다.
    ///
    /// # Errors
    ///
    /// 경로가 비었거나 쓰기가 실패하면 메시지.
    pub fn save_conditions(&mut self, path: &Path) -> Result<PathBuf, String> {
        if path.as_os_str().is_empty() {
            return Err("저장할 경로가 비어 있습니다".to_owned());
        }
        // 화면의 숫자·깊이·결과 상한 입력칸을 먼저 조건으로 옮긴다(예전에는
        // `spec.to_text()`만 저장해서 그 값들이 파일에서 사라졌다). 잘못된 값이면 저장하지 않는다.
        self.sync_from_texts()?;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("폴더를 만들지 못했다: {error}"))?;
        }
        std::fs::write(path, self.spec.to_text())
            .map_err(|error| format!("조건을 저장하지 못했다: {error}"))?;
        self.note = format!("조건을 저장했다: {}", path.display());
        Ok(path.to_path_buf())
    }

    /// 조건을 파일에서 읽는다.
    ///
    /// # Errors
    ///
    /// 파일 읽기·형식 오류.
    pub fn load_conditions(&mut self, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("조건 파일을 읽지 못했다: {error}"))?;
        self.spec = QuerySpec::from_text(&text).map_err(|error| error.to_string())?;
        self.refresh_texts();
        self.note = format!("조건을 불러왔다: {}", path.display());
        Ok(())
    }

    /// 내보내기 머리말에 쓰는 조건 요약.
    #[must_use]
    pub fn query_summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(name) = &self.spec.name
            && !name.text.is_empty()
        {
            parts.push(format!(
                "이름 {} \"{}\"{}",
                name.mode.label(),
                name.text,
                if name.case_sensitive {
                    " (대소문자 구분)"
                } else {
                    ""
                }
            ));
        }
        if let Some(value) = &self.spec.value
            && !value.text.is_empty()
        {
            parts.push(format!(
                "값 {} \"{}\"{}",
                value.mode.label(),
                value.text,
                if value.case_sensitive {
                    " (대소문자 구분)"
                } else {
                    ""
                }
            ));
        }
        if self.spec.value_kind != wcr_core::query::ValueKind::Any {
            parts.push(format!("값 종류 {}", self.spec.value_kind.label()));
        }
        if self.spec.number_min.is_some() || self.spec.number_max.is_some() {
            parts.push(format!(
                "숫자 범위 {}{}",
                self.spec
                    .number_min
                    .map(|value| format!("{value}"))
                    .unwrap_or_else(|| "-∞".to_owned()),
                self.spec
                    .number_max
                    .map(|value| format!(" ~ {value}"))
                    .unwrap_or_else(|| " ~ ∞".to_owned())
            ));
        }
        if let Some(depth) = self.spec.max_depth {
            parts.push(format!("최대 깊이 {depth}"));
        }
        parts.push(if self.spec.include_images {
            "이미지 내부 포함".to_owned()
        } else {
            "이미지 내부 제외".to_owned()
        });
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{ExportFormat, SearchPanel};
    use wcr_wz::testkit;

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        // 시각만으로는 병렬 테스트가 같은 폴더를 받아 서로의 픽스처를 지울 수 있다(맥 해상도 ~1µs).
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "wcr-search-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("fixture write");
        path
    }

    fn wait(panel: &mut SearchPanel) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while panel.is_running() {
            panel.poll();
            assert!(
                std::time::Instant::now() < deadline,
                "검색이 끝나지 않는다: {:?}",
                panel.error
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn searches_inside_unopened_images() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut panel = SearchPanel::default();
        panel.spec.name = Some(wcr_core::query::TextPattern::contains("name"));
        panel.start(&path, testkit::WZ_FILE_NAME).expect("start");
        wait(&mut panel);

        assert!(panel.error.is_none(), "{:?}", panel.error);
        assert!(
            panel
                .results
                .iter()
                .any(|hit| hit.name_path == "Mob.img/name"),
            "{:?}",
            panel.results
        );
        assert!(panel.total_images >= 2, "이미지 수 {}", panel.total_images);
        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn value_search_finds_korean_text_inside_image() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut panel = SearchPanel::default();
        panel.spec.value = Some(wcr_core::query::TextPattern::contains("달팽이"));
        panel.start(&path, testkit::WZ_FILE_NAME).expect("start");
        wait(&mut panel);
        assert!(
            panel
                .results
                .iter()
                .any(|hit| hit.name_path == "Mob.img/name" && hit.value == "달팽이"),
            "{:?}",
            panel.results
        );
        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn image_contents_can_be_excluded() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut panel = SearchPanel::default();
        panel.spec.name = Some(wcr_core::query::TextPattern::contains("name"));
        panel.spec.include_images = false;
        panel.start(&path, testkit::WZ_FILE_NAME).expect("start");
        wait(&mut panel);
        assert!(panel.results.is_empty(), "{:?}", panel.results);
        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn unconditional_query_is_rejected() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut panel = SearchPanel::default();
        assert!(panel.start(&path, testkit::WZ_FILE_NAME).is_err());
        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn invalid_regex_is_reported_before_running() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut panel = SearchPanel::default();
        panel.spec.name = Some(wcr_core::query::TextPattern::regex("(abc"));
        let error = panel.start(&path, testkit::WZ_FILE_NAME).expect_err("오류");
        assert!(error.contains("정규식"), "{error}");
        assert!(!panel.is_running());
        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn exports_txt_json_xml_and_saves_conditions() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let dir = path.parent().expect("parent").to_path_buf();
        let mut panel = SearchPanel::default();
        panel.spec.name = Some(wcr_core::query::TextPattern::contains("name"));
        panel.start(&path, testkit::WZ_FILE_NAME).expect("start");
        wait(&mut panel);

        for format in [ExportFormat::Txt, ExportFormat::Json, ExportFormat::Xml] {
            let written = panel.export(&dir, format).expect("export");
            assert!(written.is_file());
            assert_eq!(
                written.extension().and_then(|ext| ext.to_str()),
                Some(format.extension())
            );
        }

        let conditions = dir.join("query.wq");
        panel.save_conditions(&conditions).expect("save");
        let mut restored = SearchPanel::default();
        restored.load_conditions(&conditions).expect("load");
        assert_eq!(restored.spec, panel.spec);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn pagination_walks_results() {
        let mut panel = SearchPanel {
            results: (0..450)
                .map(|index| wcr_core::query::SearchHit {
                    name_path: format!("n{index}"),
                    indices: vec![index],
                    type_name: "int".to_owned(),
                    value: index.to_string(),
                })
                .collect(),
            ..SearchPanel::default()
        };
        assert_eq!(panel.page_count(), 3);
        assert_eq!(panel.page_slice().len(), 200);
        panel.next_page();
        panel.next_page();
        panel.next_page();
        assert_eq!(panel.page, 2);
        panel.prev_page();
        assert_eq!(panel.page, 1);
    }

    #[test]
    fn pagination_handles_zero_page_size_and_overflow() {
        let mut panel = SearchPanel {
            results: vec![wcr_core::query::SearchHit {
                name_path: "a".to_owned(),
                indices: vec![0],
                type_name: "int".to_owned(),
                value: "1".to_owned(),
            }],
            page_size: 0,
            page: usize::MAX,
            ..SearchPanel::default()
        };
        assert_eq!(panel.page_count(), 1);
        assert!(panel.page_slice().is_empty());
        panel.page = 0;
        assert_eq!(panel.page_slice().len(), 1);
    }

    #[test]
    fn walk_image_stops_all_siblings_immediately_on_cancel() {
        use std::sync::atomic::AtomicBool;
        use wcr_wz::WzNode;

        use crate::path::NodePath;

        // 5,000개 형제 노드 두 개(깊이 2)를 만들고 4,096번째 노드 직후 취소가 켜져도
        // 두 번째 형제 서브트리를 이어서 훑지 않는지 본다.
        let mut first_branch = WzNode::directory("branch0");
        for index in 0..4500 {
            first_branch.push(WzNode::int(format!("hit_{index}"), index));
        }
        let mut second_branch = WzNode::directory("branch1");
        for index in 0..4500 {
            second_branch.push(WzNode::int(format!("hit_{index}"), index));
        }
        let children = vec![first_branch, second_branch];
        let spec = wcr_core::query::QuerySpec {
            name: Some(wcr_core::query::TextPattern::contains("hit_")),
            ..wcr_core::query::QuerySpec::default()
        };
        let compiled = spec.compile().expect("compile");
        let (sender, _receiver) = std::sync::mpsc::channel();
        let mut collector = super::Collector::new(20_000);
        let cancel = AtomicBool::new(true);
        let mut nodes = 0usize;
        let stopped = super::walk_image(
            &children,
            &NodePath::root(),
            1,
            &compiled,
            &mut collector,
            &mut nodes,
            &sender,
            &cancel,
        );
        assert!(stopped);
        assert_eq!(nodes, 0, "초기 cancel이 켜져 있으면 즉시 멈춰야 한다");

        // 상한(4,096)에 도달해 dropped가 켜지면 나머지 형제 브랜치(g2)를 훑지 않고 즉시 반환한다.
        let mut branch_nodes = Vec::new();
        for group in 0..3 {
            let mut dir = WzNode::directory(format!("g{group}"));
            for idx in 0..3000 {
                dir.push(WzNode::int(format!("hit_{idx}"), idx));
            }
            branch_nodes.push(dir);
        }
        let mut collector3 = super::Collector::new(4096);
        let mut visited_limited = 0usize;
        let stopped3 = super::walk_image(
            &branch_nodes,
            &NodePath::root(),
            1,
            &compiled,
            &mut collector3,
            &mut visited_limited,
            &sender,
            &AtomicBool::new(false),
        );
        assert!(stopped3);
        assert!(visited_limited <= 4105, "visited={visited_limited}");
    }

    #[test]
    fn parse_optional_rejects_non_finite_and_empty_limit_resets_default() {
        assert!(super::parse_optional("NaN", "최소").is_err());
        assert!(super::parse_optional("inf", "최대").is_err());
        assert!(super::parse_optional("-inf", "최대").is_err());

        let mut panel = SearchPanel::default();
        panel.spec.name = Some(wcr_core::query::TextPattern::contains("a"));
        panel.spec.result_limit = 7;
        panel.limit_text.clear();
        panel.sync_from_texts().expect("동기화");
        assert_eq!(
            panel.spec.result_limit,
            wcr_core::query::QuerySpec::default().result_limit
        );
    }

    #[test]
    fn walk_container_stops_recursion_at_max_depth() {
        use std::sync::atomic::AtomicBool;
        use wcr_core::query::{QuerySpec, TextPattern};
        use wcr_wz::WzNode;

        let mut root = WzNode::directory("Root.wz");
        let mut lvl1 = WzNode::directory("lvl1");
        let mut lvl2 = WzNode::directory("lvl2");
        lvl2.push(WzNode::int("deep", 42));
        lvl1.push(lvl2);
        root.push(lvl1);

        let spec = QuerySpec {
            name: Some(TextPattern::contains("lvl")),
            max_depth: Some(1),
            ..QuerySpec::default()
        };
        let compiled = spec.compile().expect("compile");
        let (sender, _receiver) = std::sync::mpsc::channel();
        let mut collector = super::Collector::new(100);
        let mut images = Vec::new();
        let mut nodes = 0;
        let cancel = AtomicBool::new(false);
        let stopped = super::walk_container(
            &root,
            &crate::path::NodePath::root(),
            0,
            &compiled,
            &mut collector,
            &mut images,
            &mut nodes,
            &sender,
            &cancel,
        );
        assert!(!stopped);
        // depth 0(root) + depth 1(lvl1)까지만 방문하고 lvl2·deep은 훑지 않는다.
        assert_eq!(nodes, 2);
        assert_eq!(collector.results.len(), 1);
        assert_eq!(collector.results[0].name_path, "lvl1");
    }

    #[test]
    fn reset_for_document_clears_results_and_errors() {
        let mut panel = SearchPanel {
            truncated: true,
            failed_images: 2,
            scanned_images: 5,
            total_images: 10,
            scanned_nodes: 99,
            error: Some("오류".to_owned()),
            note: "이전 결과".to_owned(),
            page: 3,
            ..SearchPanel::default()
        };
        panel.results.push(wcr_core::query::SearchHit {
            name_path: "a".to_owned(),
            indices: vec![0],
            type_name: "Int".to_owned(),
            value: "1".to_owned(),
        });

        panel.reset_for_document();
        assert!(panel.results.is_empty());
        assert!(panel.error.is_none());
        assert!(!panel.truncated);
        assert_eq!(panel.page, 0);
        assert_eq!(panel.scanned_nodes, 0);
    }
}
