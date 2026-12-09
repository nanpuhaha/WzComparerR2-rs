//! 열린 문서 모델: WZ 패키지 · 폴더 레이아웃 · `.ms` 컨테이너를 한 화면에서 다룬다.
//!
//! # 왜 감싸는가
//!
//! `WzPackage`와 `MsFile`은 같은 `WzNode` 트리를 쓰지만 이미지 여는 함수가 다르고
//! (`WzPackage::open_image` / `MsFile::open_image`), 이미지 내용은 **트리에 미리 들어 있지 않다**
//! (원본도 필요할 때 `Wz_Image`를 연다). 그래서 이 모듈이
//!
//! * 컨테이너 트리(`root`)와 **지연해서 연 이미지**(`images`)를 함께 들고,
//! * UI가 쓰는 `NodePath`(중복 이름 구분)로 노드를 찾고,
//! * 이미지 열기 실패를 **그 항목에만** 남긴다(앱 전체를 죽이지 않는다).
//!
//! 이미지 경계를 넘는 UOL 해석은 `WzPackage::resolve_uol`(WZ-11)이 맡고, `.ms`는 이미지 안에서
//! `WzImage`의 노드 트리로 해석한 뒤 경로에 이미지 이름을 되붙인다.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use wcr_wz::{
    FolderOptions, MsFile, WzCanvas, WzImage, WzNode, WzPackage, WzSound, WzValue,
    node::UolResolution,
};

use crate::path::NodePath;

/// UOL 사슬을 따라가는 최대 횟수(원본 `HandleUol` 호출부와 같은 여유값).
pub const MAX_UOL_HOPS: usize = 16;

/// 열어 둔 이미지의 기본 상한(개수).
pub const DEFAULT_IMAGE_CACHE_COUNT: usize = 64;
/// 열어 둔 이미지의 기본 상한(추정 바이트).
///
/// 이미지 하나가 노드 수십만 개를 담을 수 있어(실측 `QuestData` 이미지들) 개수만으로는
/// 메모리를 제한할 수 없다. `WzImage::compressed_size` + 노드 인라인 크기(`size_of::<WzNode>()`)
/// + 힙 버퍼 용량으로 어림한다.
pub const DEFAULT_IMAGE_CACHE_BYTES: usize = 256 * 1024 * 1024;

/// 이미지 캐시 상한.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageBudget {
    /// 최대 이미지 개수.
    pub max_images: usize,
    /// 최대 추정 바이트.
    pub max_bytes: usize,
}

impl Default for ImageBudget {
    fn default() -> Self {
        Self {
            max_images: DEFAULT_IMAGE_CACHE_COUNT,
            max_bytes: DEFAULT_IMAGE_CACHE_BYTES,
        }
    }
}

/// LRU 캐시에 담긴 이미지 하나.
#[derive(Debug)]
struct CachedImage {
    image: WzImage,
    bytes: usize,
    /// 마지막으로 쓴 순서(클수록 최근).
    last_used: u64,
}

/// 연 문서의 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    /// 단일 `.wz` 파일.
    Wz,
    /// 폴더 레이아웃(`loadWzAsFolder`).
    Folder,
    /// `.ms` 컨테이너.
    Ms,
}

impl DocumentKind {
    /// 상태 표시줄에 쓰는 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Wz => "WZ 파일",
            Self::Folder => "폴더 WZ",
            Self::Ms => "MS 파일",
        }
    }
}

/// UOL 노드 하나의 해석 결과(UI 표시용).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UolInfo {
    /// UOL 원문(예: `../Item.img/dup`).
    pub source: String,
    /// 사람이 읽는 해석 상태.
    pub status: String,
    /// 해석된 경로(계산됐으면 실패해도 채운다).
    pub target: Option<String>,
    /// 해석된 대상의 값 요약(열어 볼 수 있었을 때만).
    pub target_summary: Option<String>,
    /// 트리 밖(이미지·패키지 경계 밖)을 가리키는가.
    pub escaped: bool,
}

/// 열린 문서 하나.
#[derive(Debug)]
pub struct Document {
    kind: DocumentKind,
    path: PathBuf,
    title: String,
    source: Source,
    /// 이미지 노드 경로 키 → 열린 이미지(LRU).
    images: HashMap<String, CachedImage>,
    /// 이미지 노드 경로 키 → 열기 실패 메시지(다시 시도하지 않는다).
    errors: HashMap<String, String>,
    /// LRU 시계.
    image_clock: u64,
    /// 열어 둔 이미지의 추정 바이트 합.
    image_bytes: usize,
    /// 캐시 상한.
    image_budget: ImageBudget,
    /// 축출하면 안 되는 키(펼쳐 둔 이미지·선택 경로의 조상 등).
    pinned: HashSet<String>,
    /// 내용(열린 이미지·축출)이 바뀔 때마다 증가한다. 트리 평탄화 캐시가 이 값을 본다.
    revision: u64,
}

/// 실제 컨테이너.
#[derive(Debug)]
enum Source {
    Package(WzPackage),
    Ms(MsFile),
}

impl Document {
    /// 경로 하나를 열어 문서로 만든다.
    ///
    /// * 디렉터리 → 폴더 레이아웃(WZ-01 `open_folder`)
    /// * 확장자가 `.ms` → MS 컨테이너(WZ-10)
    /// * 그 밖 → 단일 `.wz`(PKG1/PKG2 KMST1208)
    ///
    /// # Errors
    ///
    /// 파일을 열 수 없거나 형식을 알 수 없으면 사람이 읽는 메시지로 돌려준다.
    pub fn open(path: &Path) -> Result<Self, String> {
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());

