//! 문서 두 벌 비교 (CMP-01~03) — 실제 WZ/MS 문서를 고르고 차이 목록·HTML 리포트를 만든다.
//!
//! # 원본 대응
//!
//! * 엔진은 `wcr_core::compare::tree`(원본 `WzFileComparer`)이고, 여기서 그 엔진이 읽을
//!   [`CompareSource`]를 `Document`로 구현한다.
//! * 컨테이너 수준에서는 **이미지 노드를 열지 않는다**(원본도 `Wz_Image`를 크기·체크섬으로만 본다).
//!   리포트가 "바뀐 이미지"만 열어 안쪽을 다시 비교한다(원본 `EasyComparer.CompareImg`).
//! * HTML 리포트는 `wcr_core::compare::report`가 만들고, 이 모듈이 문서에서 값·PNG·MP3를 꺼내 준다.
//!
//! # 스레드
//!
//! 리포트는 이미지 수백 개를 열 수 있어 UI 스레드에서 돌리면 창이 멈춘다. 검색(SRCH-02)·
//! 일괄 내보내기(EXP-04)처럼 **자기 문서를 여는 워커**가 만들고 UI는 진행률·취소만 본다.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

use wcr_core::compare::report::{
    AssetPolicy, NodeAddress, ReportContent, ReportFile, ReportHeader, ReportOptions, build_report,
};
use wcr_core::compare::tree::{
    CanvasLink, CanvasValue, CompareOptions, CompareSource, DiffResult, LinkKind, NodeValue,
    PngComparison, Side, TreePair, diff as tree_diff,
};
use wcr_core::{Difference, DifferenceKind, encode_rgba8};
use wcr_wz::{WzCanvas, WzImage, WzNode, WzValue};

use crate::document::{Document, ImageBudget};

/// 워커가 여는 이미지 캐시 상한(양쪽 + 링크 대상 몇 개).
const IMAGE_CACHE_CAP: usize = 8;
/// 워커가 쓸 이미지 메모리 상한.
const WORKER_IMAGE_BUDGET: ImageBudget = ImageBudget {
    max_images: 8,
    max_bytes: 128 * 1024 * 1024,
};

/// 비교 설정(UI가 그대로 보여 준다).
#[derive(Debug, Clone)]
pub struct CompareSettings {
    /// PNG 비교 단계.
    pub png: PngComparison,
    /// `_inlink`/`_outlink`를 따라가 실제 그림을 비교한다.
    pub resolve_links: bool,
    /// 폴더 레이아웃의 하위 `.wz` 안으로 들어가지 않는다.
    pub ignore_wz_file: bool,
    /// 비교하지 않을 최상위 이름.
    pub skip: BTreeSet<String>,
    /// 리포트에 캔버스 PNG·사운드를 넣는다.
    pub report_png: bool,
    /// 리포트에 추가된 이미지의 전체 노드를 쓴다.
    pub report_added: bool,
    /// 리포트에 제거된 이미지의 전체 노드를 쓴다.
    pub report_removed: bool,
    /// 파일 이름을 MD5로 바꾼다.
    pub hash_file_names: bool,
    /// 추가 CSS.
    pub custom_css: String,
}

impl Default for CompareSettings {
    fn default() -> Self {
        Self {
            png: PngComparison::SizeAndDataLength,
            resolve_links: true,
            ignore_wz_file: false,
            skip: BTreeSet::new(),
            report_png: true,
            report_added: false,
            report_removed: false,
            hash_file_names: false,
            custom_css: String::new(),
        }
    }
}

impl CompareSettings {
    /// 엔진 옵션으로 바꾼다.
    #[must_use]
    pub fn engine(&self) -> CompareOptions {
        CompareOptions {
            png: self.png,
            ignore_wz_file: self.ignore_wz_file,
            resolve_png_link: self.resolve_links,
            skip: self.skip.iter().cloned().collect(),
        }
    }

    /// 리포트 옵션으로 바꾼다.
    #[must_use]
    pub fn report(&self) -> ReportOptions {
        ReportOptions {
            output_png: self.report_png,
            output_added_img: self.report_added,
            output_removed_img: self.report_removed,
            asset_policy: if self.hash_file_names {
                AssetPolicy::Hash
            } else {
                AssetPolicy::Path
            },
            custom_css: if self.custom_css.trim().is_empty() {
                None
            } else {
                Some(self.custom_css.clone())
            },
            colors: Default::default(),
            png: self.png,
            resolve_png_link: self.resolve_links,
        }
    }
}

/// 두 문서를 그대로 비교하는 소스(컨테이너 수준 — 이미지는 열지 않는다).
#[derive(Debug, Clone, Copy)]
pub struct DocumentPair<'a> {
    /// 신버전 문서.
    pub new_document: &'a Document,
    /// 구버전 문서.
    pub old_document: &'a Document,
}

/// 이미지 캐시 한 줄(쪽, 이미지 경로, 열린 이미지).
type CachedImage = ((Side, String), Rc<WzImage>);

impl<'r> CompareSource for DocumentPair<'r> {
    type Node<'a>
        = &'a WzNode
    where
        Self: 'a;

    fn root(&self, side: Side) -> Option<&WzNode> {
        Some(match side {
            Side::New => self.new_document.root(),
            Side::Old => self.old_document.root(),
        })
    }

    fn children<'a>(&'a self, _side: Side, node: &'a WzNode) -> Result<Vec<&'a WzNode>, String> {
        Ok(node.children.iter().collect())
    }

    fn name<'a>(&'a self, _side: Side, node: &'a WzNode) -> &'a str {
        &node.name
    }

