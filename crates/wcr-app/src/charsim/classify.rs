//! CharaSim 영역 판별과 모델 루트 탐색.
//!
//! 선택한 노드가 무엇인지는 파일 이름·경로·트리 위치로 판단한다([`detect_area_for_path`]).
//! ID 대역만 보면 `Item.wz` 안의 `01002000.img`(픽스처)처럼 실제로 없는 조합에서도 장비로
//! 잘못 읽히므로, 배포 폴더 구조(`Character/`, `Item/`, `Mob/`, `Npc/`, `Skill/`, `Etc/SetItemInfo.img`)를
//! 먼저 본다. 판단이 서지 않으면 카드를 만들지 않는다.

use std::path::Path;

use wcr_wz::WzNode;

/// 카드 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharaSimKind {
    /// 장비.
    Gear,
    /// 아이템(비장비).
    Item,
    /// 스킬.
    Skill,
    /// 몹.
    Mob,
    /// NPC.
    Npc,
    /// 세트 아이템.
    SetItem,
}

impl CharaSimKind {
    /// 화면 표시 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gear => "장비",
            Self::Item => "아이템",
            Self::Skill => "스킬",
            Self::Mob => "몹",
            Self::Npc => "NPC",
            Self::SetItem => "세트",
        }
    }

    /// 호환용 변환(`CharaSimArea` 별칭 호출부 유지).
    #[must_use]
    pub const fn kind(self) -> Self {
        self
    }
}

/// 노드가 속한 WZ 세트(배포 폴더). [`CharaSimKind`]와 동일한 집합이다.
pub type CharaSimArea = CharaSimKind;

/// 문서 이름·루트 폴더·이미지 이름으로 세트를 판단한다.
///
/// 우선순위: 비모델 패키지(`String.wz` 등) 배제 → `SetItemInfo.img` → 문서 파일 이름 → 트리 첫 폴더 이름.
/// 알 수 없으면 `None`(카드를 만들지 않는다 — ID만 보고 넘겨짚지 않는다).
#[must_use]
pub fn detect_area(
    document_title: &str,
    root_name: Option<&str>,
    image_name: Option<&str>,
) -> Option<CharaSimArea> {
    detect_area_inner(None, document_title, root_name, image_name)
}

/// 문서 경로까지 함께 보고 세트를 판단한다(`DATA/Etc/Etc.wz`와 `DATA/Item/Etc/Etc.wz` 구분).
#[must_use]
pub fn detect_area_for_path(
    document_path: &Path,
    document_title: &str,
    root_name: Option<&str>,
    image_name: Option<&str>,
) -> Option<CharaSimArea> {
    detect_area_inner(Some(document_path), document_title, root_name, image_name)
}

fn detect_area_inner(
    document_path: Option<&Path>,
    document_title: &str,
    root_name: Option<&str>,
    image_name: Option<&str>,
) -> Option<CharaSimArea> {
    let doc_stem = normalize_set_stem(document_title);
    if is_non_charsim_package(&doc_stem) {
        return None;
    }
    if image_name.is_some_and(|name| name.eq_ignore_ascii_case("SetItemInfo.img")) {
        return Some(CharaSimArea::SetItem);
    }
    if doc_stem == "etc" {
        return document_path
            .is_some_and(has_item_ancestor)
            .then_some(CharaSimArea::Item);
    }
    if let Some(area) = area_of_set_name(&doc_stem) {
        return Some(area);
    }
    let root_stem = root_name.map(normalize_set_stem)?;
    if is_non_charsim_package(&root_stem) {
        return None;
    }
    area_of_set_name(&root_stem)
}

fn normalize_set_stem(name: &str) -> String {
    let base = name.split('(').next().unwrap_or(name).trim();
    let lower = base.to_ascii_lowercase();
    let without_ext = if lower.ends_with(".wz") || lower.ends_with(".ms") {
        &lower[..lower.len() - 3]
    } else {
        lower.as_str()
    };
    if let Some((head, tail)) = without_ext.rsplit_once('_')
        && !head.is_empty()
        && !tail.is_empty()
        && tail.bytes().all(|byte| byte.is_ascii_digit())
    {
        return head.to_owned();
    }
    without_ext.to_owned()
}

