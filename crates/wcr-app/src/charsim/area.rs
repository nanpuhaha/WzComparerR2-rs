//! 노드 → 카드 종류 판별 (CHR-10).
//!
//! 배포 폴더 구조(`Character/`, `Item/`, `Mob/`, `Npc/`, `Skill/`, `Etc/SetItemInfo.img`)와
//! 이미지 이름으로 종류를 정하고, 선택 노드에서 모델 루트를 찾는다. 판단이 서지 않으면
//! 카드를 만들지 않는다 — ID 대역만 보고 넘겨짚지 않는다.

use wcr_wz::WzNode;

use super::CharaSimKind;

/// 노드가 속한 WZ 세트(배포 폴더)에서 카드 종류를 판단한다.
///
/// 우선순위: `String.wz`(카드 없음) → `SetItemInfo.img` → 트리 첫 폴더 이름 → 문서 파일 이름.
/// 알 수 없으면 `None`(카드를 만들지 않는다 — ID만 보고 넘겨짚지 않는다).
#[must_use]
pub fn detect_area(
    document_title: &str,
    root_name: Option<&str>,
    image_name: Option<&str>,
) -> Option<CharaSimKind> {
    // `String.wz`는 이름 사전이다. 루트가 `Mob.img`여도 몹 카드를 만들면 안 된다
    // (예전에는 빨간 오류 배너가 떴다).
    let stem = document_stem(document_title);
    if stem == "string" {
        return None;
    }
    if image_name.is_some_and(|name| name.eq_ignore_ascii_case("SetItemInfo.img")) {
        return Some(CharaSimKind::SetItem);
    }
    if let Some(kind) = image_kind(image_name) {
        return Some(kind);
    }
    if let Some(kind) = root_name.and_then(kind_of_set_name) {
        return Some(kind);
    }
    kind_of_set_name(&stem)
}

/// 이미지 이름만으로 종류가 정해지는 경우(CHR-06).
///
/// `Recipe_<ID>.img`(레시피)·`DamageSkin.img`·`ExclusiveEquip.img`·`QuestInfo.img`는
/// 폴더 이름이 어디에 있든 이 이름이 정본이다.
fn image_kind(image_name: Option<&str>) -> Option<CharaSimKind> {
    let name = image_name?;
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("recipe_") && lower.ends_with(".img") {
        return Some(CharaSimKind::Recipe);
    }
    match lower.as_str() {
        "damageskin.img" => Some(CharaSimKind::DamageSkin),
        "exclusiveequip.img" => Some(CharaSimKind::ExclusiveEquip),
        "questinfo.img" => Some(CharaSimKind::Quest),
        "cashpackage.img" => Some(CharaSimKind::CashPackage),
        _ => None,
    }
}

/// 안쪽 경로까지 보는 종류 판별(CHR-06).
///
/// `Etc.wz`를 통째로 열면 `Achievement/AchievementData/<ID>.img`처럼 **폴더 이름이 경로
/// 안쪽**에만 있다. 문서 이름과 첫 폴더만 보는 [`detect_area`] 앞에 이 검사를 둔다.
#[must_use]
pub fn detect_area_with_path(
    document_title: &str,
    root_name: Option<&str>,
    inner_path: &str,
    image_name: Option<&str>,
) -> Option<CharaSimKind> {
    // `String.wz`는 이름 사전이다 — `String.wz/QuestInfo.img`를 훼스트로 만드는 것을 막는다.
    if document_stem(document_title) == "string" {
        return None;
    }
    let lower = inner_path.to_ascii_lowercase();
    // `DATA/Etc/Achievement/AchievementData/…`처럼 **폴더 세트 이름**이 경로 앞에 하나 붙는
    // 레이아웃이 있다. 앞의 세트 폴더는 건너뛰고 본다.
    let path = strip_set_folder(&lower);
    // 경로 **앞**에서만 본다 — 항목 속성 이름(`spec/morph` 같은)과 겹치지 않게.
    let marker = |needle: &str| path.starts_with(needle);
    if marker("achievement/") || marker("achievementdata/") {
        return Some(CharaSimKind::Achievement);
    }
    if marker("questdata/") || marker("questinfo.img") || marker("quest/questinfo.img") {
        return Some(CharaSimKind::Quest);
    }
    if marker("familiar/") {
        return Some(CharaSimKind::Familiar);
    }
    if marker("reactor/") {
        return Some(CharaSimKind::Reactor);
    }
    if marker("morph/") {
        return Some(CharaSimKind::Morph);
    }
    detect_area(document_title, root_name, image_name)
}

