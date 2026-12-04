//! CharaSim 보조 리소스(`String.wz`, `_Canvas`, `ItemOption.img`, `MobLocation`/`NpcLocation`).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use wcr_core::chara::Potential;
use wcr_core::chara::tooltip::IconImage;
use wcr_core::string_linker::{SourceArea, StringLinker};
use wcr_wz::{LoadOptions, WzImage, WzNode, WzPackage, WzValue};

/// `DATA` 루트를 찾을 때 올라가 보는 상위 폴더 수.
const DATA_ROOT_SEARCH_DEPTH: usize = 5;
/// `String.wz`를 찾을 때 올라가 보는 상위 폴더 수.
const STRING_SEARCH_DEPTH: usize = 3;
/// `_inlink` 최대 추적 횟수(순환 참조 방지).
pub(crate) const MAX_LINK_HOPS: usize = 8;

/// `_outlink` 아이콘 해석기 — 배포 세트의 `_Canvas`에서 실제 픽셀을 읽는다.
///
/// 최신 `Character.wz`는 아이콘 캔버스를 `_Canvas` 세트로 분리하고, 장비 이미지에는
/// `_outlink = "Character/Cap/_Canvas/01000000.img/info/iconRaw"`와 1×1 자리표시자만 둔다.
/// 1×1을 그대로 그리면 카드에 아이콘이 없는 것과 같다. 여기서는 outlink 경로의 `Set/분류`와
/// `_Canvas/` 뒤쪽을 나눠 **DATA 루트 기준** `Set/분류/_Canvas/_Canvas.wz`를 연다.
#[derive(Debug, Default)]
pub struct LinkedCanvasCache {
    /// 연 `_Canvas` 패키지 경로 → 패키지(열기 실패는 `None`).
    packages: BTreeMap<PathBuf, Option<WzPackage>>,
    /// 마지막 해석 실패 이유(탭 진단용).
    pub last_error: Option<String>,
}

impl LinkedCanvasCache {
    /// 캐시를 비운다(문서 전환 시).
    pub fn clear(&mut self) {
        self.packages.clear();
        self.last_error = None;
    }

    /// outlink 하나를 해석한다.
    #[must_use]
    pub fn icon(&mut self, document_path: &Path, outlink: &str) -> Option<IconImage> {
        const MARKER: &str = "/_Canvas/";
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

        let Some(candidates) = canvas_package_candidates(document_path, prefix) else {
            self.last_error = Some(format!("안전하지 않은 _outlink 경로: {outlink}"));
            return None;
        };

        let mut tried = Vec::new();
        for package_path in candidates {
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

fn is_safe_path_segment(segment: &str) -> bool {
    if segment.is_empty() || segment.contains('\\') || segment.contains(':') {
        return false;
    }
    let mut components = Path::new(segment).components();
    matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(_)), None)
    )
}

/// outlink의 `Set/분류` 접두로 `_Canvas.wz` 후보를 만든다. 경로 탈출(`..`, 루트 등)은 거부한다.
pub(crate) fn canvas_package_candidates(
    document_path: &Path,
    prefix: &str,
) -> Option<Vec<PathBuf>> {
    let mut safe_segments = Vec::new();
    for segment in prefix.split('/').filter(|part| !part.is_empty()) {
        if !is_safe_path_segment(segment) {
            return None;
        }
        safe_segments.push(segment);
    }

    let mut candidates = Vec::new();
    if let Some((&set, rest)) = safe_segments.split_first()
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
    Some(candidates)
}

/// 노드에서 문자열 자식을 읽는다.
pub(crate) fn string_child(node: &WzNode, name: &str) -> Option<String> {
    match &node.find(name)?.value {
        WzValue::String(text) => Some(text.clone()),
        _ => None,
    }
}

/// 이미지 안 경로의 캔버스를 [`IconImage`]로 디코드한다(`_inlink`도 따라간다).
pub(crate) fn canvas_in(image: &WzImage, root: &WzNode, path: &str) -> Option<IconImage> {
    let mut current = root.find_path(path)?;
    let mut current_path = path.to_owned();
    for _ in 0..MAX_LINK_HOPS {
        if let Some(target) = string_child(current, "_inlink") {
            let next = image
                .root
                .find_path(&target)
                .or_else(|| root.find_path(&target))?;
            current = next;
            current_path = target;
            continue;
        }
        let WzValue::Canvas(canvas) = &current.value else {
            return None;
        };
        return decode_canvas_icon(image, canvas, &current_path);
    }
    None
}