    fn value<'a>(&'a self, _side: Side, node: &'a WzNode) -> NodeValue {
        NodeValue::from_wz(&node.value)
    }

    fn canvas_pixels<'a>(
        &'a self,
        _side: Side,
        _node: &'a WzNode,
    ) -> Result<Option<Vec<u8>>, String> {
        Err("컨테이너 수준에서는 캔버스 픽셀을 읽지 않는다".to_owned())
    }

    fn canvas_link<'a>(
        &'a self,
        _side: Side,
        _node: &'a WzNode,
    ) -> Result<Option<CanvasLink>, String> {
        Ok(None)
    }
}

/// 두 문서의 루트를 비교한다(컨테이너 수준).
#[must_use]
pub fn compare_documents(
    new_document: &Document,
    old_document: &Document,
    settings: &CompareSettings,
) -> DiffResult {
    tree_diff(
        &DocumentPair {
            new_document,
            old_document,
        },
        &settings.engine(),
    )
}

/// 열린 이미지 한 장(양쪽)을 비교한다 — 리포트의 "바뀐 이미지" 표와 같은 일.
///
/// # Errors
///
/// 두 문서에서 이미지를 열지 못하면 메시지.
pub fn compare_image_contents(
    new_document: &Document,
    old_document: &Document,
    image_path: &str,
    settings: &CompareSettings,
) -> Result<DiffResult, String> {
    let cache = ImageCache::default();
    compare_image_with_cache(new_document, old_document, image_path, settings, &cache)
}

/// 이미지 한 장을 캐시와 함께 비교한다(리포트 워커가 같은 캐시를 재사용한다).
fn compare_image_with_cache(
    new_document: &Document,
    old_document: &Document,
    image_path: &str,
    settings: &CompareSettings,
    cache: &ImageCache,
) -> Result<DiffResult, String> {
    let new_image = cache
        .get(new_document, Side::New, image_path)
        .ok_or_else(|| format!("신버전 이미지를 열지 못했다: {image_path}"))?;
    let old_image = cache
        .get(old_document, Side::Old, image_path)
        .ok_or_else(|| format!("구버전 이미지를 열지 못했다: {image_path}"))?;
    let source = ImageSource {
        new_image,
        old_image,
        new_resolver: DocumentResolver {
            document: new_document,
            cache,
            side: Side::New,
        },
        old_resolver: DocumentResolver {
            document: old_document,
            cache,
            side: Side::Old,
        },
        pixels: matches!(settings.png, PngComparison::Pixel),
    };
    // 이미지 안쪽에는 컨테이너 최상위 스킵 이름을 적용하지 않는다. 예를 들어 `String`을
    // 스킵해도 이미지 안 `info/...`처럼 이름이 같은 노드까지 빠지면 안 된다.
    let mut options = settings.engine();
    options.skip.clear();
    Ok(tree_diff(&source, &options))
}

/// 노드 주소(이름 경로 + 중복 이름 발생 순번)의 노드를 찾는다.
///
/// 이름만으로 찾으면 같은 부모 아래 같은 이름의 N번째 형제를 늘 첫 번째로 읽는다.
fn addressed<'a>(root: &'a WzNode, at: &NodeAddress) -> Option<&'a WzNode> {
    if at.path.is_empty() {
        return Some(root);
    }
    let mut node = root;
    for (position, name) in at.path.split('/').enumerate() {
        let wanted = at.indices.get(position).copied().unwrap_or(0);
        let mut seen = 0_usize;
        let mut next = None;
        for child in &node.children {
            if child.name == name {
                if seen == wanted {
                    next = Some(child);
                    break;
                }
                seen += 1;
            }
        }
        node = next?;
    }
    Some(node)
}

/// 같은 트리 두 벌을 그대로 비교한다(이미지 안쪽·테스트).
#[must_use]
pub fn compare_nodes(
    new_root: &WzNode,
    old_root: &WzNode,
    settings: &CompareSettings,
) -> DiffResult {
    tree_diff(&TreePair::new(new_root, old_root), &settings.engine())
}

/// `_outlink`(다른 이미지) 해석기.
pub trait LinkResolver {
    /// WZ 루트 기준 경로의 캔버스 값과 (요청 시) 픽셀.
    fn outlink_canvas(&self, url: &str, pixels: bool) -> Option<(CanvasValue, Option<Vec<u8>>)>;
}

/// 캔버스 노드의 링크를 따라간다(`_inlink`는 같은 이미지, `_outlink`는 해석기).
pub fn resolve_canvas_link(
    image: &WzImage,
    node: &WzNode,
    resolver: Option<&dyn LinkResolver>,
    pixels: bool,
) -> Result<Option<CanvasLink>, String> {
    let WzValue::Canvas(canvas) = &node.value else {
        return Ok(None);
    };
    if canvas.width != 1 || canvas.height != 1 {
        return Ok(None);
    }
    for (child, kind) in [
        ("_inlink", LinkKind::Inlink),
        ("_outlink", LinkKind::Outlink),
    ] {
        let Some(WzValue::String(url)) = node.find(child).map(|link| &link.value) else {
            continue;
        };
        if url.is_empty() {
            continue;
        }
        let (target, target_pixels) = match kind {
            LinkKind::Inlink => {
                let Some(target) = image.root.find_path(url) else {
                    continue;
                };
                let WzValue::Canvas(target_canvas) = &target.value else {
                    continue;
                };
                let bytes = if pixels {
                    image.canvas_pixels(target_canvas).ok()
                } else {
                    None
                };
                (CanvasValue::from_canvas(target_canvas), bytes)
            }
            LinkKind::Outlink => {
                let Some(resolver) = resolver else {
                    continue;
                };
                let Some((target, bytes)) = resolver.outlink_canvas(url, pixels) else {
                    continue;
                };
                (target, bytes)
            }
        };
        return Ok(Some(CanvasLink {
            kind,
            url: url.clone(),
            canvas: target,
            pixels: target_pixels,
        }));
    }
    Ok(None)
}