fn is_non_charsim_package(stem: &str) -> bool {
    matches!(
        stem,
        "string" | "ui" | "map" | "sound" | "effect" | "morph" | "quest" | "reactor"
    )
}

fn has_item_ancestor(document_path: &Path) -> bool {
    let start = if document_path.is_dir() {
        Some(document_path)
    } else {
        document_path.parent()
    };
    let Some(parent) = start else {
        return false;
    };
    parent.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .is_some_and(|name| name.eq_ignore_ascii_case("item"))
    })
}

fn matches_set_prefix(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.bytes().all(|byte| byte.is_ascii_digit()))
}

fn area_of_set_name(name: &str) -> Option<CharaSimArea> {
    if matches_set_prefix(name, "character")
        || CHARACTER_CATEGORIES
            .iter()
            .any(|category| matches_set_prefix(name, category))
    {
        return Some(CharaSimArea::Gear);
    }
    if matches_set_prefix(name, "item")
        || ITEM_CATEGORIES
            .iter()
            .any(|category| matches_set_prefix(name, category))
    {
        return Some(CharaSimArea::Item);
    }
    if matches_set_prefix(name, "mob") {
        return Some(CharaSimArea::Mob);
    }
    if matches_set_prefix(name, "npc") {
        return Some(CharaSimArea::Npc);
    }
    if matches_set_prefix(name, "skill") {
        return Some(CharaSimArea::Skill);
    }
    None
}

/// `DATA/Item/<분류>` 폴더 이름(`Etc`는 `DATA/Etc/Etc.wz`와 겹치므로 경로 조상으로 구분한다).
const ITEM_CATEGORIES: &[&str] = &["cash", "consume", "install", "pet", "special"];

/// `DATA/Character/<분류>` 폴더 이름(장비 세트를 분류별로 열었을 때 문서 이름이 이 값이다).
///
/// 실제 배포본은 `Character/Cap/Cap.wz`처럼 분류 폴더마다 문서를 나눈다. 문서 이름만 보고도
/// 장비임을 알아야 `_outlink` 아이콘과 `String.wz/Eqp.img`를 쓸 수 있다.
const CHARACTER_CATEGORIES: &[&str] = &[
    "accessory",
    "afterimage",
    "android",
    "arcaneforce",
    "authenticforce",
    "bits",
    "cap",
    "cape",
    "coat",
    "dragon",
    "equipbag",
    "face",
    "glove",
    "hair",
    "longcoat",
    "mechanic",
    "pants",
    "petequip",
    "ring",
    "shield",
    "shoes",
    "tamingmob",
    "weapon",
];

/// 선택한 노드의 모델 루트(이미지 안 경로, ID)를 찾는다.
///
/// 선택이 `info/price`처럼 깊어도 위로 올라가며 그 종류의 모델 모양을 찾는다.
/// `inner_path`는 빈 문자열이면 이미지 루트다.
#[must_use]
pub fn find_model_root(
    kind: CharaSimKind,
    image_root: &WzNode,
    image_name: &str,
    inner_path: &str,
) -> Option<(String, i32)> {
    let mut candidates: Vec<String> = vec![String::new()];
    let mut current = String::new();
    for component in inner_path.split('/').filter(|part| !part.is_empty()) {
        if !current.is_empty() {
            current.push('/');
        }
        current.push_str(component);
        candidates.push(current.clone());
    }
    for path in candidates.iter().rev() {
        let node = if path.is_empty() {
            image_root
        } else {
            match image_root.find_path(path) {
                Some(node) => node,
                None => continue,
            }
        };
        let name = if path.is_empty() && node.name.is_empty() {
            image_name
        } else {
            node.name.as_str()
        };
        if let Some(id) = node_id(kind, name)
            && matches_node(kind, node, path, image_name)
        {
            return Some((path.clone(), id));
        }
    }
    None
}