/// 캔버스 하나를 [`IconImage`]로 디코드한다.
pub(crate) fn decode_canvas_icon(
    image: &WzImage,
    canvas: &wcr_wz::WzCanvas,
    path: &str,
) -> Option<IconImage> {
    let pixels = image.decode_canvas(canvas).ok()?;
    let scale = u32::try_from(canvas.actual_scale()).unwrap_or(1).max(1);
    Some(IconImage {
        width: pixels.width,
        height: pixels.height,
        scale,
        rgba: pixels.rgba8,
        alt: path.rsplit('/').next().unwrap_or(path).to_owned(),
    })
}

/// `info/iconRaw` → 카드 아이콘(직접 캔버스·`_inlink`일 때만).
#[must_use]
pub fn icon_from(root: &WzNode, path: &str, image: &WzImage) -> Option<IconImage> {
    canvas_in(image, root, path)
}

/// 문서 경로에서 `DATA` 루트를 찾는다.
///
/// 표지: `String/String.wz`가 있거나, `Character/`·`Item/`·`Mob/` 폴더가 함께 있다.
/// `DATA/Character/Cap/Cap.wz`에서 위로 두 번이면 `DATA`, `DATA/Packs/Mob_00000.ms`에서 한 번이면 `DATA`.
#[must_use]
pub fn find_data_root(document_path: &Path) -> Option<PathBuf> {
    let mut folder = if document_path.is_dir() {
        document_path.to_path_buf()
    } else {
        document_path.parent()?.to_path_buf()
    };
    for _ in 0..=DATA_ROOT_SEARCH_DEPTH {
        let has_string = folder.join("String").join("String.wz").is_file();
        let has_sets = folder.join("Character").is_dir()
            && folder.join("Item").is_dir()
            && (folder.join("Mob").is_dir() || folder.join("String").is_dir());
        if has_string || has_sets {
            return Some(folder);
        }
        match folder.parent() {
            Some(parent) => folder = parent.to_path_buf(),
            None => break,
        }
    }
    None
}

/// `String.wz` 후보 경로(우선순위 순).
///
/// 문서 폴더(디렉터리면 자기 자신, 파일이면 상위 폴더)에서 시작해 **위로 세 단계**까지 본다.
/// 배포 세트는 `Character/Cap/Cap.wz`처럼 분류마다 폴더가 갈리고 `String.wz`는 루트의 `String/`에
/// 있으므로, 옆 폴더만 보면 이름이 전부 `(null)`이 된다.
#[must_use]
pub fn string_candidates(document_path: &Path) -> Vec<PathBuf> {
    let mut folder = if document_path.is_dir() {
        document_path
    } else {
        let Some(parent) = document_path.parent() else {
            return Vec::new();
        };
        parent
    };
    let mut out = Vec::new();
    for _ in 0..=STRING_SEARCH_DEPTH {
        out.push(folder.join("String.wz"));
        out.push(folder.join("String").join("String.wz"));
        match folder.parent() {
            Some(parent) => folder = parent,
            None => break,
        }
    }
    out
}