/// 열어 둔 이미지의 작은 캐시(양쪽 + 링크 대상).
#[derive(Debug, Default)]
pub struct ImageCache {
    entries: std::cell::RefCell<Vec<CachedImage>>,
    /// 문서 밖 `_Canvas` 세트(`_outlink`) 해석기 — 실제 배포본은 아이콘이 모두 거기 있다.
    outlinks: std::cell::RefCell<crate::charsim::resources::LinkedCanvasCache>,
}

impl ImageCache {
    /// 문서에서 이미지 하나를 열어 둔다(없으면 연다).
    pub fn get(&self, document: &Document, side: Side, path: &str) -> Option<Rc<WzImage>> {
        let key = (side, path.to_owned());
        if let Some((_, image)) = self.entries.borrow().iter().find(|(k, _)| *k == key) {
            return Some(Rc::clone(image));
        }
        let image = document.open_image_by_path(path).ok()?;
        let mut entries = self.entries.borrow_mut();
        if entries.len() >= IMAGE_CACHE_CAP {
            entries.remove(0);
        }
        entries.push((key, Rc::new(image)));
        entries.last().map(|(_, image)| Rc::clone(image))
    }

    /// 캐시를 비운다(이미지 하나를 마칠 때마다 메모리를 돌려준다).
    ///
    /// `_Canvas` 세트(`_outlink`)는 열어 두는 편이 훨씬 싸므로 여기서 비우지 않는다.
    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
    }

    /// 문서 **밖** 옆 `_Canvas` 세트에서 `_outlink`를 푼다.
    ///
    /// 실제 배포본은 장비·아이템 아이콘을 `Set/분류/_Canvas/_Canvas.wz`로 떼어 두고 원래 자리에는
    /// 1×1 자리표시자와 `_outlink`만 둔다. 문서 안 경로로 못 찾으면 DATA 루트 기준으로 연다.
    fn outlink_canvas(
        &self,
        document: &Document,
        url: &str,
        pixels: bool,
    ) -> Option<(CanvasValue, Option<Vec<u8>>)> {
        let (image, canvas) = self.outlinks.borrow_mut().canvas(document.path(), url)?;
        let bytes = if pixels {
            image.canvas_pixels(&canvas).ok()
        } else {
            None
        };
        Some((CanvasValue::from_canvas(&canvas), bytes))
    }

    /// 문서 밖 `_Canvas` 세트의 `_outlink` 캔버스를 PNG로 인코드한다(리포트 `(link)` 그림).
    fn outlink_png(&self, document: &Document, url: &str) -> Option<Vec<u8>> {
        let (image, canvas) = self.outlinks.borrow_mut().canvas(document.path(), url)?;
        canvas_png(&image, &canvas)
    }
}

/// 문서로 `_outlink`를 푸는 해석기.
#[derive(Debug, Clone, Copy)]
pub struct DocumentResolver<'a> {
    /// 링크를 풀 문서.
    pub document: &'a Document,
    /// 이미지 캐시(문서 밖 `_Canvas` 세트의 `_outlink` 해석기도 여기에 있다).
    pub cache: &'a ImageCache,
    /// 문서 쪽.
    pub side: Side,
}

impl LinkResolver for DocumentResolver<'_> {
    fn outlink_canvas(&self, url: &str, pixels: bool) -> Option<(CanvasValue, Option<Vec<u8>>)> {
        // 1) 문서 안 루트 기준 경로(폴더 레이아웃을 그대로 연 경우·합성 픽스처).
        if let Some(canvas) = self.document_canvas(url, pixels) {
            return Some(canvas);
        }
        // 2) 실제 배포본: 아이콘이 `Set/분류/_Canvas/_Canvas.wz`로 분리되어 있다
        //    (예: `Character/Cap/_Canvas/01000000.img/info/icon`). DATA 루트 기준으로 옆 세트를 연다.
        self.cache.outlink_canvas(self.document, url, pixels)
    }
}

impl DocumentResolver<'_> {
    /// 문서 안 루트 기준 경로로 푼 `_outlink`(메타데이터 + 요청 시 픽셀).
    ///
    /// 픽셀 모드에서는 링크 **대상**의 픽셀까지 읽어야 한다. 여기서 `None`을 돌려주면 엔진이
    /// `픽셀을 읽지 못했다` 오류로 그 노드를 `Changed`로 낸다(원본은 `CompareData(newPng, …)`로
    /// 링크된 그림의 픽셀을 직접 비교한다). 링크가 그림으로 바뀌었거나 두 링크의 대상만 다를 때
    /// 같은 그림이 차이가 된다.
    fn document_canvas(&self, url: &str, pixels: bool) -> Option<(CanvasValue, Option<Vec<u8>>)> {
        let (image_path, inner) = split_image_path(url)?;
        let image = self.cache.get(self.document, self.side, &image_path)?;
        let node = if inner.is_empty() {
            &image.root
        } else {
            image.root.find_path(&inner)?
        };
        let WzValue::Canvas(canvas) = &node.value else {
            return None;
        };
        let bytes = if pixels {
            image.canvas_pixels(canvas).ok()
        } else {
            None
        };
        Some((CanvasValue::from_canvas(canvas), bytes))
    }
}

/// `A/B/x.img/inner/path`를 (`A/B/x.img`, `inner/path`)로 나눈다.
fn split_image_path(url: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = url.trim_matches('/').split('/').collect();
    let index = parts
        .iter()
        .position(|part| part.len() > 4 && part[part.len() - 4..].eq_ignore_ascii_case(".img"))?;
    let image = parts[..=index].join("/");
    let inner = parts[index + 1..].join("/");
    Some((image, inner))
}