        if path.is_dir() {
            let package = WzPackage::open_folder(path, FolderOptions::default())
                .map_err(|err| format!("폴더 WZ를 열지 못했다: {err}"))?;
            return Ok(Self {
                kind: DocumentKind::Folder,
                path: path.to_path_buf(),
                title: format!("{file_name} (폴더)"),
                source: Source::Package(package),
                images: HashMap::new(),
                errors: HashMap::new(),
                image_clock: 0,
                image_bytes: 0,
                image_budget: ImageBudget::default(),
                pinned: HashSet::new(),
                revision: 0,
            });
        }

        let is_ms = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("ms"));
        if is_ms {
            let file = MsFile::open(path).map_err(|err| format!("MS 파일을 열지 못했다: {err}"))?;
            return Ok(Self {
                kind: DocumentKind::Ms,
                path: path.to_path_buf(),
                title: file_name,
                source: Source::Ms(file),
                images: HashMap::new(),
                errors: HashMap::new(),
                image_clock: 0,
                image_bytes: 0,
                image_budget: ImageBudget::default(),
                pinned: HashSet::new(),
                revision: 0,
            });
        }

        let package =
            WzPackage::open(path).map_err(|err| format!("WZ 파일을 열지 못했다: {err}"))?;
        Ok(Self {
            kind: DocumentKind::Wz,
            path: path.to_path_buf(),
            title: file_name,
            source: Source::Package(package),
            images: HashMap::new(),
            errors: HashMap::new(),
            image_clock: 0,
            image_bytes: 0,
            image_budget: ImageBudget::default(),
            pinned: HashSet::new(),
            revision: 0,
        })
    }

    /// 문서 종류.
    #[must_use]
    pub const fn kind(&self) -> DocumentKind {
        self.kind
    }

    /// 원본 경로.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 표시 이름(파일/폴더 이름).
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// 컨테이너 루트 노드.
    #[must_use]
    pub fn root(&self) -> &WzNode {
        match &self.source {
            Source::Package(package) => &package.root,
            Source::Ms(file) => &file.root,
        }
    }

    /// 문서 버전 문자열(WZ는 `wz_version`, `.ms`는 컨테이너 버전). 없으면 빈 문자열.
    #[must_use]
    pub fn version_string(&self) -> String {
        match &self.source {
            Source::Package(package) => package
                .header
                .wz_version
                .map(|version| version.to_string())
                .unwrap_or_default(),
            Source::Ms(file) => format!("MS v{}", file.header.file_version),
        }
    }

    /// 병합·폴더 연결 과정의 경고(없으면 빈 목록).
    #[must_use]
    pub fn warnings(&self) -> &[String] {
        match &self.source {
            Source::Package(package) => &package.warnings,
            Source::Ms(_) => &[],
        }
    }

    /// 지금 열려 있는 이미지 수.
    #[must_use]
    pub fn opened_image_count(&self) -> usize {
        self.images.len()
    }

    /// 이미지 캐시 상태 `(개수, 추정 바이트)`.
    #[must_use]
    pub fn image_cache_stats(&self) -> (usize, usize) {
        (self.images.len(), self.image_bytes)
    }

    /// 내용 리비전(이미지를 열거나 축출하면 증가).
    ///
    /// UI는 이 값이 바뀌면 평탄화·표시 캐시를 다시 만든다.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 테스트 전용: 내용 리비전을 올린다(무관한 이미지 펼침·LRU 축출과 같은 효과).
    #[cfg(test)]
    pub(crate) fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// 현재 이미지 캐시 상한.
    #[must_use]
    pub fn image_budget(&self) -> ImageBudget {
        self.image_budget
    }

    /// 이미지 캐시 상한을 바꾼다(백그라운드 검색은 작게 잡는다).
    pub fn set_image_budget(&mut self, budget: ImageBudget) {
        self.image_budget = budget;
        self.evict_images(None);
    }

    /// 축출하면 안 되는 키를 지정한다(펼쳐 둔 이미지·선택 경로).
    ///
    /// 고정이 **풀린** 이미지가 남아 상한을 넘기면 여기서 바로 축출한다. 예전에는 고정을 풀어도
    /// 다음 이미지를 열 때까지 상한을 넘긴 채로 남았다(모두 접기 직후가 그 상태다).
    pub fn set_pinned(&mut self, keys: impl IntoIterator<Item = String>) {
        self.pinned = keys.into_iter().collect();
        self.evict_images(None);
    }

    /// 고정되지 않은 이미지를 모두 놓아준다(백그라운드 순회가 이미지마다 부른다).
    pub fn release_images(&mut self) {
        if self.images.is_empty() {
            return;
        }
        let pinned = &self.pinned;
        let before = self.images.len();
        self.images.retain(|key, _| pinned.contains(key));
        if self.images.len() != before {
            self.recount_image_bytes();
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// 캐시 상한을 넘으면 오래 안 쓴 것부터 버린다(고정된 키는 건너뛴다).
    ///
    /// `keep`(방금 연 키)는 절대 버리지 않는다 — 상한이 0이어도 `ensure_open` 직후의 이미지는
    /// 살아 있어야 호출자가 자식을 읽을 수 있다.
    fn evict_images(&mut self, keep: Option<&str>) {
        if self.images.len() <= self.image_budget.max_images
            && self.image_bytes <= self.image_budget.max_bytes
        {
            return;
        }
        let mut removable: Vec<(u64, String)> = self
            .images
            .iter()
            .filter(|(key, _)| !self.pinned.contains(*key) && Some(key.as_str()) != keep)
            .map(|(key, cached)| (cached.last_used, key.clone()))
            .collect();
        removable.sort_unstable();
        let mut evicted = false;
        for (_, key) in removable {
            if self.images.len() <= self.image_budget.max_images
                && self.image_bytes <= self.image_budget.max_bytes
            {
                break;
            }
            if let Some(cached) = self.images.remove(&key) {
                self.image_bytes = self.image_bytes.saturating_sub(cached.bytes);
                evicted = true;
            }
        }
        if evicted {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    fn recount_image_bytes(&mut self) {
        self.image_bytes = self.images.values().map(|cached| cached.bytes).sum();
    }

    /// 경로가 가리키는 노드(이미지 안쪽은 **열려 있어야** 보인다).
    #[must_use]
    pub fn node(&self, path: &NodePath) -> Option<&WzNode> {
        let mut current = self.root();
        let mut depth = 0;
        for step in path.steps() {
            let child = current.children.get(step.index)?;
            if child.name != step.name {
                return None;
            }
            depth += 1;
            if depth == path.len() {
                return Some(child);
            }
            current = match &child.value {
                WzValue::Image(_) | WzValue::MsImage(_) => {
                    &self.images.get(&path.prefix(depth).key())?.image.root
                }
                _ => child,
            };
        }
        Some(self.root())
    }

    /// 노드의 자식 목록(이미지 노드면 **연 경우에만** 안쪽 목록).
    #[must_use]
    pub fn children(&self, path: &NodePath) -> Option<&[WzNode]> {
        let node = self.node(path)?;
        match &node.value {
            WzValue::Image(_) | WzValue::MsImage(_) => self
                .images
                .get(&path.key())
                .map(|cached| cached.image.root.children.as_slice()),
            _ => Some(node.children.as_slice()),
        }
    }

    /// 이미지 노드가 이미 열렸는가.
    #[must_use]
    pub fn is_open(&self, path: &NodePath) -> bool {
        self.images.contains_key(&path.key())
    }

    /// 지금 열려 있는 이미지 키(`NodePath::key`)들.
    ///
    /// 상태 검사·정형 검증(`tests/formal_state_model.rs`)이 캐시 내용을 직접 본다.
    pub fn open_image_keys(&self) -> impl Iterator<Item = &str> {
        self.images.keys().map(String::as_str)
    }

    /// 축출·해제에서 지켜야 하는 키(`NodePath::key`)들 — [`Document::set_pinned`]이 넣은 그대로다.
    ///
    /// "고정된 이미지는 축출되지 않는다"를 코드 밖에서 확인할 수 있게 열어 둔다.
    pub fn pinned_keys(&self) -> impl Iterator<Item = &str> {
        self.pinned.iter().map(String::as_str)
    }

    /// 노드가 이미지(또는 MS 이미지) 노드인가.
    #[must_use]
    pub fn is_image_node(&self, path: &NodePath) -> bool {
        self.node(path)
            .is_some_and(|node| matches!(node.value, WzValue::Image(_) | WzValue::MsImage(_)))
    }

    /// 이미지 노드라면 열어 둔다. 이미 열었거나 이미지가 아니면 아무 것도 하지 않는다.
    ///
    /// # Errors
    ///
    /// 노드가 없거나, img 파싱(체크섬·암호·압축)이 실패하면 메시지를 돌려준다.
    /// 실패는 그 경로에 기록되어 다음 호출에서 다시 무거운 파싱을 시도하지 않는다.
    pub fn ensure_open(&mut self, path: &NodePath) -> Result<(), String> {
        let key = path.key();
        if let Some(cached) = self.images.get_mut(&key) {
            self.image_clock = self.image_clock.wrapping_add(1);
            cached.last_used = self.image_clock;
            return Ok(());
        }
        if let Some(message) = self.errors.get(&key) {
            return Err(message.clone());
        }

        let Some(node) = self.node(path) else {
            return Err("노드를 찾을 수 없다".to_owned());
        };
        if !matches!(node.value, WzValue::Image(_) | WzValue::MsImage(_)) {
            return Ok(());
        }

        let opened = match &self.source {
            Source::Package(package) => package.open_image(node),
            Source::Ms(file) => file.open_image(node),
        };
        match opened {
            Ok(image) => {
                let bytes = image_estimate(&image);
                self.image_clock = self.image_clock.wrapping_add(1);
                self.images.insert(
                    key.clone(),
                    CachedImage {
                        image,
                        bytes,
                        last_used: self.image_clock,
                    },
                );
                self.image_bytes = self.image_bytes.saturating_add(bytes);
                self.revision = self.revision.wrapping_add(1);
                self.evict_images(Some(&key));
                Ok(())
            }
            Err(err) => {
                let message = format!("이미지를 열지 못했다: {err}");
                self.errors.insert(key, message.clone());
                self.revision = self.revision.wrapping_add(1);
                Err(message)
            }
        }
    }

    /// 그 이미지 노드에서 열기 실패가 기록됐는가.
    #[must_use]
    pub fn image_error(&self, path: &NodePath) -> Option<&str> {
        self.errors.get(&path.key()).map(String::as_str)
    }

    /// 경로가 속한 가장 가까운 이미지 노드와 그 안쪽 경로.
    ///
    /// 이미지가 아직 안 열렸으면 그 이미지까지만 돌려주고 안쪽 경로는 비운다(더 깊은 노드는
    /// 열기 전에는 존재하지 않는다).
    #[must_use]
    pub fn image_ancestor(&self, path: &NodePath) -> Option<(NodePath, NodePath)> {
        let mut current = self.root();
        let mut prefix = NodePath::root();
        let mut found: Option<(NodePath, usize)> = None;

        for (position, step) in path.steps().enumerate() {
            let Some(child) = current.children.get(step.index) else {
                break;
            };
            if child.name != step.name {
                break;
            }
            prefix = prefix.join(step.index, child.name.clone());
            if matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_)) {
                found = Some((prefix.clone(), position + 1));
                let Some(cached) = self.images.get(&prefix.key()) else {
                    break;
                };
                current = &cached.image.root;
            } else {
                current = child;
            }
        }

        let (image_path, depth) = found?;
        Some((image_path.clone(), path.suffix(depth)))
    }

    /// 경로가 속한 이미지를 열어 돌려준다.
    ///
    /// # Errors
    ///
    /// 경로가 이미지 안이 아니거나, 이미지를 열지 못하면 메시지를 돌려준다.
    pub fn open_image_for(&mut self, path: &NodePath) -> Result<&WzImage, String> {
        let (image_path, _) = self
            .image_ancestor(path)
            .ok_or_else(|| "이미지 노드가 아니다".to_owned())?;
        self.ensure_open(&image_path)?;
        self.images
            .get(&image_path.key())
            .map(|cached| &cached.image)
            .ok_or_else(|| "이미지를 열지 못했다".to_owned())
    }

    /// UOL 노드를 해석한다(이미지·패키지 경계 포함).
    ///
    /// # Errors
    ///
    /// 노드가 없거나 UOL이 아니거나, 지나가는 이미지를 열지 못하면 실패한다.
    pub fn resolve_uol(&mut self, path: &NodePath) -> Result<UolInfo, String> {
        let source_text = match self.node(path).map(|node| node.value.clone()) {
            Some(WzValue::Uol(target)) => target,
            Some(other) => return Err(format!("UOL 노드가 아니다({})", other.type_name())),
            None => return Err("노드를 찾을 수 없다".to_owned()),
        };

        let ancestor = self.image_ancestor(path);
        let is_ms = matches!(self.source, Source::Ms(_));

        let resolution: UolResolution = if is_ms {
            let leading_slash_inside_image = source_text.starts_with('/')
                && matches!(ancestor, Some((_, ref inner)) if !inner.is_empty());
            if leading_slash_inside_image {
                if let Some((image_path, inner)) = ancestor {
                    self.ensure_open(&image_path)?;
                    let inner_names = inner.name_path();
                    let inner_resolution = {
                        let cached = self
                            .images
                            .get(&image_path.key())
                            .ok_or_else(|| "이미지를 열지 못했다".to_owned())?;
                        cached.image.root.resolve_uol(&inner_names, MAX_UOL_HOPS)
                    };
                    match inner_resolution {
                        UolResolution::Escaped => self.resolve_ms_uol_chain(path, &source_text)?,
                        other => prefix_image_resolution(other, &image_path),
                    }
                } else {
                    self.resolve_ms_uol_chain(path, &source_text)?
                }
            } else {
                self.resolve_ms_uol_chain(path, &source_text)?
            }
        } else {
            match &self.source {
                Source::Package(package) => package
                    .resolve_uol(&path.name_path(), MAX_UOL_HOPS)
                    .map_err(|err| format!("UOL 해석 실패: {err}"))?,
                Source::Ms(_) => return Err("문서 종류가 맞지 않는다".to_owned()),
            }
        };

        let mut info = UolInfo {
            source: source_text,
            ..UolInfo::default()
        };
        match resolution {
            UolResolution::Found(target) => {
                info.status = "해석됨".to_owned();
                info.target_summary = self.summary_at_name_path(&target);
                info.target = Some(target);
            }
            UolResolution::Missing(target) => {
                info.status = "대상 노드가 없다".to_owned();
                info.target = Some(target);
            }
            UolResolution::Cycle(target) => {
                info.status = "순환 참조".to_owned();
                info.target = Some(target);
            }
            UolResolution::NotAUol(target) => {
                info.status = "UOL이 아닌 노드를 가리킨다".to_owned();
                info.target = Some(target);
            }
            UolResolution::Escaped => {
                info.status = "트리 밖 참조 (이미지·패키지 경계를 벗어남)".to_owned();
                info.escaped = true;
            }
        }
        Ok(info)
    }

    /// 이름 경로의 노드 값 요약(없으면 `None`). 지나가는 이미지는 열어 둔다.
    ///
    /// 이름 경로에는 색인이 없으므로 중복 이름은 원본과 같이 **마지막 것**을 고른다
    /// ([`WzNode::find_last`] 규약).
    fn summary_at_name_path(&mut self, name_path: &str) -> Option<String> {
        let prefix = self.open_name_path(name_path).ok().flatten()?;
        self.node(&prefix)
            .map(|node| wcr_core::compare::summary(&node.value))
    }

    /// 이름 경로를 따라 노드를 찾고, 지나가는 이미지는 열어 둔다.
    fn open_name_path(&mut self, name_path: &str) -> Result<Option<NodePath>, String> {
        let mut prefix = NodePath::root();
        for segment in name_path.split('/').filter(|segment| !segment.is_empty()) {
            // `children()`을 쓴다 — 이미지 노드면 열린 이미지의 자식 목록이 곧 다음 단계다.
            let Some(children) = self.children(&prefix) else {
                return Ok(None);
            };
            let Some(index) = children.iter().rposition(|child| child.name == segment) else {
                return Ok(None);
            };
            let Some(name) = children.get(index).map(|child| child.name.clone()) else {
                return Ok(None);
            };
            prefix = prefix.join(index, name);
            let is_image = self.node(&prefix).is_some_and(|child| {
                matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_))
            });
            if is_image {
                self.ensure_open(&prefix)?;
            }
        }
        Ok(Some(prefix))
    }

    /// `.ms` 문서에서 이미지 내부·경계 밖 UOL 체인을 부모 깊이를 유지한 채 다단계로 추적한다.
    fn resolve_ms_uol_chain(
        &mut self,
        start_path: &NodePath,
        source_text: &str,
    ) -> Result<UolResolution, String> {
        let mut visited: HashSet<String> = HashSet::new();
        visited.insert(start_path.name_path());
        let mut current_parent = start_path
            .parent()
            .map(|parent| parent.name_path())
            .unwrap_or_default();
        let mut current_uol = source_text.to_owned();

        for _ in 0..=MAX_UOL_HOPS {
            let Some(target) = WzNode::normalize_path(&current_parent, &current_uol) else {
                return Ok(UolResolution::Escaped);
            };
            if target.is_empty() {
                return Ok(UolResolution::Found(String::new()));
            }
            let Some(target_node_path) = self.open_name_path(&target)? else {
                return Ok(UolResolution::Missing(target));
            };
            let value = self.node(&target_node_path).map(|node| node.value.clone());
            match value {
                Some(WzValue::Uol(next_uol)) => {
                    if !visited.insert(target.clone()) {
                        return Ok(UolResolution::Cycle(target));
                    }
                    current_parent = target
                        .rsplit_once('/')
                        .map_or(String::new(), |(parent, _)| parent.to_owned());
                    current_uol = next_uol;
                }
                Some(_) => return Ok(UolResolution::Found(target)),
                None => return Ok(UolResolution::Missing(target)),
            }
        }
        Ok(UolResolution::Cycle(current_parent))
    }

    /// 지금 보이는(열린) 노드들의 경로(전위 순회, `limit`개까지).
    #[must_use]
    pub fn collect_paths(&self, limit: usize) -> Vec<NodePath> {
        let mut out = Vec::new();
        self.collect_into(&mut out, &NodePath::root(), limit);
        out
    }

    /// 열지 않은 이미지를 건드리지 않고, 자식이 있는 컨테이너 디렉터리 경로만 모은다(`expand_all`용).
    #[must_use]
    pub fn collect_container_paths(&self, limit: usize) -> Vec<NodePath> {
        let mut out = Vec::new();
        self.collect_containers_into(&mut out, self.root(), &NodePath::root(), limit);
        out
    }

    fn collect_containers_into(
        &self,
        out: &mut Vec<NodePath>,
        node: &WzNode,
        path: &NodePath,
        limit: usize,
    ) {
        if out.len() >= limit {
            return;
        }
        let children = if matches!(node.value, WzValue::Image(_) | WzValue::MsImage(_)) {
            let Some(cached) = self.images.get(&path.key()) else {
                return;
            };
            cached.image.root.children.as_slice()
        } else {
            if node.children.is_empty() {
                return;
            }
            out.push(path.clone());
            node.children.as_slice()
        };
        for (index, child) in children.iter().enumerate() {
            if out.len() >= limit {
                break;
            }
            if matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_))
                || !child.children.is_empty()
            {
                let child_path = path.join(index, child.name.clone());
                self.collect_containers_into(out, child, &child_path, limit);
            }
        }
    }

    fn collect_into(&self, out: &mut Vec<NodePath>, path: &NodePath, limit: usize) {
        if out.len() >= limit {
            return;
        }
        out.push(path.clone());
        let Some(children) = self.children(path) else {
            return;
        };
        for (index, child) in children.iter().enumerate() {
            let child_path = path.join(index, child.name.clone());
            self.collect_into(out, &child_path, limit);
        }
    }

    /// 노드 하나의 값이 캔버스면 그 메타데이터를 복사해 온다.
    #[must_use]
    pub fn canvas_at(&self, path: &NodePath) -> Option<WzCanvas> {
        match self.node(path).map(|node| &node.value) {
            Some(WzValue::Canvas(canvas)) => Some(canvas.clone()),
            _ => None,
        }
    }

    /// 노드 하나의 값이 사운드면 그 메타데이터를 복사해 온다.
    #[must_use]
    pub fn sound_at(&self, path: &NodePath) -> Option<WzSound> {
        match self.node(path).map(|node| &node.value) {
            Some(WzValue::Sound(sound)) => Some(sound.clone()),
            _ => None,
        }
    }

    /// 이름 경로(`A/B/C.img` 또는 이미 열린 이미지 안쪽 `A/B/C.img/inner`)로 노드를 찾는다.
    ///
    /// MapRender(MAP-02)가 스프라이트 참조(`Map/Back/x.img/back/0`)를 풀 때 쓴다.
    #[must_use]
    pub fn node_by_path(&self, path: &str) -> Option<&WzNode> {
        let trimmed = path.trim_matches('/');
        if trimmed.is_empty() {
            return Some(self.root());
        }
        let mut current = self.root();
        let mut current_path = NodePath::root();
        for segment in trimmed.split('/').filter(|part| !part.is_empty()) {
            let children = if matches!(current.value, WzValue::Image(_) | WzValue::MsImage(_)) {
                self.images
                    .get(&current_path.key())?
                    .image
                    .root
                    .children
                    .as_slice()
            } else {
                current.children.as_slice()
            };
            let (index, child) = children
                .iter()
                .enumerate()
                .rfind(|(_, child)| child.name == segment)?;
            current_path = current_path.join(index, child.name.clone());
            current = child;
        }
        Some(current)
    }

    /// 경로가 이미지 노드일 때 그 `.img`를 **LRU 캐시를 거치지 않고** 연다.
    ///
    /// 맵 한 장은 그림 수천 개를 쓰므로 캐시(기본 64개)를 돌려 쓰면 매 프레임 다시 푼다.
    /// 그래서 맵 해석기는 자기 캐시(`maprender::SpriteCache`)를 두고 이 함수로 읽는다.
    ///
    /// # Errors
    ///
    /// 노드가 없거나 이미지가 아니거나, img 파싱이 실패하면 메시지를 돌려준다.
    pub fn open_image_by_path(&self, path: &str) -> Result<WzImage, String> {
        let node = self
            .node_by_path(path)
            .ok_or_else(|| format!("노드를 찾을 수 없다: {path}"))?;
        if !matches!(node.value, WzValue::Image(_) | WzValue::MsImage(_)) {
            return Err(format!("이미지 노드가 아니다: {path}"));
        }
        match &self.source {
            Source::Package(package) => package.open_image(node),
            Source::Ms(file) => file.open_image(node),
        }
        .map_err(|err| format!("이미지를 열지 못했다({path}): {err}"))
    }
}