/// 경로 앞에 붙은 배포 세트 폴더(`DATA/Etc/…`, `Character/Familiar/…`)를 하나만 벗긴다.
fn strip_set_folder(path: &str) -> &str {
    for folder in [
        "etc/",
        "character/",
        "item/",
        "map/",
        "mob/",
        "npc/",
        "skill/",
        "effect/",
        "data/",
    ] {
        if let Some(rest) = path.strip_prefix(folder) {
            return rest;
        }
    }
    path
}

/// `map` 또는 `map<숫자>`만 지도 세트다 — 표준 설치 폴더 이름 `MAPLE`·`MapleStory`를
/// 지도로 오판별하지 않는다.
fn map_name_is_map(lower: &str) -> bool {
    let Some(rest) = lower.strip_prefix("map") else {
        return false;
    };
    rest.is_empty() || rest.bytes().all(|byte| byte.is_ascii_digit())
}

/// 문서 이름에서 확장자·꼬리표를 떼고 소문자로 만든다(`CAP.WZ` → `cap`, `Mob_00000.ms` → `mob`).
fn document_stem(title: &str) -> String {
    let stem = title.split('(').next().unwrap_or(title).trim();
    let lower = stem.to_ascii_lowercase();
    let lower = lower
        .strip_suffix(".wz")
        .or_else(|| lower.strip_suffix(".ms"))
        .or_else(|| lower.strip_suffix(".img"))
        .unwrap_or(&lower);
    // 분할 배포본은 `Cap_000.wz`처럼 뒤에 `_<번호>`가 붙는다.
    strip_split_suffix(lower).to_owned()
}

fn strip_split_suffix(name: &str) -> &str {
    let mut result = name;
    while let Some(position) = result.rfind('_') {
        let tail = &result[position + 1..];
        if !tail.is_empty() && tail.bytes().all(|byte| byte.is_ascii_digit()) {
            result = &result[..position];
        } else {
            break;
        }
    }
    result
}

fn kind_of_set_name(name: &str) -> Option<CharaSimKind> {
    let lower = document_stem(name);
    let lower = lower.as_str();
    if lower.starts_with("character") || CHARACTER_CATEGORIES.contains(&lower) {
        return Some(CharaSimKind::Gear);
    }
    if lower.starts_with("item")
        || matches!(
            lower,
            "cash" | "consume" | "etc" | "install" | "pet" | "special"
        )
    {
        return Some(CharaSimKind::Item);
    }
    if lower.starts_with("mob") {
        return Some(CharaSimKind::Mob);
    }
    if lower.starts_with("npc") {
        return Some(CharaSimKind::Npc);
    }
    if lower.starts_with("skill") {
        return Some(CharaSimKind::Skill);
    }
    if lower.starts_with("etc") {
        // `Etc/Etc.wz`는 아이템 기타 분류다(세트는 이미지 이름으로 갈린다).
        return Some(CharaSimKind::Item);
    }
    // CHR-06 세트(폴더 이름이 종류인 경우).
    if lower.starts_with("morph") {
        return Some(CharaSimKind::Morph);
    }
    if lower.starts_with("reactor") {
        return Some(CharaSimKind::Reactor);
    }
    if lower.starts_with("quest") {
        return Some(CharaSimKind::Quest);
    }
    if lower.starts_with("achievement") {
        return Some(CharaSimKind::Achievement);
    }
    if lower.starts_with("familiar") {
        return Some(CharaSimKind::Familiar);
    }
    if lower.starts_with("map") && map_name_is_map(lower) {
        return Some(CharaSimKind::Map);
    }
    if lower.starts_with("damageskin") || lower.starts_with("exclusiveequip") {
        return Some(if lower.starts_with("damageskin") {
            CharaSimKind::DamageSkin
        } else {
            CharaSimKind::ExclusiveEquip
        });
    }
    None
}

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
        // 이미지 루트 전용 모델은 루트만 받는다 — 선택이 `Reactor/1000.img/0/0`처럼 깊어도
        // 모델은 이미지 루트다. 하위 노드(클립 `0`, 상태 `0`)를 루트로 받으면 ID가 `0`이 되어
        // 엉동한 카드(`리액터 0`)가 만들어진다.
        if model_is_image_root_only(kind) && !path.is_empty() {
            continue;
        }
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
            && matches_node(kind, node)
        {
            return Some((path.clone(), id));
        }
    }
    None
}