/// 열린 이미지 두 장을 소유한 채 비교하는 소스(바깥에 빌려줄 수 있게).
struct ImageSource<'a> {
    new_image: Rc<WzImage>,
    old_image: Rc<WzImage>,
    new_resolver: DocumentResolver<'a>,
    old_resolver: DocumentResolver<'a>,
    pixels: bool,
}

impl CompareSource for ImageSource<'_> {
    type Node<'n>
        = &'n WzNode
    where
        Self: 'n;

    fn root(&self, side: Side) -> Option<&WzNode> {
        Some(match side {
            Side::New => &self.new_image.root,
            Side::Old => &self.old_image.root,
        })
    }

    fn children<'n>(&'n self, _side: Side, node: &'n WzNode) -> Result<Vec<&'n WzNode>, String> {
        Ok(node.children.iter().collect())
    }

    fn name<'n>(&'n self, _side: Side, node: &'n WzNode) -> &'n str {
        &node.name
    }

    fn value<'n>(&'n self, _side: Side, node: &'n WzNode) -> NodeValue {
        NodeValue::from_wz(&node.value)
    }

    fn canvas_pixels<'n>(
        &'n self,
        side: Side,
        node: &'n WzNode,
    ) -> Result<Option<Vec<u8>>, String> {
        if !self.pixels {
            return Ok(None);
        }
        let image = match side {
            Side::New => &self.new_image,
            Side::Old => &self.old_image,
        };
        let WzValue::Canvas(canvas) = &node.value else {
            return Ok(None);
        };
        image
            .canvas_pixels(canvas)
            .map(Some)
            .map_err(|error| error.to_string())
    }

    fn canvas_link<'n>(
        &'n self,
        side: Side,
        node: &'n WzNode,
    ) -> Result<Option<CanvasLink>, String> {
        let (image, resolver): (&WzImage, &dyn LinkResolver) = match side {
            Side::New => (&self.new_image, &self.new_resolver),
            Side::Old => (&self.old_image, &self.old_resolver),
        };
        resolve_canvas_link(image, node, Some(resolver), self.pixels)
    }
}

/// 리포트 생성용 문서 접근(값·PNG·MP3).
#[derive(Debug)]
pub struct DocumentReport<'a> {
    /// 신버전 문서.
    pub new_document: &'a Document,
    /// 구버전 문서.
    pub old_document: &'a Document,
    /// 엔진·리포트 설정.
    pub settings: CompareSettings,
    /// 이미지 캐시(문서 밖 `_Canvas` 세트의 `_outlink` 해석기도 여기에 있다).
    pub cache: ImageCache,
    /// 취소 플래그(워커와 공유).
    pub cancel: Arc<AtomicBool>,
    /// 처리한 이미지 수(워커와 공유).
    pub progress: Arc<AtomicUsize>,
}

impl DocumentReport<'_> {
    fn document(&self, side: Side) -> &Document {
        match side {
            Side::New => self.new_document,
            Side::Old => self.old_document,
        }
    }

    fn resolver(&self, side: Side) -> DocumentResolver<'_> {
        DocumentResolver {
            document: self.document(side),
            cache: &self.cache,
            side,
        }
    }
}