/// 열린 이미지 하나의 메모리 어림값(압축 크기 + 노드 인라인 크기 + 힙 버퍼).
fn image_estimate(image: &WzImage) -> usize {
    let inline = std::mem::size_of::<WzNode>();
    let mut total = (image.compressed_size as usize).saturating_add(inline);
    let mut stack = vec![&image.root];
    while let Some(node) = stack.pop() {
        total = total
            .saturating_add(node.name.capacity())
            .saturating_add(node.children.capacity().saturating_mul(inline));
        let payload = match &node.value {
            WzValue::String(text) | WzValue::Uol(text) | WzValue::Lua(text) => text.capacity(),
            WzValue::Raw(bytes) => bytes.capacity(),
            WzValue::Convex { points } => points
                .capacity()
                .saturating_mul(std::mem::size_of::<(i32, i32)>()),
            WzValue::Pixels { data, .. } => data.capacity(),
            _ => 0,
        };
        total = total.saturating_add(payload);
        stack.extend(node.children.iter());
    }
    total
}

/// 이미지 안에서 해석한 상대 경로에 이미지 노드 경로를 되붙인다.
fn prefix_image_resolution(resolution: UolResolution, image_path: &NodePath) -> UolResolution {
    let prefix = image_path.name_path();
    let join = |inner: &str| {
        if inner.is_empty() {
            prefix.clone()
        } else {
            format!("{prefix}/{inner}")
        }
    };
    match resolution {
        UolResolution::Found(inner) => UolResolution::Found(join(&inner)),
        UolResolution::Missing(inner) => UolResolution::Missing(join(&inner)),
        UolResolution::Cycle(inner) => UolResolution::Cycle(join(&inner)),
        UolResolution::NotAUol(inner) => UolResolution::NotAUol(join(&inner)),
        UolResolution::Escaped => UolResolution::Escaped,
    }
}

