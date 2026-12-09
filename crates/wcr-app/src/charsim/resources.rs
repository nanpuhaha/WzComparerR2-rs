//! WZ 리소스 캐시 — `_Canvas`(outlink)·잠재 옵션·등장 위치 (CHR-10).
//!
//! 카드 하나를 그리려면 옆 세트(`_Canvas`), `Item/ItemOption.img`, `Etc/Etc.wz`를 열어야 한다.
//! 모두 **한 번 열어 다시 쓰는** 캐시라 상태 계층에서 분리했다.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use wcr_core::chara::Potential;
use wcr_core::chara::tooltip::IconImage;
use wcr_render::tooltip::Rgba8Image;
use wcr_wz::{LoadOptions, WzCanvas, WzImage, WzNode, WzPackage, WzValue};

use super::find_data_root;

/// `_Canvas` 패키지 캐시 상한(메모리 상한 보호).
const MAX_CANVAS_PACKAGES: usize = 16;
/// `_Canvas` 이미지 하나를 가리키는 키(`패키지 경로`, `이미지 이름`).
///
/// 푼 outlink 캐시는 `Rc<WzImage>`를 직접 들고 있지 않고 이 키만 들고 있다. 이미지 자체는
/// [`MAX_CANVAS_IMAGES`]로 상한이 걸린 `images` 캐시가 갖는다(캐시 하나가 상한을 우회하지 않게).
type CanvasKey = (PathBuf, String);

/// 푼 outlink 하나(이미지 키 + 캔버스).
type ResolvedCanvas = Option<(CanvasKey, WzCanvas)>;

/// `_Canvas` 이미지 캐시 상한 — 열어 둔 그림을 노드마다 다시 파싱하지 않게 한다.
const MAX_CANVAS_IMAGES: usize = 64;
/// 푼 outlink 캐시 상한(같은 URL을 값·PNG로 두 번 묻는 것을 한 번으로 줄인다).
///
/// 항목은 `Rc<WzImage>`가 아니라 이미지 키만 들고 있어 가볍다(이미지는 `images` 상한을 따른다).
const MAX_RESOLVED_OUTLINKS: usize = 8192;

/// `_outlink` 아이콘 해석기 — 배포 세트의 `_Canvas`에서 실제 픽셀을 읽는다.
///
/// 최신 `Character.wz`는 아이콘 캔버스를 `_Canvas` 세트로 분리하고, 장비 이미지에는
/// `_outlink = "Character/Cap/_Canvas/01000000.img/info/iconRaw"`와 1×1 자리표시자만 둔다.
/// 1×1을 그대로 그리면 카드에 아이콘이 없는 것과 같다. 여기서는 outlink 경로의 `Set/분류`와
/// `_Canvas/` 뒤쪽을 나눠 **DATA 루트 기준** `Set/분류/_Canvas/_Canvas.wz`를 연다.
#[derive(Debug, Default)]
pub(crate) struct LinkedCanvasCache {
    /// 연 `_Canvas` 패키지 경로 → 패키지(열기 실패는 `None`).
    packages: BTreeMap<PathBuf, Option<WzPackage>>,
    /// FIFO 축출 순서.
    order: VecDeque<PathBuf>,
    /// 연 이미지 `(패키지 경로, 이미지 이름)` → 이미지(열기 실패는 `None`).
    ///
    /// 비교·리포트는 노드마다 `_outlink`를 풀므로, 여기서 캐시하지 않으면 이미지 하나를
    /// 수천 번 다시 파싱하게 된다.
    images: BTreeMap<(PathBuf, String), Option<Rc<WzImage>>>,
    /// 이미지 FIFO 축출 순서.
    image_order: VecDeque<(PathBuf, String)>,
    /// 푼 outlink `(문서 경로, outlink)` → (이미지, 캔버스). 리포트·비교는 같은 URL을 노드마다
    /// 되묻으므로(값 + PNG), 여기서 한 번 더 줄인다.
    resolved: BTreeMap<(PathBuf, String), ResolvedCanvas>,
    /// resolved FIFO 축출 순서.
    resolved_order: VecDeque<(PathBuf, String)>,
    /// 마지막 해석 실패 이유(탭 진단용).
    pub(super) last_error: Option<String>,
}