pub(crate) fn node_id(kind: CharaSimKind, name: &str) -> Option<i32> {
    let stem = name.strip_suffix(".img").unwrap_or(name);
    if kind == CharaSimKind::SetItem {
        let digits_part = stem.strip_prefix('-').unwrap_or(stem);
        if digits_part.is_empty() || !digits_part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        return stem.parse().ok();
    }
    if stem.is_empty() || !stem.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let digits = stem.len();
    let id: i32 = stem.parse().ok()?;
    let ok = match kind {
        CharaSimKind::Gear => digits == 8,
        CharaSimKind::Item => (6..=8).contains(&digits),
        CharaSimKind::Mob | CharaSimKind::Npc | CharaSimKind::Skill => digits >= 7,
        CharaSimKind::SetItem => true,
    };
    ok.then_some(id)
}

fn is_four_digit_category_image(image_name: &str) -> bool {
    let stem = image_name.strip_suffix(".img").unwrap_or(image_name);
    stem.len() == 4 && stem.bytes().all(|byte| byte.is_ascii_digit())
}

pub(crate) fn matches_node(
    kind: CharaSimKind,
    node: &WzNode,
    path: &str,
    image_name: &str,
) -> bool {
    match kind {
        CharaSimKind::Gear => node.find("info").is_some(),
        CharaSimKind::Item => {
            if node.find("info").is_some() {
                return true;
            }
            // 실제 `Item/Special/0910.img/09100000`처럼 분류 이미지 바로 아래에 `info` 없는 항목 허용.
            !path.is_empty()
                && !path.contains('/')
                && !node.children.is_empty()
                && is_four_digit_category_image(image_name)
        }
        CharaSimKind::Mob | CharaSimKind::Npc => node.find("info").is_some(),
        CharaSimKind::Skill => {
            node.find("common").is_some()
                || node.find("level").is_some()
                || node.find("icon").is_some()
        }
        CharaSimKind::SetItem => {
            node.find("setItemName").is_some()
                || node.find("ItemID").is_some()
                || node.find("Effect").is_some()
                || node.find("completeCount").is_some()
        }
    }
}

/// 선택 노드가 장비/아이템 `.img`인지 판별한다(ID 대역 — 세트를 모를 때의 옛 규칙).
///
/// 새 코드는 [`detect_area`]와 [`find_model_root`]를 쓴다. 이 함수는 Slice 1 테스트·호환용이다.
#[must_use]
pub fn classify(name: &str) -> Option<(CharaSimKind, i32)> {
    let stem = name.strip_suffix(".img").unwrap_or(name);
    if stem.is_empty() || !stem.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let id: i32 = stem.parse().ok()?;
    if (1_000_000..=1_999_999).contains(&id) {
        return Some((CharaSimKind::Gear, id));
    }
    if (2_000_000..=5_999_999).contains(&id) {
        return Some((CharaSimKind::Item, id));
    }
    None
}