impl ReportContent for DocumentReport<'_> {
    fn compare_image(&mut self, image_path: &str) -> Result<DiffResult, String> {
        self.progress.fetch_add(1, Ordering::Relaxed);
        let settings = self.settings.clone();
        compare_image_with_cache(
            self.new_document,
            self.old_document,
            image_path,
            &settings,
            &self.cache,
        )
    }

    fn node_value(&self, image: Option<&str>, side: Side, at: &NodeAddress) -> Option<NodeValue> {
        match image {
            Some(image) => {
                let opened = self.cache.get(self.document(side), side, image)?;
                let node = addressed(&opened.root, at)?;
                Some(NodeValue::from_wz(&node.value))
            }
            None => self
                .document(side)
                .node_by_path(&at.path)
                .map(|node| NodeValue::from_wz(&node.value)),
        }
    }

    fn node_children(&self, image: Option<&str>, side: Side, at: &NodeAddress) -> Vec<String> {
        let node = match image {
            Some(image) => {
                let Some(opened) = self.cache.get(self.document(side), side, image) else {
                    return Vec::new();
                };
                addressed(&opened.root, at).cloned()
            }
            None => self.document(side).node_by_path(&at.path).cloned(),
        };
        node.map_or_else(Vec::new, |node| {
            node.children
                .iter()
                .map(|child| child.name.clone())
                .collect()
        })
    }

    fn canvas_png(&mut self, image: Option<&str>, side: Side, at: &NodeAddress) -> Option<Vec<u8>> {
        let image = image?;
        let opened = self.cache.get(self.document(side), side, image)?;
        let node = addressed(&opened.root, at)?;
        let WzValue::Canvas(canvas) = &node.value else {
            return None;
        };
        canvas_png(&opened, canvas)
    }

    fn sound_bytes(
        &mut self,
        image: Option<&str>,
        side: Side,
        at: &NodeAddress,
    ) -> Option<Vec<u8>> {
        let image = image?;
        let opened = self.cache.get(self.document(side), side, image)?;
        let node = addressed(&opened.root, at)?;
        let WzValue::Sound(sound) = &node.value else {
            return None;
        };
        opened.extract_sound(sound).ok().map(|sound| sound.bytes)
    }

    fn linked_value(
        &mut self,
        image: Option<&str>,
        side: Side,
        at: &NodeAddress,
    ) -> Option<(String, NodeValue, Option<Vec<u8>>)> {
        // 사용자가 링크 해석을 끄면 리포트도 링크를 풀지 않는다.
        if !self.settings.resolve_links {
            return None;
        }
        let image = image?;
        let opened = self.cache.get(self.document(side), side, image)?;
        let node = addressed(&opened.root, at)?;
        let link = resolve_canvas_link(&opened, node, Some(&self.resolver(side)), false).ok()??;
        let png = if self.settings.report_png {
            // 문서 안 그림이면 그대로, 문서 밖 `_Canvas` 세트면 캐시로 한 번 더 찾는다.
            linked_canvas_png(&opened, &link, &self.resolver(side))
                .or_else(|| self.cache.outlink_png(self.document(side), &link.url))
        } else {
            None
        };
        Some((link.url, NodeValue::Canvas(link.canvas), png))
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// 링크된 캔버스의 PNG(같은 이미지면 그 이미지에서, `_outlink`면 문서에서 다시 연다).
fn linked_canvas_png(
    image: &WzImage,
    link: &CanvasLink,
    resolver: &DocumentResolver<'_>,
) -> Option<Vec<u8>> {
    match link.kind {
        LinkKind::Inlink => {
            let target = image.root.find_path(&link.url)?;
            let WzValue::Canvas(canvas) = &target.value else {
                return None;
            };
            canvas_png(image, canvas)
        }
        LinkKind::Outlink => {
            let (image_path, inner) = split_image_path(&link.url)?;
            let target_image = resolver
                .cache
                .get(resolver.document, resolver.side, &image_path)?;
            let node = if inner.is_empty() {
                &target_image.root
            } else {
                target_image.root.find_path(&inner)?
            };
            let WzValue::Canvas(canvas) = &node.value else {
                return None;
            };
            canvas_png(&target_image, canvas)
        }
    }
}

/// 캔버스를 PNG로 인코드한다(리포트·XML 공용).
#[must_use]
pub fn canvas_png(image: &WzImage, canvas: &WzCanvas) -> Option<Vec<u8>> {
    let decoded = image.decode_canvas(canvas).ok()?;
    encode_rgba8(decoded.width, decoded.height, &decoded.rgba8).ok()
}

/// 리포트 생성 결과.
#[derive(Debug, Clone, Default)]
pub struct ReportDone {
    /// 만든 파일.
    pub files: Vec<ReportFile>,
    /// 경고(이미지 열기 실패 등).
    pub warnings: Vec<String>,
    /// 변경 수.
    pub changed: usize,
    /// 추가 수.
    pub added: usize,
    /// 제거 수.
    pub removed: usize,
    /// 취소됐는가.
    pub cancelled: bool,
    /// 걸린 시간(ms).
    pub elapsed_ms: u128,
}

/// 리포트 생성 요청.
#[derive(Debug, Clone)]
pub struct ReportRequest {
    /// 신버전 문서 경로.
    pub new_path: PathBuf,
    /// 구버전 문서 경로.
    pub old_path: PathBuf,
    /// 페이지 이름(문서 이름).
    pub title: String,
    /// 설정.
    pub settings: CompareSettings,
    /// 출력 폴더.
    pub output: PathBuf,
    /// 만든 시각 문자열.
    pub timestamp: String,
}

/// 백그라운드 리포트 생성 작업.
#[derive(Debug)]
pub struct ReportJob {
    /// 취소 플래그.
    pub cancel: Arc<AtomicBool>,
    /// 처리한 이미지 수.
    pub progress: Arc<AtomicUsize>,
    /// 전체 이미지 수(비교가 끝나면 채워진다).
    pub total: Arc<AtomicUsize>,
    /// 결과 수신.
    pub receiver: Receiver<Result<ReportDone, String>>,
    /// 출력 폴더.
    pub output: PathBuf,
    /// 시작 시각.
    pub started: Instant,
}

impl ReportJob {
    /// 워커를 시작한다.
    #[must_use]
    pub fn spawn(request: ReportRequest) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicUsize::new(0));
        let total = Arc::new(AtomicUsize::new(0));
        let (sender, receiver) = std::sync::mpsc::channel();
        let worker_cancel = Arc::clone(&cancel);
        let worker_progress = Arc::clone(&progress);
        let worker_total = Arc::clone(&total);
        let output = request.output.clone();
        let _ = std::thread::Builder::new()
            .name("wcr-compare-report".to_owned())
            .spawn(move || {
                let result = run_report(&request, &worker_cancel, &worker_progress, &worker_total);
                let _ = sender.send(result);
            });
        Self {
            cancel,
            progress,
            total,
            receiver,
            output,
            started: Instant::now(),
        }
    }

    /// 끝났으면 결과를 꺼낸다(아직이면 `None`).
    pub fn poll(&mut self) -> Option<Result<ReportDone, String>> {
        match self.receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err("리포트 워커가 결과 없이 끝났다".to_owned()))
            }
        }
    }

    /// 취소를 요청한다.
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// 진행 문구.
    #[must_use]
    pub fn progress_text(&self) -> String {
        let done = self.progress.load(Ordering::Relaxed);
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            format!("문서를 읽는 중… ({done})")
        } else {
            format!("이미지 {done}/{total}")
        }
    }
}