/// 문서 옆에서 `String.wz`를 찾는다.
#[must_use]
pub fn find_string_wz(document_path: &Path) -> Option<PathBuf> {
    string_candidates(document_path)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

/// `String.wz`의 모든 이미지를 사전에 넣는다(원본 `StringLinker.Load(stringNode, …)`).
///
/// # Errors
///
/// 패키지를 열지 못하면 메시지. 이미지 하나가 깨져도 나머지는 계속 넣는다(오류는 건너뛴다).
pub fn load_string_wz(path: &Path, linker: &mut StringLinker) -> Result<usize, String> {
    let package = WzPackage::open_with(
        path,
        LoadOptions {
            use_base_wz: true,
            auto_detect_ext_files: true,
            use_split_wz: true,
        },
    )
    .map_err(|error| format!("{}: {error}", path.display()))?;

    let mut count = 0;
    for node in &package.root.children {
        if !matches!(node.value, WzValue::Image(_)) {
            continue;
        }
        let Ok(image) = package.open_image(node) else {
            continue;
        };
        count += linker.load_image(SourceArea::String, &node.name, &image.root, false);
    }
    Ok(count)
}

// ---------------------------------------------------------------------------
// 잠재 옵션(Item/ItemOption.img)
// ---------------------------------------------------------------------------

/// `Item/ItemOption.img`를 한 번 열어 두는 캐시.
#[derive(Debug, Default)]
pub struct OptionImages {
    opened_for: Option<PathBuf>,
    image: Option<WzImage>,
    /// 열기 실패 이유(진단).
    pub error: Option<String>,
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
    pub fn potential(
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
pub struct LocationTables {
    opened_for: Option<PathBuf>,
    mob: BTreeMap<i32, Vec<i32>>,
    npc: BTreeMap<i32, Vec<i32>>,
    /// 열기 실패 이유(진단).
    pub error: Option<String>,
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
        self.mob.clear();
        self.npc.clear();
        self.error = None;
        let path = root.join("Etc").join("Etc.wz");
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
    pub fn mob_locations(&mut self, data_root: Option<&Path>, id: i32) -> Vec<i32> {
        self.ensure(data_root);
        self.mob.get(&id).cloned().unwrap_or_default()
    }

    /// NPC가 등장하는 맵 ID 목록.
    #[must_use]
    pub fn npc_locations(&mut self, data_root: Option<&Path>, id: i32) -> Vec<i32> {
        self.ensure(data_root);
        self.npc.get(&id).cloned().unwrap_or_default()
    }
}

fn read_location_image(package: &WzPackage, image_name: &str) -> BTreeMap<i32, Vec<i32>> {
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

    use super::{
        LocationTables, canvas_package_candidates, find_data_root, find_string_wz,
        string_candidates,
    };

    #[test]
    fn string_candidates_are_ordered() {
        let candidates = string_candidates(Path::new("/data/Item/Item.wz"));
        assert_eq!(candidates[0], Path::new("/data/Item/String.wz"));
        assert_eq!(candidates[1], Path::new("/data/Item/String/String.wz"));
        assert_eq!(candidates[2], Path::new("/data/String.wz"));
        assert_eq!(candidates[3], Path::new("/data/String/String.wz"));
    }

    #[test]
    fn string_candidates_walk_up_for_category_sets() {
        let candidates = string_candidates(Path::new("/root/Data/Character/Cap/Cap.wz"));
        assert!(
            candidates.contains(&Path::new("/root/Data/String/String.wz").to_path_buf()),
            "상위 폴더의 String/String.wz를 보지 않는다: {candidates:?}"
        );
    }

    #[test]
    fn string_candidates_include_directory_document_itself() {
        let temp = std::env::temp_dir().join(format!("wcr-dir-str-{}", std::process::id()));
        std::fs::create_dir_all(&temp).expect("temp dir");
        let candidates = string_candidates(&temp);
        assert_eq!(candidates[0], temp.join("String.wz"));
        assert_eq!(candidates[1], temp.join("String").join("String.wz"));
        std::fs::remove_dir_all(&temp).ok();
    }

    #[test]
    fn missing_string_wz_is_none() {
        assert!(find_string_wz(Path::new("/no/such/folder/Item.wz")).is_none());
    }

    #[test]
    fn data_root_is_found_from_nested_sets() {
        let temp = std::env::temp_dir().join(format!("wcr-data-root-{}", std::process::id()));
        std::fs::create_dir_all(temp.join("String")).expect("String");
        std::fs::create_dir_all(temp.join("Character").join("Cap")).expect("Cap");
        std::fs::create_dir_all(temp.join("Item")).expect("Item");
        std::fs::write(temp.join("String").join("String.wz"), b"x").expect("String.wz");
        let root = find_data_root(&temp.join("Character").join("Cap").join("Cap.wz"));
        assert_eq!(root.as_deref(), Some(temp.as_path()));
        std::fs::remove_dir_all(&temp).ok();
    }

    #[test]
    fn outlink_candidates_prefer_the_data_set_canvas_and_reject_traversal() {
        let temp = std::env::temp_dir().join(format!("wcr-outlink-{}", std::process::id()));
        std::fs::create_dir_all(temp.join("String")).expect("String");
        std::fs::create_dir_all(temp.join("Character").join("Cap")).expect("Character");
        std::fs::create_dir_all(temp.join("Item")).expect("Item");
        std::fs::write(temp.join("String").join("String.wz"), b"x").expect("String.wz");
        let candidates = canvas_package_candidates(
            &temp.join("Character").join("Character.wz"),
            "Character/Cap",
        )
        .expect("안전한 경로");
        assert_eq!(
            candidates[0],
            temp.join("Character")
                .join("Cap")
                .join("_Canvas")
                .join("_Canvas.wz")
        );
        assert!(
            canvas_package_candidates(
                &temp.join("Character").join("Character.wz"),
                "../../etc/passwd"
            )
            .is_none()
        );
        assert!(
            canvas_package_candidates(
                &temp.join("Character").join("Character.wz"),
                "Character\\..\\Cap"
            )
            .is_none()
        );
        std::fs::remove_dir_all(&temp).ok();
    }

    #[test]
    fn location_tables_clear_previous_root_when_new_root_lacks_etc() {
        let mut tables = LocationTables::default();
        tables.mob.insert(100_100, vec![100_000_000]);
        let missing = Path::new("/no/such/data/root");
        assert!(tables.mob_locations(Some(missing), 100_100).is_empty());
        assert!(tables.error.is_some());
    }
}