impl LinkedCanvasCache {
    /// outlink 하나를 해석한다.
    #[must_use]
    pub(super) fn icon(&mut self, document_path: &Path, outlink: &str) -> Option<IconImage> {
        const MARKER: &str = "/_Canvas/";
        // `..`가 섞인 경로는 DATA 루트 밖을 가리킬 수 있다 — 열지 않는다.
        if outlink_is_unsafe(outlink) {
            self.last_error = Some(format!("_outlink 경로에 `..`·드라이브가 있다: {outlink}"));
            return None;
        }
        let Some(position) = outlink.find(MARKER) else {
            self.last_error = Some(format!("_outlink 경로에 /_Canvas/가 없다: {outlink}"));
            return None;
        };
        let prefix = &outlink[..position];
        let inner = &outlink[position + MARKER.len()..];
        let mut parts = inner.split('/');
        let Some(image_name) = parts.next() else {
            self.last_error = Some(format!("_outlink 이미지 이름이 없다: {outlink}"));
            return None;
        };
        let inner_path = parts.collect::<Vec<_>>().join("/");
        if inner_path.is_empty() {
            self.last_error = Some(format!("_outlink 안쪽 경로가 없다: {outlink}"));
            return None;
        }

        let mut tried = Vec::new();
        for package_path in canvas_package_candidates(document_path, prefix) {
            tried.push(package_path.clone());
            if !package_path.is_file() {
                continue;
            }
            if !self.packages.contains_key(&package_path) {
                let opened = WzPackage::open_with(
                    &package_path,
                    LoadOptions {
                        use_base_wz: true,
                        auto_detect_ext_files: true,
                        use_split_wz: true,
                    },
                )
                .ok();
                while self.packages.len() >= MAX_CANVAS_PACKAGES {
                    let Some(oldest) = self.order.pop_front() else {
                        break;
                    };
                    self.packages.remove(&oldest);
                }
                self.order.push_back(package_path.clone());
                self.packages.insert(package_path.clone(), opened);
            }
            let Some(Some(package)) = self.packages.get(&package_path) else {
                continue;
            };
            let Some(node) = package.root.find(image_name) else {
                continue;
            };
            let Ok(canvas_image) = package.open_image(node) else {
                continue;
            };
            if let Some(icon) = canvas_in(&canvas_image, &canvas_image.root, &inner_path) {
                self.last_error = None;
                return Some(icon);
            }
        }
        self.last_error = Some(format!(
            "_Canvas에서 {image_name}/{inner_path}를 찾지 못했다 (시도: {})",
            tried
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        None
    }
}

/// `_outlink`가 가리키는 캔버스 하나(연 이미지와 캔버스 값) — 비교 엔진(CMP-02)도 같은 규칙을 쓴다.
///
/// `icon`과 같은 후보(`Set/분류/_Canvas/_Canvas.wz` → 문서 옆 `_Canvas`)를 쓰되, 비교는
/// 메타데이터(폭·높이·압축 길이)와 픽셀 원시 바이트가 필요해 캔버스 노드를 그대로 돌려준다.
impl LinkedCanvasCache {
    /// outlink를 해석해 (이미지, 캔버스 값)을 돌려준다.
    pub(crate) fn canvas(
        &mut self,
        document_path: &Path,
        outlink: &str,
    ) -> Option<(Rc<WzImage>, WzCanvas)> {
        let cache_key = (document_path.to_path_buf(), outlink.to_owned());
        if let Some(Some((image_key, canvas))) = self.resolved.get(&cache_key) {
            let image_key = image_key.clone();
            let canvas = canvas.clone();
            return self.image_rc(&image_key).map(|image| (image, canvas));
        }
        let resolved = self.resolve_canvas(document_path, outlink);
        while self.resolved.len() >= MAX_RESOLVED_OUTLINKS {
            let Some(oldest) = self.resolved_order.pop_front() else {
                break;
            };
            self.resolved.remove(&oldest);
        }
        self.resolved_order.push_back(cache_key.clone());
        self.resolved.insert(cache_key.clone(), resolved.clone());
        match resolved {
            Some((image_key, canvas)) => self.image_rc(&image_key).map(|image| (image, canvas)),
            None => None,
        }
    }

    /// 실제 해석(캐시 없이).
    fn resolve_canvas(
        &mut self,
        document_path: &Path,
        outlink: &str,
    ) -> Option<(CanvasKey, WzCanvas)> {
        const MARKER: &str = "/_Canvas/";
        if outlink_is_unsafe(outlink) {
            return None;
        }
        let position = outlink.find(MARKER)?;
        let prefix = &outlink[..position];
        let inner = &outlink[position + MARKER.len()..];
        let mut parts = inner.split('/');
        let image_name = parts.next()?;
        let inner_path = parts.collect::<Vec<_>>().join("/");
        if inner_path.is_empty() {
            return None;
        }

        for package_path in canvas_package_candidates(document_path, prefix) {
            if !package_path.is_file() {
                continue;
            }
            if !self.packages.contains_key(&package_path) {
                let opened = WzPackage::open_with(
                    &package_path,
                    LoadOptions {
                        use_base_wz: true,
                        auto_detect_ext_files: true,
                        use_split_wz: true,
                    },
                )
                .ok();
                while self.packages.len() >= MAX_CANVAS_PACKAGES {
                    let Some(oldest) = self.order.pop_front() else {
                        break;
                    };
                    self.packages.remove(&oldest);
                }
                self.order.push_back(package_path.clone());
                self.packages.insert(package_path.clone(), opened);
            }
            let Some(Some(package)) = self.packages.get(&package_path) else {
                continue;
            };
            let key = (package_path.clone(), image_name.to_owned());
            if !self.images.contains_key(&key) {
                let opened = package
                    .root
                    .find(image_name)
                    .and_then(|node| package.open_image(node).ok())
                    .map(Rc::new);
                while self.images.len() >= MAX_CANVAS_IMAGES {
                    let Some(oldest) = self.image_order.pop_front() else {
                        break;
                    };
                    self.images.remove(&oldest);
                }
                self.image_order.push_back(key.clone());
                self.images.insert(key.clone(), opened);
            }
            let Some(Some(image)) = self.images.get(&key) else {
                continue;
            };
            let canvas = image
                .root
                .find_path(&inner_path)
                .and_then(|node| match &node.value {
                    WzValue::Canvas(canvas) => Some(canvas.clone()),
                    _ => None,
                });
            let _ = image;
            let Some(canvas) = canvas else {
                continue;
            };
            return Some((key, canvas));
        }
        None
    }

    /// `images` 캐시에서 이미지를 꺼낸다. 축출됐으면 열려 있는 패키지에서 다시 연다.
    fn image_rc(&mut self, key: &CanvasKey) -> Option<Rc<WzImage>> {
        if let Some(Some(image)) = self.images.get(key) {
            return Some(Rc::clone(image));
        }
        let package = self.packages.get(&key.0)?.as_ref()?;
        let opened = package
            .root
            .find(&key.1)
            .and_then(|node| package.open_image(node).ok())
            .map(Rc::new);
        if opened.is_some() {
            while self.images.len() >= MAX_CANVAS_IMAGES {
                let Some(oldest) = self.image_order.pop_front() else {
                    break;
                };
                self.images.remove(&oldest);
            }
            self.image_order.push_back(key.clone());
        }
        let image = opened.clone();
        self.images.insert(key.clone(), opened);
        image
    }
}

/// `_outlink` 경로가 DATA 루트 밖을 가리킬 수 있는가.
///
/// Windows에서는 `\`도 경로 구분자이며 선두 `\`·`\\server\share`·`/`는 `Path::join`에서
/// `root`를 덮어쓴다. 선두 구분자, `.`/`..`, 드라이브 콜론(`C:`)을 모두 차단한다.
pub(super) fn outlink_is_unsafe(outlink: &str) -> bool {
    if outlink.is_empty() || outlink.starts_with(['/', '\\']) {
        return true;
    }
    outlink
        .split(['/', '\\'])
        .any(|segment| matches!(segment, ".." | ".") || segment.contains(':'))
}

fn is_normal_component(segment: &str) -> bool {
    if segment.is_empty()
        || segment.contains(':')
        || segment.contains('\\')
        || segment.contains('/')
    {
        return false;
    }
    let mut components = Path::new(segment).components();
    matches!(components.next(), Some(std::path::Component::Normal(_)))
        && components.next().is_none()
}

/// outlink의 `Set/분류` 접두로 `_Canvas.wz` 후보를 만든다.
pub(super) fn canvas_package_candidates(document_path: &Path, prefix: &str) -> Vec<PathBuf> {
    if outlink_is_unsafe(prefix) {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    let segments: Vec<&str> = prefix
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect();
    if segments.iter().all(|part| is_normal_component(part))
        && let Some((set, rest)) = segments.split_first()
        && let Some(root) = find_data_root(document_path)
    {
        let mut folder = root.join(set);
        for part in rest {
            folder = folder.join(part);
        }
        candidates.push(folder.join("_Canvas").join("_Canvas.wz"));
        candidates.push(folder.join("_Canvas.wz"));
    }
    // 문서 옆 `_Canvas`(Slice 1 방식)도 마지막 후보로 둔다.
    let folder = if document_path.is_dir() {
        document_path.to_path_buf()
    } else {
        document_path
            .parent()
            .map_or_else(PathBuf::new, Path::to_path_buf)
    };
    candidates.push(folder.join("_Canvas").join("_Canvas.wz"));
    candidates.push(folder.join("_Canvas.wz"));
    candidates
}

/// `_inlink`/`_outlink` 값을 읽는다.
pub(super) fn link_value(node: &WzNode, name: &str) -> Option<String> {
    match &node.find(name)?.value {
        WzValue::String(text) => Some(text.clone()),
        _ => None,
    }
}

/// 이미지 안 경로의 캔버스를 [`IconImage`]로 디코드한다(`_inlink`도 따라간다).
pub(super) fn canvas_in(image: &WzImage, root: &WzNode, path: &str) -> Option<IconImage> {
    let node = root.find_path(path)?;
    if let WzValue::String(target) = node
        .find("_inlink")
        .map(|child| child.value.clone())
        .unwrap_or(WzValue::None)
        && let Some(linked) = root.find_path(&target)
        && let WzValue::Canvas(canvas) = &linked.value
    {
        return decode_canvas_icon(image, canvas, &target);
    }
    let WzValue::Canvas(canvas) = &node.value else {
        return None;
    };
    decode_canvas_icon(image, canvas, path)
}

/// 캔버스 하나를 [`IconImage`]로 디코드한다.
///
/// 2배 이상 배율은 원본 `GearGraphics.EnlargeBitmap`처럼 **픽셀 복제로 미리** 늘린다
/// (`Rgba8Image::enlarge_nearest`의 프로덕션 호출치).
pub(super) fn decode_canvas_icon(
    image: &WzImage,
    canvas: &wcr_wz::WzCanvas,
    path: &str,
) -> Option<IconImage> {
    let pixels = image.decode_canvas(canvas).ok()?;
    let scale = u32::try_from(canvas.actual_scale()).unwrap_or(1).max(1);
    let base = Rgba8Image {
        width: pixels.width,
        height: pixels.height,
        pixels: pixels.rgba8,
    };
    let (width, height, rgba, scale) = if scale > 1 {
        let enlarged = base.enlarge_nearest(scale);
        (enlarged.width, enlarged.height, enlarged.pixels, 1)
    } else {
        (base.width, base.height, base.pixels, scale)
    };
    Some(IconImage {
        width,
        height,
        scale,
        rgba,
        alt: path.rsplit('/').next().unwrap_or(path).to_owned(),
    })
}

// ---------------------------------------------------------------------------
// 잠재 옵션(Item/ItemOption.img)
// ---------------------------------------------------------------------------

/// `Item/ItemOption.img`를 한 번 열어 두는 캐시.
#[derive(Debug, Default)]
pub(super) struct OptionImages {
    opened_for: Option<PathBuf>,
    image: Option<WzImage>,
    /// 열기 실패 이유(진단).
    pub(super) error: Option<String>,
}

impl OptionImages {
    fn ensure(&mut self, data_root: Option<&Path>) {
        let Some(root) = data_root else {
            return;
        };
        if self.opened_for.as_deref() == Some(root) {
            return;
        }
        self.opened_for = Some(root.to_path_buf());
        self.image = None;
        self.error = None;
        let path = root.join("Item").join("Item.wz");
        if !path.is_file() {
            self.error = Some(format!("{}가 없다", path.display()));
            return;
        }
        let package = match WzPackage::open_with(
            &path,
            LoadOptions {
                use_base_wz: true,
                auto_detect_ext_files: true,
                use_split_wz: true,
            },
        ) {
            Ok(package) => package,
            Err(error) => {
                self.error = Some(format!("{}: {error}", path.display()));
                return;
            }
        };
        let Some(node) = package.root.find("ItemOption.img") else {
            self.error = Some("Item.wz에 ItemOption.img가 없다".to_owned());
            return;
        };
        match package.open_image(node) {
            Ok(image) => self.image = Some(image),
            Err(error) => self.error = Some(format!("ItemOption.img: {error}")),
        }
    }

    /// 옵션 코드·레벨의 잠재 옵션.
    #[must_use]
    pub(super) fn potential(
        &mut self,
        data_root: Option<&Path>,
        option: i32,
        level: i32,
    ) -> Option<Potential> {
        if option == 0 {
            return None;
        }
        self.ensure(data_root);
        let image = self.image.as_ref()?;
        let node = image.root.find(&format!("{option:06}"))?;
        Potential::from_node(option, node, level)
    }
}

// ---------------------------------------------------------------------------
// 몹/NPC 등장 위치(Etc/Etc.wz)
// ---------------------------------------------------------------------------

/// `Etc/Etc.wz`의 `MobLocation.img`·`NpcLocation.img` 표.
#[derive(Debug, Default)]
pub(super) struct LocationTables {
    opened_for: Option<PathBuf>,
    mob: BTreeMap<i32, Vec<i32>>,
    npc: BTreeMap<i32, Vec<i32>>,
    /// 열기 실패 이유(진단).
    pub(super) error: Option<String>,
}

impl LocationTables {
    fn ensure(&mut self, data_root: Option<&Path>) {
        let Some(root) = data_root else {
            return;
        };
        if self.opened_for.as_deref() == Some(root) {
            return;
        }
        self.opened_for = Some(root.to_path_buf());
        let path = root.join("Etc").join("Etc.wz");
        // 새 루트에 `Etc.wz`가 없으면 예전 루트의 표를 비운다(다른 문서의 위치가 남았다).
        self.mob.clear();
        self.npc.clear();
        self.error = None;
        if !path.is_file() {
            self.error = Some(format!("{}가 없다", path.display()));
            return;
        }
        let package = match WzPackage::open_with(
            &path,
            LoadOptions {
                use_base_wz: true,
                auto_detect_ext_files: true,
                use_split_wz: true,
            },
        ) {
            Ok(package) => package,
            Err(error) => {
                self.error = Some(format!("{}: {error}", path.display()));
                return;
            }
        };
        self.mob = read_location_image(&package, "MobLocation.img");
        self.npc = read_location_image(&package, "NpcLocation.img");
    }

    /// 몹이 등장하는 맵 ID 목록.
    #[must_use]
    pub(super) fn mob_locations(&mut self, data_root: Option<&Path>, id: i32) -> Vec<i32> {
        self.ensure(data_root);
        self.mob.get(&id).cloned().unwrap_or_default()
    }

    /// NPC가 등장하는 맵 ID 목록.
    #[must_use]
    pub(super) fn npc_locations(&mut self, data_root: Option<&Path>, id: i32) -> Vec<i32> {
        self.ensure(data_root);
        self.npc.get(&id).cloned().unwrap_or_default()
    }
}

pub(super) fn read_location_image(
    package: &WzPackage,
    image_name: &str,
) -> BTreeMap<i32, Vec<i32>> {
    let mut table = BTreeMap::new();
    let Some(node) = package.root.find(image_name) else {
        return table;
    };
    let Ok(image) = package.open_image(node) else {
        return table;
    };
    for entry in &image.root.children {
        let Ok(id) = entry.name.trim_end_matches(".img").parse::<i32>() else {
            continue;
        };
        let mut maps = Vec::new();
        for map in &entry.children {
            if let Some(value) = wcr_core::chara::value::read_int(map) {
                maps.push(value);
            }
        }
        if !maps.is_empty() {
            table.insert(id, maps);
        }
    }
    table
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{canvas_package_candidates, outlink_is_unsafe};

    #[test]
    fn outlink_blocks_unc_drive_root_and_dot_traversal() {
        assert!(outlink_is_unsafe(""));
        assert!(outlink_is_unsafe(
            "\\\\attacker\\share/_Canvas/0100.img/icon"
        ));
        assert!(outlink_is_unsafe("\\Windows\\Temp/_Canvas/0100.img/icon"));
        assert!(outlink_is_unsafe("/etc/passwd/_Canvas/0100.img/icon"));
        assert!(outlink_is_unsafe("C:/Windows/_Canvas/0100.img/icon"));
        assert!(outlink_is_unsafe("Character\\..\\_Canvas/0100.img/icon"));
        assert!(!outlink_is_unsafe(
            "Character/Cap/_Canvas/01000000.img/info/iconRaw"
        ));

        let doc = Path::new("/tmp/fake/Character/Cap/Cap.wz");
        assert!(canvas_package_candidates(doc, "\\\\attacker\\share").is_empty());
        assert!(canvas_package_candidates(doc, "\\Windows\\Temp").is_empty());
        assert!(canvas_package_candidates(doc, "/abs/path").is_empty());
    }
}