/// 워커 본체: 문서를 열고 컨테이너 비교 → 리포트 생성 → 파일 쓰기.
fn run_report(
    request: &ReportRequest,
    cancel: &Arc<AtomicBool>,
    progress: &Arc<AtomicUsize>,
    total: &Arc<AtomicUsize>,
) -> Result<ReportDone, String> {
    let started = Instant::now();
    let mut new_document = Document::open(&request.new_path)?;
    new_document.set_image_budget(WORKER_IMAGE_BUDGET);
    let mut old_document = Document::open(&request.old_path)?;
    old_document.set_image_budget(WORKER_IMAGE_BUDGET);
    let diffs = compare_documents(&new_document, &old_document, &request.settings);
    if cancel.load(Ordering::Relaxed) {
        return Ok(ReportDone {
            cancelled: true,
            elapsed_ms: started.elapsed().as_millis(),
            ..ReportDone::default()
        });
    }
    // 리포트 본문에 표가 나오는 이미지 수 — 변경은 항상, 추가·제거는 옵션이 켜졌을 때다.
    // 진행률이 이 수를 모르면 추가/제거 이미지 대량 덤프에서 `0`에 머문다(Minor).
    total.store(
        diffs
            .differences
            .iter()
            .filter(|difference| {
                difference.image
                    && match difference.kind {
                        DifferenceKind::Changed => true,
                        DifferenceKind::Added => request.settings.report_added,
                        DifferenceKind::Removed => request.settings.report_removed,
                    }
            })
            .count(),
        Ordering::Relaxed,
    );

    let header = ReportHeader {
        title: request.title.clone(),
        new_file_name: file_name(&request.new_path),
        new_size: file_size(&request.new_path),
        new_version: document_version(&new_document),
        old_file_name: file_name(&request.old_path),
        old_size: file_size(&request.old_path),
        old_version: document_version(&old_document),
        timestamp: request.timestamp.clone(),
    };

    let mut content = DocumentReport {
        new_document: &new_document,
        old_document: &old_document,
        settings: request.settings.clone(),
        cache: ImageCache::default(),
        cancel: Arc::clone(cancel),
        progress: Arc::clone(progress),
    };
    let outcome = build_report(
        &mut content,
        &header,
        &request.settings.report(),
        &diffs.differences,
    );
    if !outcome.cancelled {
        write_report(&request.output, &outcome.files)?;
    }
    Ok(ReportDone {
        files: outcome.files,
        warnings: outcome.warnings.into_iter().chain(diffs.errors).collect(),
        changed: outcome.changed,
        added: outcome.added,
        removed: outcome.removed,
        cancelled: outcome.cancelled,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

/// 문서 버전 문자열(WZ 머리말 버전, 없으면 빈 문자열).
fn document_version(document: &Document) -> String {
    document.version_string()
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into(),
    )
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |meta| meta.len())
}

/// 리포트 파일 경로가 출력 폴더 **안**의 상대 경로인지 검사한다.
///
/// 페이지 이름·제목은 사용자 데이터에서 오므로 `..`·루트·드라이브·백슬래시가 섞이면
/// `output.join(...)`이 폴더 밖을 가리킬 수 있다. 모든 세그먼트가 `Component::Normal`이어야 한다.
fn validate_report_path(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("리포트 파일 경로가 비었다".to_owned());
    }
    for segment in path.split('/') {
        let mut parts = Path::new(segment).components();
        let normal =
            matches!(parts.next(), Some(std::path::Component::Normal(_))) && parts.next().is_none();
        if !normal || segment.contains(['\\', ':', '\0']) {
            return Err(format!(
                "리포트 파일 경로가 출력 폴더 밖을 가리킬 수 있다: {path}"
            ));
        }
    }
    Ok(())
}

/// 리포트 파일을 폴더에 쓴다(`/` 구분 상대 경로).
///
/// # Errors
///
/// 경로가 폴더 밖을 가리키거나 파일을 쓰지 못하면 메시지.
pub fn write_report(output: &Path, files: &[ReportFile]) -> Result<(), String> {
    std::fs::create_dir_all(output)
        .map_err(|error| format!("출력 폴더를 만들지 못했다({}): {error}", output.display()))?;
    for file in files {
        validate_report_path(&file.path)?;
        let target = output.join(file.path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("폴더를 만들지 못했다({}): {error}", parent.display()))?;
        }
        std::fs::write(&target, &file.bytes)
            .map_err(|error| format!("파일을 쓰지 못했다({}): {error}", target.display()))?;
    }
    Ok(())
}

/// 차이 목록을 화면 필터(종류·검색어)로 거른다.
#[must_use]
pub fn filter_differences<'a>(
    differences: &'a [Difference],
    kinds: [bool; 3],
    needle: &str,
) -> Vec<&'a Difference> {
    let needle = needle.trim().to_lowercase();
    differences
        .iter()
        .filter(|difference| kinds[difference.kind.row()])
        .filter(|difference| needle.is_empty() || difference.path.to_lowercase().contains(&needle))
        .collect()
}