/// 선택 노드의 (카드 종류, 모델 루트 경로, ID)를 확정한다.
///
/// 가장 깊은 숫자 이름으로 종류를 먼저 보고, 그 종류로 모델 루트를 찾은 뒤, 고른 루트의
/// **실제 이름**으로 한 번 더 분류한다. 마지막 단계가 없으면 `Item.wz`의 장비 픽스처가
/// 선택이 `info/option/0`처럼 깊을 때 아이템 카드로 간다(`model_name`이 `"0"`을 돌려준다).
#[must_use]
pub fn resolve_model_root(
    area: CharaSimKind,
    image_root: &WzNode,
    image_name: &str,
    inner_path: &str,
) -> Option<(CharaSimKind, String, i32)> {
    let model = model_name(image_name, inner_path);
    let kind = classify_in_area(area, &model).map_or(area, |(kind, _)| kind);
    let (model_path, id) = find_model_root(kind, image_root, image_name, inner_path)?;
    let resolved = if model_path.is_empty() {
        image_name
    } else {
        model_path.rsplit('/').next().unwrap_or(model_path.as_str())
    };
    if let Some((resolved_kind, _)) = classify_in_area(area, resolved)
        && resolved_kind != kind
        && let Some((path, model_id)) =
            find_model_root(resolved_kind, image_root, image_name, inner_path)
    {
        return Some((resolved_kind, path, model_id));
    }
    Some((kind, model_path, id))
}

/// 모델이 이미지 루트 그 자체인 종류인가.
///
/// 원본도 이 모델들은 `*::CreateFromNode(이미지 루트 노드)`로만 만든다(`Reactor`·`Map`·
/// `Morph`·`Achievement`·`Familiar`). 하위 노드를 루트로 받지 않는다.
fn model_is_image_root_only(kind: CharaSimKind) -> bool {
    matches!(
        kind,
        CharaSimKind::Reactor
            | CharaSimKind::Map
            | CharaSimKind::Morph
            | CharaSimKind::Achievement
            | CharaSimKind::Familiar
    )
}

fn node_id(kind: CharaSimKind, name: &str) -> Option<i32> {
    let stem = name.strip_suffix(".img").unwrap_or(name);
    let negative = stem.starts_with('-');
    let digits = stem.strip_prefix('-').unwrap_or(stem);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if negative && kind != CharaSimKind::SetItem {
        return None;
    }
    let id: i32 = stem.parse().ok()?;
    let ok = match kind {
        CharaSimKind::Gear => digits.len() == 8,
        CharaSimKind::Item => (6..=8).contains(&digits.len()),
        CharaSimKind::Mob | CharaSimKind::Npc | CharaSimKind::Skill => digits.len() >= 7,
        // 세트 ID는 `-1`(음수)일 수도, 자릿수가 다를 수도 있다.
        CharaSimKind::SetItem => true,
        CharaSimKind::Map => digits.len() == 9,
        CharaSimKind::Morph => (1..=4).contains(&digits.len()),
        CharaSimKind::CashPackage => (6..=8).contains(&digits.len()),
        CharaSimKind::Achievement
        | CharaSimKind::Quest
        | CharaSimKind::Reactor
        | CharaSimKind::Recipe
        | CharaSimKind::Familiar
        | CharaSimKind::DamageSkin
        | CharaSimKind::ExclusiveEquip => (1..=9).contains(&digits.len()),
    };
    ok.then_some(id)
}