#[cfg(test)]
mod tests {
    use super::Document;
    use crate::path::NodePath;
    use wcr_wz::testkit;

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        // 시각(나노초)만으로는 병렬로 도는 테스트들이 같은 값을 받을 수 있다(맥 시계 해상도가
        // ~1µs라 `cargo test` 스레드 둘이 같은 눈금에 걸린다). 그때는 같은 폴더를 함께 쓰다
        // 한쪽의 `remove_dir_all`이 다른 쪽 픽스처를 지워 `0바이트` 파일이 된다(CI 실패).
        // 프로세스 안에서 절대 겹치지 않게 카운터를 섞는다.
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "wcr-app-doc-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("fixture write");
        path
    }

    fn mob_image_path(document: &Document) -> NodePath {
        let root = document.root();
        let index = root
            .children
            .iter()
            .position(|child| child.name == "Mob.img")
            .expect("Mob.img");
        NodePath::root().join(index, "Mob.img")
    }

    #[test]
    fn opens_wz_and_resolves_image_children() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut document = Document::open(&path).expect("open WZ");
        let mob = mob_image_path(&document);

        assert!(
            document.children(&mob).is_none(),
            "열기 전에는 안이 보이지 않는다"
        );
        document.ensure_open(&mob).expect("이미지 열기");
        assert!(!document.children(&mob).unwrap_or_default().is_empty());

        let dup_nodes = document
            .children(&mob)
            .expect("자식")
            .iter()
            .filter(|node| node.name == "dup")
            .count();
        assert_eq!(dup_nodes, 2, "중복 이름 두 개가 그대로 보인다");

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn image_cache_evicts_least_recently_used_and_respects_pins() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut document = Document::open(&path).expect("open WZ");
        document.set_image_budget(super::ImageBudget {
            max_images: 1,
            max_bytes: usize::MAX,
        });

        let mob = mob_image_path(&document);
        let item = {
            let root = document.root();
            let index = root
                .children
                .iter()
                .position(|child| child.name == "Item.img")
                .expect("Item.img");
            NodePath::root().join(index, "Item.img")
        };

        document.ensure_open(&mob).expect("Mob.img");
        assert_eq!(document.opened_image_count(), 1);
        let first_revision = document.revision();

        // 두 번째 이미지를 열면 상한(1개) 때문에 먼저 연 것이 밀려난다.
        document.ensure_open(&item).expect("Item.img");
        assert_eq!(document.opened_image_count(), 1);
        assert!(!document.is_open(&mob));
        assert!(document.is_open(&item));
        assert!(document.revision() > first_revision);

        // 펼쳐 둔 이미지는 축출하지 않는다(화면이 접히면 안 된다).
        document.set_pinned([mob.key()]);
        document.ensure_open(&mob).expect("Mob.img 다시");
        assert!(document.is_open(&mob), "고정된 이미지는 축출되지 않는다");
        assert!(!document.is_open(&item), "고정되지 않은 쪽이 밀려난다");
        assert_eq!(document.opened_image_count(), 1);

        // 고정되지 않은 것만 놓아준다(검색 워커가 이미지마다 부른다).
        document.release_images();
        assert_eq!(document.opened_image_count(), 1);
        assert!(document.is_open(&mob));

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    /// 모두 접기처럼 고정이 한꺼번에 풀리면, 다음 이미지를 열 때까지 기다리지 않고
    /// 지금 상한까지 축출한다(정형 검증 `[Toggle(0), Toggle(1), Budget(1), CollapseAll]` 반례).
    #[test]
    fn unpinning_evicts_back_to_the_budget() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut document = Document::open(&path).expect("open WZ");
        document.set_image_budget(super::ImageBudget {
            max_images: 1,
            max_bytes: usize::MAX,
        });

        let mob = mob_image_path(&document);
        let item = {
            let root = document.root();
            let index = root
                .children
                .iter()
                .position(|child| child.name == "Item.img")
                .expect("Item.img");
            NodePath::root().join(index, "Item.img")
        };

        // 둘 다 고정하면 상한(1)을 넘어도 남는다. 그게 "펼친 이미지는 접히지 않는다"의 뜻이다.
        document.set_pinned([mob.key(), item.key()]);
        document.ensure_open(&mob).expect("Mob.img");
        document.ensure_open(&item).expect("Item.img");
        assert_eq!(document.opened_image_count(), 2);

        // 고정이 풀리면(모두 접기) 더 이상 지킬 이유가 없으므로 상한까지 줄어야 한다.
        document.set_pinned(Vec::new());
        assert_eq!(document.opened_image_count(), 1);
        assert!(document.is_open(&item), "가장 최근에 연 것이 남는다");
        assert!(!document.is_open(&mob));

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn broken_image_fails_without_affecting_other_nodes() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut document = Document::open(&path).expect("open WZ");

        let broken = {
            let root = document.root();
            let index = root
                .children
                .iter()
                .position(|child| child.name == "Broken.img")
                .expect("Broken.img");
            NodePath::root().join(index, "Broken.img")
        };
        let error = document.ensure_open(&broken).expect_err("깨진 이미지");
        assert!(error.contains("이미지를 열지 못했다"));

        // 같은 문서의 다른 이미지는 정상으로 열린다.
        document
            .ensure_open(&mob_image_path(&document))
            .expect("다른 이미지는 정상");

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn resolves_uol_inside_across_images_and_outside_tree() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut document = Document::open(&path).expect("open WZ");
        let mob = mob_image_path(&document);
        document.ensure_open(&mob).expect("이미지 열기");

        let child = |document: &Document, name: &str| {
            let children = document.children(&mob).expect("자식");
            let index = children
                .iter()
                .position(|node| node.name == name)
                .expect(name);
            mob.join(index, name)
        };

        let inner = document
            .resolve_uol(&child(&document, testkit::WZ_UOL_INNER))
            .expect("내부 UOL");
        assert!(!inner.escaped);
        assert!(
            inner
                .target
                .as_deref()
                .is_some_and(|target| target.ends_with("dup"))
        );

        let cross = document
            .resolve_uol(&child(&document, testkit::WZ_UOL_CROSS_IMAGE))
            .expect("다른 이미지 UOL");
        assert!(
            cross
                .target
                .as_deref()
                .is_some_and(|target| target.contains("Item.img/dup")),
            "{cross:?}"
        );
        assert_eq!(cross.target_summary.as_deref(), Some("9"));

        let escaped = document
            .resolve_uol(&child(&document, testkit::WZ_UOL_ESCAPED))
            .expect("트리 밖 UOL");
        assert!(escaped.escaped);
        assert!(escaped.status.contains("트리 밖"));

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn opens_ms_and_resolves_uol_inside_image() {
        let path = temp_file(testkit::MS_FILE_NAME, &testkit::sample_ms_bytes());
        let mut document = Document::open(&path).expect("open MS");
        assert_eq!(document.kind(), super::DocumentKind::Ms);

        let mob_dir = {
            let root = document.root();
            let index = root
                .children
                .iter()
                .position(|child| child.name == "Mob")
                .expect("Mob 디렉터리");
            NodePath::root().join(index, "Mob")
        };
        let image = {
            let children = document.children(&mob_dir).expect("Mob 자식");
            let index = children
                .iter()
                .position(|child| child.name == "0100000.img")
                .expect("0100000.img");
            mob_dir.join(index, "0100000.img")
        };
        document.ensure_open(&image).expect("MS 이미지 열기");

        let link = {
            let children = document.children(&image).expect("이미지 자식");
            let index = children
                .iter()
                .position(|child| child.name == "link")
                .expect("link");
            image.join(index, "link")
        };
        let info = document.resolve_uol(&link).expect("MS UOL");
        assert!(!info.escaped, "{info:?}");
        assert!(
            info.target
                .as_deref()
                .is_some_and(|target| target.ends_with("0100001.img/id")),
            "{info:?}"
        );

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn set_pinned_evicts_unpinned_excess_immediately() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut document = Document::open(&path).expect("open WZ");
        let mob = mob_image_path(&document);
        let item = {
            let root = document.root();
            let index = root
                .children
                .iter()
                .position(|child| child.name == "Item.img")
                .expect("Item.img");
            NodePath::root().join(index, "Item.img")
        };

        document.set_pinned([mob.key(), item.key()]);
        document.set_image_budget(super::ImageBudget {
            max_images: 1,
            max_bytes: usize::MAX,
        });
        document.ensure_open(&mob).expect("Mob.img");
        document.ensure_open(&item).expect("Item.img");
        assert_eq!(document.opened_image_count(), 2);

        // 핀을 풀면 별도 ensure_open 없이도 즉시 상한(1개)까지 축출한다.
        document.set_pinned(std::iter::empty());
        assert_eq!(document.opened_image_count(), 1);

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn image_estimate_accounts_for_inline_and_heap_size() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut document = Document::open(&path).expect("open WZ");
        let mob = mob_image_path(&document);
        document.ensure_open(&mob).expect("Mob.img");
        let node_count = document
            .images
            .get(&mob.key())
            .expect("cached Mob.img")
            .image
            .node_count();
        let (_, estimated_bytes) = document.image_cache_stats();
        assert!(
            estimated_bytes >= node_count * std::mem::size_of::<wcr_wz::WzNode>(),
            "estimated={estimated_bytes}, nodes={node_count}"
        );

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn collect_container_paths_skips_leaves_and_descends_into_opened_images() {
        let path = temp_file("Skill.wz", &testkit::sample_skill_wz_bytes());
        let mut document = Document::open(&path).expect("open Skill");
        let img_index = document
            .root()
            .children
            .iter()
            .position(|child| child.name == "100.img")
            .expect("100.img");
        let img_path = NodePath::root().join(img_index, "100.img");

        let before = document.collect_container_paths(1_000);
        assert!(!before.iter().any(|p| p == &img_path));
        assert!(!before.iter().any(|p| p.name_path().contains("skill")));

        document.ensure_open(&img_path).expect("100.img 열기");
        let after = document.collect_container_paths(1_000);
        assert!(!after.iter().any(|p| p == &img_path));
        assert!(
            after.iter().any(|p| p.name_path() == "100.img/skill"),
            "열린 이미지 안 컨테이너를 못 찾았다: {after:?}"
        );

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn node_by_path_and_ms_uol_chain_preserve_depth_and_stop_on_cycle() {
        use wcr_wz::{WzNode, WzValue};

        let path = temp_file(testkit::MS_FILE_NAME, &testkit::sample_ms_bytes());
        let mut document = Document::open(&path).expect("open MS");
        let mob_idx = document
            .root()
            .children
            .iter()
            .position(|child| child.name == "Mob")
            .expect("Mob");
        let mob_dir = NodePath::root().join(mob_idx, "Mob");
        let img0_idx = document
            .children(&mob_dir)
            .expect("Mob 자식")
            .iter()
            .position(|child| child.name == "0100000.img")
            .expect("0100000.img");
        let img0 = mob_dir.join(img0_idx, "0100000.img");
        document.ensure_open(&img0).expect("open 0100000.img");

        assert!(document.node_by_path("Mob/0100000.img/icon").is_some());

        let cached = document.images.get_mut(&img0.key()).expect("cached image");
        let sub_idx = cached.image.root.children.len();
        let mut sub = WzNode::directory("sub");
        let mut deep = WzNode::directory("deep");
        deep.push(WzNode::new("hop", WzValue::Uol("../b".to_owned())));
        sub.push(deep);
        sub.push(WzNode::new(
            "b",
            WzValue::Uol("../../0100001.img/id".to_owned()),
        ));
        sub.push(WzNode::new("cycle1", WzValue::Uol("cycle2".to_owned())));
        sub.push(WzNode::new("cycle2", WzValue::Uol("cycle1".to_owned())));
        cached.image.root.push(sub);

        let sub_path = img0.join(sub_idx, "sub");
        let hop_path = sub_path.join(0, "deep").join(0, "hop");
        let resolved = document.resolve_uol(&hop_path).expect("chained MS UOL");
        assert!(!resolved.escaped, "{resolved:?}");
        assert_eq!(resolved.target.as_deref(), Some("Mob/0100001.img/id"));

        let cycle_path = sub_path.join(2, "cycle1");
        let cyc = document.resolve_uol(&cycle_path).expect("cycle MS UOL");
        assert!(!cyc.escaped);

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }
}