/// 리포트 결과 요약 문구.
#[must_use]
pub fn report_summary(done: &ReportDone) -> String {
    if done.cancelled {
        format!(
            "리포트를 취소했다(파일은 쓰지 않았다 — 모아 둔 {}개는 버렸다)",
            done.files.len()
        )
    } else {
        format!(
            "리포트 완료: 변경 {} · 추가 {} · 제거 {} · 파일 {}개 · {}ms",
            done.changed,
            done.added,
            done.removed,
            done.files.len(),
            done.elapsed_ms
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{CompareSettings, filter_differences, split_image_path};
    use wcr_core::compare::tree::PngComparison;
    use wcr_core::{Difference, DifferenceKind};

    #[test]
    fn image_path_splits_at_last_img_segment() {
        assert_eq!(
            split_image_path("Character/Cap/_Canvas/01002002.img/info/iconRaw"),
            Some((
                "Character/Cap/_Canvas/01002002.img".to_owned(),
                "info/iconRaw".to_owned()
            ))
        );
        assert_eq!(
            split_image_path("x.img"),
            Some(("x.img".to_owned(), String::new()))
        );
        assert_eq!(split_image_path("noimage/path"), None);
    }

    #[test]
    fn settings_map_to_engine_options() {
        let settings = CompareSettings {
            png: PngComparison::Pixel,
            resolve_links: false,
            skip: ["String".to_owned()].into_iter().collect(),
            ..CompareSettings::default()
        };
        let engine = settings.engine();
        assert_eq!(engine.png, PngComparison::Pixel);
        assert!(!engine.resolve_png_link);
        assert_eq!(engine.skip, vec!["String".to_owned()]);
        let report = settings.report();
        assert!(report.output_png);
        assert_eq!(report.png, PngComparison::Pixel);
    }

    #[test]
    fn filters_by_kind_and_text() {
        let diffs = vec![
            Difference {
                path: "a/b".to_owned(),
                kind: DifferenceKind::Changed,
                old: None,
                new: None,
                image: false,
                indices: vec![0, 0],
            },
            Difference {
                path: "a/Cap".to_owned(),
                kind: DifferenceKind::Added,
                old: None,
                new: None,
                image: true,
                indices: vec![1, 0],
            },
        ];
        let only_changed = filter_differences(&diffs, [true, false, false], "");
        assert_eq!(only_changed.len(), 1);
        let by_text = filter_differences(&diffs, [true, true, true], "cap");
        assert_eq!(by_text.len(), 1);
        assert_eq!(by_text[0].path, "a/Cap");
    }
}

// ---------------------------------------------------------------------------
// 탭 상태 (UI는 `tabs::compare`).
// ---------------------------------------------------------------------------

/// 비교 탭 상태 — 구버전 문서, 설정, 결과, 리포트 작업.
#[derive(Debug, Default)]
pub struct CompareState {
    /// 구버전 문서 경로 입력.
    pub old_path_input: String,
    /// 열린 구버전 문서.
    pub old: Option<Document>,
    /// 구버전 문서 열기 실패 이유.
    pub old_error: Option<String>,
    /// 비교 설정.
    pub settings: CompareSettings,
    /// 마지막 비교 결과.
    pub result: Option<DiffResult>,
    /// 경로 검색어.
    pub filter: String,
    /// 변경·추가·제거 표시.
    pub show: [bool; 3],
    /// 상태 문구.
    pub status: String,
    /// 진행 중인 리포트 작업.
    pub report: Option<ReportJob>,
    /// 마지막 리포트 출력 폴더.
    pub last_report: Option<PathBuf>,
    /// 마지막 리포트 요약.
    pub report_status: String,
}

impl CompareState {
    /// 새 상태(모든 종류 표시).
    #[must_use]
    pub fn new() -> Self {
        Self {
            show: [true, true, true],
            status: "구버전 문서를 골라 'A 열기'를 누른 뒤 '차이 계산'을 누르세요.".to_owned(),
            ..Self::default()
        }
    }

    /// 차이 목록(없으면 빈 목록).
    #[must_use]
    pub fn differences(&self) -> &[Difference] {
        self.result
            .as_ref()
            .map_or(&[], |result| result.differences.as_slice())
    }

    /// 종류별 개수 [변경, 추가, 제거].
    #[must_use]
    pub fn counts(&self) -> [usize; 3] {
        let mut counts = [0_usize; 3];
        for difference in self.differences() {
            counts[difference.kind.row()] += 1;
        }
        counts
    }

    /// 화면에 보일 차이(필터 적용).
    #[must_use]
    pub fn visible(&self) -> Vec<&Difference> {
        filter_differences(self.differences(), self.show, &self.filter)
    }

    /// 리포트가 도는 중인가.
    #[must_use]
    pub fn report_running(&self) -> bool {
        self.report.is_some()
    }
}

impl crate::state::AppState {
    /// 구버전 문서를 경로 칸에서 연다.
    ///
    /// # Errors
    ///
    /// 경로가 비었거나 열지 못하면 메시지를 돌려준다(상태에도 남긴다).
    pub fn open_compare_old(&mut self) -> Result<(), String> {
        let path = self.compare.old_path_input.trim().to_owned();
        if path.is_empty() {
            let message = "구버전 문서 경로를 입력하세요".to_owned();
            self.compare.old_error = Some(message.clone());
            return Err(message);
        }
        let path = PathBuf::from(shellexpand_home(&path));
        match Document::open(&path) {
            Ok(document) => {
                let title = document.title().to_owned();
                let nodes = document.root().node_count();
                self.compare.old = Some(document);
                self.compare.old_error = None;
                self.compare.status = format!("구버전 문서를 열었다: {title} · 노드 {nodes}개");
                self.status = self.compare.status.clone();
                Ok(())
            }
            Err(error) => {
                self.compare.old = None;
                self.compare.old_error = Some(error.clone());
                self.compare.status = format!("구버전 문서를 열지 못했다: {error}");
                Err(error)
            }
        }
    }

    /// 구버전 문서를 비운다.
    pub fn clear_compare_old(&mut self) {
        self.compare.old = None;
        self.compare.old_error = None;
        self.compare.result = None;
        self.compare.status = "구버전 문서를 비웠다".to_owned();
    }

    /// 지금 문서(신버전)와 구버전 문서를 비교한다.
    ///
    /// # Errors
    ///
    /// 두 문서 중 하나가 없으면 메시지를 돌려준다.
    pub fn run_compare(&mut self) -> Result<(), String> {
        let (Some(new_document), Some(old_document)) =
            (self.document.as_ref(), self.compare.old.as_ref())
        else {
            let message = if self.document.is_none() {
                "신버전 문서를 먼저 여세요".to_owned()
            } else {
                "구버전 문서를 먼저 여세요('A 열기')".to_owned()
            };
            self.compare.status = message.clone();
            self.status = message.clone();
            return Err(message);
        };
        let started = std::time::Instant::now();
        let result = compare_documents(new_document, old_document, &self.compare.settings);
        let mut counts = [0_usize; 3];
        for difference in &result.differences {
            counts[difference.kind.row()] += 1;
        }
        let message = format!(
            "비교 완료: 변경 {} · 추가 {} · 제거 {} · {}ms (오류 {}건)",
            counts[0],
            counts[1],
            counts[2],
            started.elapsed().as_millis(),
            result.errors.len()
        );
        self.compare.status = message.clone();
        self.compare.result = Some(result);
        self.status = message;
        Ok(())
    }

    /// HTML 리포트를 백그라운드에서 만든다.
    ///
    /// # Errors
    ///
    /// 두 문서의 경로를 알 수 없으면 메시지를 돌려준다(경로 칸에서 연 문서만 리포트를 만든다).
    pub fn start_compare_report(&mut self) -> Result<PathBuf, String> {
        let Some(new_document) = self.document.as_ref() else {
            return Err("신버전 문서를 먼저 여세요".to_owned());
        };
        let Some(old_document) = self.compare.old.as_ref() else {
            return Err("구버전 문서를 먼저 여세요('A 열기')".to_owned());
        };
        if self.compare.report.is_some() {
            return Err("이미 리포트를 만드는 중이다".to_owned());
        }
        let stamp = timestamp_now();
        let folder = format!("compare-{}", stamp.replace([' ', ':', '-'], ""));
        let output = self.export_dir.join(folder);
        let request = ReportRequest {
            new_path: new_document.path().to_path_buf(),
            old_path: old_document.path().to_path_buf(),
            title: document_title(new_document),
            settings: self.compare.settings.clone(),
            output: output.clone(),
            timestamp: stamp,
        };
        self.compare.report = Some(ReportJob::spawn(request));
        self.compare.report_status = format!("리포트를 만드는 중… {}", output.display());
        self.status = self.compare.report_status.clone();
        Ok(output)
    }

    /// 리포트 작업을 확인하고 끝났으면 상태에 반영한다.
    pub fn poll_compare_report(&mut self) {
        let Some(job) = self.compare.report.as_mut() else {
            return;
        };
        let Some(outcome) = job.poll() else {
            return;
        };
        let output = job.output.clone();
        self.compare.report = None;
        match outcome {
            Ok(done) => {
                self.compare.report_status = report_summary(&done);
                self.compare.last_report = (!done.cancelled).then_some(output);
                self.status = format!(
                    "{} · {}",
                    self.compare.report_status,
                    self.compare
                        .last_report
                        .as_ref()
                        .map_or(String::new(), |path| path.display().to_string())
                );
            }
            Err(error) => {
                self.compare.report_status = format!("리포트를 만들지 못했다: {error}");
                self.status = self.compare.report_status.clone();
            }
        }
    }

    /// 리포트 작업을 취소한다.
    pub fn cancel_compare_report(&mut self) {
        if let Some(job) = self.compare.report.as_ref() {
            job.request_cancel();
            self.compare.report_status = "취소를 요청했다 — 지금 이미지를 마치면 멈춘다".to_owned();
        }
    }
}

/// 문서 이름(리포트 페이지 이름) — 폴더면 폴더 이름, 파일이면 확장자를 뗀 이름.
fn document_title(document: &Document) -> String {
    let title = document.title();
    title
        .rsplit_once('.')
        .filter(|(_, extension)| {
            extension.eq_ignore_ascii_case("wz") || extension.eq_ignore_ascii_case("ms")
        })
        .map_or_else(|| title.to_owned(), |(stem, _)| stem.to_owned())
}

/// `~`를 홈으로 바꾼다(경로 칸 편의).
fn shellexpand_home(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return Path::new(&home).join(rest).display().to_string();
    }
    path.to_owned()
}

/// `YYYY-MM-DD HH:MM:SS`(UTC — [`format_timestamp`]와 같은 표기).
fn timestamp_now() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    format_timestamp(seconds)
}