pub(super) fn matches_node(kind: CharaSimKind, node: &WzNode) -> bool {
    match kind {
        // `Gear::from_node`는 `info`를 필수로 본다. 예전에는 `icon`만 있는 노드를 수락해
        // `find_model_root`는 찾았다고 하고 바로 `Err("info 노드가 없다")`가 났다.
        CharaSimKind::Gear => node.find("info").is_some(),
        // 실제 `Item/Special/*.img`에는 `info`가 없는 아이템이 있다. 다만 `info`도 아이콘도
        // 없는 노드(`Etc.wz/Commodity.img`의 가격 항목)는 아이템이 아니다.
        CharaSimKind::Item => {
            node.find("info").is_some()
                || node.find("icon").is_some()
                || node.find("iconRaw").is_some()
                || node.find("sample").is_some()
        }
        CharaSimKind::Mob | CharaSimKind::Npc => node.find("info").is_some(),
        CharaSimKind::Skill => {
            node.find("common").is_some()
                || node.find("level").is_some()
                || node.find("icon").is_some()
        }
        // `setItemName`이 없는 세트도 있다(`SetItem::from_node`는 이름을 선택으로 본다).
        // 다만 **세트 항목의 필드**를 하나라도 가져야 한다. `SetItemInfo.img/1000/Effect/2`처럼
        // 숫자 이름인 하위 노드를 세트 루트로 받으면 세트 ID 2로 엉뚱한 카드를 만든다
        // (교차 리뷰 재현 — 실제 세트는 `1000`이다).
        CharaSimKind::SetItem => SET_FIELDS.iter().any(|field| node.find(field).is_some()),
        // 업적: `info`(점수·분류) 또는 미션·보상.
        CharaSimKind::Achievement => ["info", "mission", "reward"]
            .iter()
            .any(|field| node.find(field).is_some()),
        // 퀘스트: `QuestData/<ID>.img`는 `QuestInfo`·`Check`·`Act`, `QuestInfo.img/<ID>`는
        // 이름·요약 자식.
        CharaSimKind::Quest => ["QuestInfo", "Check", "Act", "name", "summary"]
            .iter()
            .any(|field| node.find(field).is_some()),
        // 맵: `info`와 (`life`·`portal`·`miniMap`·`back` 중 하나), 또는 `info/link`만 있는
        // 껍데기 맵. 실제 배포본의 링크 맵은 `info/link` 하나만 두고 나머지를 연결 맵에서
        // 가져온다(`Map/Map0/003000001.img` — 실데이터 링크 맵 4,198건 중 4,185건이 이 모양).
        // `info/link`를 받지 않으면 그 맵들은 카드가 아니라 "모델을 찾지 못했다" 오류가 된다.
        CharaSimKind::Map => {
            node.find("info").is_some()
                && (["life", "portal", "miniMap", "back"]
                    .iter()
                    .any(|field| node.find(field).is_some())
                    || node.find_path("info/link").is_some())
        }
        // 리액터: `info` 또는 클립(`0`).
        CharaSimKind::Reactor => {
            node.find("info").is_some() || node.find("0").is_some() || node.find("action").is_some()
        }
        CharaSimKind::Morph => ["info", "stand", "walk", "fly"]
            .iter()
            .any(|field| node.find(field).is_some()),
        CharaSimKind::Recipe => ["target", "recipe", "reqSkillLevel"]
            .iter()
            .any(|field| node.find(field).is_some()),
        CharaSimKind::Familiar => ["info", "stand", "portrait"]
            .iter()
            .any(|field| node.find(field).is_some()),
        CharaSimKind::CashPackage => ["name", "desc", "onlyCash", "icon", "SN"]
            .iter()
            .any(|field| node.find(field).is_some()),
        CharaSimKind::DamageSkin => ["desc", "extractID", "effect", "sample", "NoRed0"]
            .iter()
            .any(|field| node.find(field).is_some()),
        CharaSimKind::ExclusiveEquip => ["info", "item", "msg"]
            .iter()
            .any(|field| node.find(field).is_some()),
    }
}

/// 세트 항목(`SetItemInfo.img/<id>`)이 가진 필드 이름들 — `SetItem::from_node`가 읽는 것.
///
/// `Effect/2`(효과 한 단계)·`Effect/0/Option/0`(잠재 참조)은 이 필드를 하나도 갖지 않는다.
const SET_FIELDS: &[&str] = &[
    "setItemName",
    "completeCount",
    "parts",
    "expandToolTip",
    "ItemID",
    "Effect",
    "Desc",
];

/// 선택한 노드에서 모델 이름을 찾는다 — 가장 깊은 숫자 이름(없으면 이미지 이름).
///
/// `01002000.img/info`를 골라도 모델은 `01002000.img`다. 이 이름으로 종류를 확정해야
/// `Item.wz` 안의 장비 픽스처가 빈 아이템 카드로 가지 않는다.
#[must_use]
pub fn model_name(image_name: &str, inner_path: &str) -> String {
    for component in inner_path.split('/').rev().filter(|part| !part.is_empty()) {
        if looks_numeric(component) {
            return component.to_owned();
        }
    }
    image_name.to_owned()
}

fn looks_numeric(name: &str) -> bool {
    let stem = name.strip_suffix(".img").unwrap_or(name);
    let digits = stem.strip_prefix('-').unwrap_or(stem);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// 선택 노드가 장비/아이템 `.img`인지 판별한다(ID 대역 — 세트를 모를 때의 옛 규칙).
///
/// 새 코드는 [`detect_area`]와 [`find_model_root`]를 쓴다. 이 함수는 Slice 1 테스트·호환용이다.
#[must_use]
pub fn classify(name: &str) -> Option<(CharaSimKind, i32)> {
    let stem = name.strip_suffix(".img").unwrap_or(name);
    if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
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
pub fn classify_in_area(area: CharaSimKind, name: &str) -> Option<(CharaSimKind, i32)> {
    let id = node_id(area, name)?;
    let gear_band = (1_000_000..=1_999_999).contains(&id);
    match area {
        // `Item` 세트 안의 1xxxxxx는 픽스처뿐이지만(실제 `Item.wz`에는 없다) 옛 테스트가 쓴다.
        CharaSimKind::Item if gear_band => Some((CharaSimKind::Gear, id)),
        CharaSimKind::Gear if gear_band => Some((CharaSimKind::Gear, id)),
        // 장비 세트에 아이템 ID가 있으면 잘못된 조합이다 — 넘겨짚지 않는다.
        CharaSimKind::Gear => None,
        other => Some((other, id)),
    }
}