/// 세트를 알 때 ID를 종류로 확정한다.
///
/// `Item` 세트 안의 1xxxxxx ID는 장비 픽스처뿐이다(실제 `Item.wz`에는 없다). 그 외에는 세트가 정본이다.
#[must_use]
pub fn classify_in_area(area: CharaSimArea, name: &str) -> Option<(CharaSimKind, i32)> {
    let id = node_id(area.kind(), name)?;
    let gear_band = (1_000_000..=1_999_999).contains(&id);
    match area {
        // `Item` 세트 안의 1xxxxxx는 픽스처뿐이지만(실제 `Item.wz`에는 없다) 옛 테스트가 쓴다.
        CharaSimArea::Item if gear_band => Some((CharaSimKind::Gear, id)),
        CharaSimArea::Gear if gear_band => Some((CharaSimKind::Gear, id)),
        // 장비 세트에 아이템 ID가 있으면 잘못된 조합이다 — 넘겨짚지 않는다.
        CharaSimArea::Gear => None,
        other => Some((other.kind(), id)),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use wcr_wz::{WzNode, WzValue};

    use super::{
        CharaSimArea, CharaSimKind, classify, classify_in_area, detect_area, detect_area_for_path,
        find_model_root,
    };

    #[test]
    fn classifies_gear_and_items() {
        assert_eq!(
            classify("01002000.img"),
            Some((CharaSimKind::Gear, 1_002_000))
        );
        assert_eq!(
            classify("02000000.img"),
            Some((CharaSimKind::Item, 2_000_000))
        );
        assert_eq!(classify("Mob.img"), None);
        assert_eq!(classify("info"), None);
    }

    #[test]
    fn area_comes_from_the_set_folder_not_the_id() {
        assert_eq!(
            detect_area("Cap.wz", Some("Cap"), Some("01002000.img")),
            Some(CharaSimArea::Gear)
        );
        assert_eq!(
            detect_area("CAP.WZ", Some("01002000.img"), Some("01002000.img")),
            Some(CharaSimArea::Gear)
        );
        assert_eq!(
            detect_area("Cap_000.wz", Some("01002000.img"), Some("01002000.img")),
            Some(CharaSimArea::Gear)
        );
        assert_eq!(
            detect_area("Mob_00000.ms", Some("Mob"), Some("0100000.img")),
            Some(CharaSimArea::Mob)
        );
        assert_eq!(
            detect_area("Etc.wz", Some("Etc"), Some("SetItemInfo.img")),
            Some(CharaSimArea::SetItem)
        );
        assert_eq!(
            detect_area("Etc.wz", Some("Etc"), Some("Commodity.img")),
            None
        );
        assert_eq!(
            detect_area_for_path(
                Path::new("/DATA/Item/Etc/Etc.wz"),
                "Etc.wz",
                Some("0400.img"),
                Some("0400.img"),
            ),
            Some(CharaSimArea::Item)
        );
        assert_eq!(
            detect_area("String.wz", Some("Mob.img"), Some("Mob.img")),
            None
        );
        assert_eq!(
            detect_area("Skill_00000.ms", Some("Skill"), None),
            Some(CharaSimArea::Skill)
        );
        assert_eq!(
            detect_area("Weapon.wz", Some("01000000.img"), None),
            Some(CharaSimArea::Gear)
        );
        assert_eq!(detect_area("UI.wz", Some("UI"), None), None);
    }

    #[test]
    fn item_area_still_recognises_gear_fixtures() {
        assert_eq!(
            classify_in_area(CharaSimArea::Item, "01002000.img"),
            Some((CharaSimKind::Gear, 1_002_000))
        );
        assert_eq!(
            classify_in_area(CharaSimArea::Item, "02000000.img"),
            Some((CharaSimKind::Item, 2_000_000))
        );
        assert!(classify_in_area(CharaSimArea::Gear, "02000000.img").is_none());
    }

    #[test]
    fn find_model_root_handles_negative_setitem_and_special_items() {
        // 음수 세트 ID(`-1`)와 `setItemName` 없는 세트 허용.
        let mut set_root = WzNode::directory("SetItemInfo.img");
        let mut neg = WzNode::directory("-1");
        neg.push(WzNode::new("completeCount", WzValue::Int(3)));
        set_root.push(neg);
        assert_eq!(
            find_model_root(CharaSimKind::SetItem, &set_root, "SetItemInfo.img", "-1"),
            Some(("-1".to_owned(), -1))
        );

        // `Item/Special/0910.img/09100000` (info 없음) 허용, 깊은 숫자 리프는 거부.
        let mut special_root = WzNode::directory("0910.img");
        let mut entry = WzNode::directory("09100000");
        entry.push(WzNode::new("name", WzValue::String("스페셜".to_owned())));
        let mut nested = WzNode::directory("sub");
        nested.push(WzNode::new("1234567", WzValue::Int(1)));
        entry.push(nested);
        special_root.push(entry);
        assert_eq!(
            find_model_root(
                CharaSimKind::Item,
                &special_root,
                "0910.img",
                "09100000/sub/1234567"
            ),
            Some(("09100000".to_owned(), 9_100_000))
        );

        // `Gear`는 `info`가 없으면 거부(`Gear::from_node`와 일치).
        let mut bad_gear = WzNode::directory("01002000.img");
        bad_gear.push(WzNode::new("icon", WzValue::Int(0)));
        assert_eq!(
            find_model_root(CharaSimKind::Gear, &bad_gear, "01002000.img", ""),
            None
        );
    }
}