/// 유닉스 초를 `YYYY-MM-DD HH:MM:SS`로 쓴다(UTC).
#[must_use]
pub fn format_timestamp(seconds: u64) -> String {
    let days = seconds / 86_400;
    let remainder = seconds % 86_400;
    let (hour, minute, second) = (remainder / 3600, (remainder % 3600) / 60, remainder % 60);
    let (year, month, day) = civil_from_days(days as i64);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// 1970-01-01부터의 일 수를 달력 날짜로(H. Hinnant의 `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod real_fixture_tests {
    use super::{CompareSettings, compare_documents};
    use crate::document::Document;
    use wcr_core::compare::tree::PngComparison;
    use wcr_wz::testkit;

    fn temp_wz(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("wcr-cmp-{}-{}", std::process::id(), name));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join(format!("{name}.wz"));
        std::fs::write(&path, bytes).expect("픽스처");
        path
    }

    #[test]
    fn compares_two_written_documents_and_finds_the_fixture_differences() {
        let (new_bytes, old_bytes) = testkit::sample_compare_pair_bytes();
        let new_path = temp_wz("new", &new_bytes);
        let old_path = temp_wz("old", &old_bytes);
        let new_document = Document::open(&new_path).expect("new");
        let old_document = Document::open(&old_path).expect("old");
        let result = compare_documents(&new_document, &old_document, &CompareSettings::default());
        let paths: Vec<(String, &str)> = result
            .differences
            .iter()
            .map(|difference| (difference.path.clone(), difference.kind.label()))
            .collect();
        assert!(
            paths
                .iter()
                .any(|(path, kind)| path == "Mob.img" && *kind == "changed"),
            "{paths:?}"
        );
        assert!(
            paths
                .iter()
                .any(|(path, kind)| path == "Added.img" && *kind == "added"),
            "{paths:?}"
        );
        assert!(
            paths
                .iter()
                .any(|(path, kind)| path == "Removed.img" && *kind == "removed"),
            "{paths:?}"
        );
        let pixel = CompareSettings {
            png: PngComparison::Pixel,
            ..CompareSettings::default()
        };
        let _ = pixel;
    }
}
