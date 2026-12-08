//! CharaSim 카탈로그 (Slice 3) — 문자열 사전으로 빠르게 찾아 미리보기·비교로 넘긴다.
//!
//! 원본 `CharaSimLoader`는 `StringLinker`와 WZ 노드 색인을 함께 들고 ID → 이름·툴팁을 바로
//! 찾는다(`CharaSimLoader.cs`). 여기서는 사전(`StringLinker`)에서 **이름 목록을 만들어** 화면에
//! 뿌리고, 고른 항목은 트리에서 그 모델 노드를 찾아 선택한다(미리보기는 CharaSim 탭이 이어받는다).
//!
//! * 필터는 이름 부분 일치(대소문자 무시)다. 서버·정렬은 사전 순서(`BTreeMap`)라 결정적이다.
//! * 목록 상한([`CatalogState::limit`])은 화면을 지키기 위한 것이다. 총 일치 수는 따로 센다.
//! * 카탈로그는 **문자열 사전이 채워진 뒤에만** 목록을 만든다(비어 있으면 "읽는 중").

use wcr_core::string_linker::{StringLinker, StringTable};
use wcr_wz::WzNode;

use crate::charsim::CharaSimKind;
use crate::document::Document;
use crate::path::NodePath;

/// 카탈로그 종류(문자열 표 하나에 대응).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CatalogKind {
    /// 전체(장비·아이템·스킬·몹·NPC).
    #[default]
    All,
    /// 장비(`String/Eqp.img`).
    Gear,
    /// 아이템(`String/Item.img` 외 4종).
    Item,
    /// 스킬.
    Skill,
    /// 몹.
    Mob,
    /// NPC.
    Npc,
}

impl CatalogKind {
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

    /// 카드 종류.
    #[must_use]
    pub const fn chara_kind(self) -> Option<CharaSimKind> {
        match self {
            Self::All => None,
            Self::Gear => Some(CharaSimKind::Gear),
            Self::Item => Some(CharaSimKind::Item),
            Self::Skill => Some(CharaSimKind::Skill),
            Self::Mob => Some(CharaSimKind::Mob),
            Self::Npc => Some(CharaSimKind::Npc),
        }
    }
}

/// 목록 한 줄.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    /// 카드 종류.
    pub kind: CharaSimKind,
    /// ID.
    pub id: i32,
    /// 이름.
    pub name: String,
}

/// 카탈로그 탭 상태.
#[derive(Debug)]
pub struct CatalogState {
    /// 종류 필터.
    pub kind: CatalogKind,
    /// 이름 필터.
    pub filter: String,
    /// 목록 상한.
    pub limit: usize,
    /// 지금 목록.
    pub entries: Vec<CatalogEntry>,
    /// 필터에 맞는 전체 수(상한과 무관).
    pub matches: usize,
    /// 어떤 입력으로 만들었는가(종류, 필터, 상한, 사전 세대).
    built: Option<(CatalogKind, String, usize, u64)>,
    /// 상태 표시줄 문구.
    pub status: String,
}

impl Default for CatalogState {
    fn default() -> Self {
        Self {
            kind: CatalogKind::All,
            filter: String::new(),
            limit: 500,
            entries: Vec::new(),
            matches: 0,
            built: None,
            status: String::new(),
        }
    }
}

/// 사전에서 (종류, 표) 쌍.
fn tables(kind: CatalogKind) -> &'static [(CharaSimKind, StringTable)] {
    const ALL: &[(CharaSimKind, StringTable)] = &[
        (CharaSimKind::Gear, StringTable::Eqp),
        (CharaSimKind::Item, StringTable::Item),
        (CharaSimKind::Skill, StringTable::Skill),
        (CharaSimKind::Mob, StringTable::Mob),
        (CharaSimKind::Npc, StringTable::Npc),
    ];
    match kind {
        CatalogKind::All => ALL,
        CatalogKind::Gear => &ALL[0..1],
        CatalogKind::Item => &ALL[1..2],
        CatalogKind::Skill => &ALL[2..3],
        CatalogKind::Mob => &ALL[3..4],
        CatalogKind::Npc => &ALL[4..5],
    }
}

impl CatalogState {
    /// 입력이 바뀌었을 때만 목록을 다시 만든다.
    pub fn rebuild_if_needed(&mut self, linker: &StringLinker, linker_rev: u64) {
        let key = (self.kind, self.filter.clone(), self.limit, linker_rev);
        if self.built.as_ref() == Some(&key) {
            return;
        }
        self.built = Some(key);
        self.entries.clear();
        self.matches = 0;
        if linker.is_empty() {
            self.status =
                "문자열 사전이 아직 없다 — CharaSim 탭에서 문서를 먼저 열면 이름이 채워진다"
                    .to_owned();
            return;
        }
        let needle = self.filter.to_lowercase();
        let limit = self.limit.max(1);
        for (kind, table) in tables(self.kind) {
            for (id, result) in linker.iter_table(*table) {
                if !needle.is_empty() && !result.name.to_lowercase().contains(&needle) {
                    continue;
                }
                self.matches += 1;
                if self.entries.len() < limit {
                    self.entries.push(CatalogEntry {
                        kind: *kind,
                        id,
                        name: result.name.clone(),
                    });
                }
            }
        }
        self.status = if self.matches > self.entries.len() {
            format!("{}건 중 {}건 표시", self.matches, self.entries.len())
        } else {
            format!("{}건", self.matches)
        };
    }

    /// 같은 목록을 다시 만들지 않는다(문서를 바꿨을 때).
    pub fn invalidate(&mut self) {
        self.built = None;
    }
}

const fn preferred_folder(kind: CharaSimKind) -> Option<&'static str> {
    match kind {
        CharaSimKind::Gear => Some("Character"),
        CharaSimKind::Item => Some("Item"),
        CharaSimKind::Skill => Some("Skill"),
        CharaSimKind::Mob => Some("Mob"),
        CharaSimKind::Npc => Some("Npc"),
        CharaSimKind::SetItem => Some("Etc"),
        CharaSimKind::Achievement => Some("Etc"),
        CharaSimKind::Quest => Some("QuestData"),
        CharaSimKind::Map => Some("Map"),
        CharaSimKind::Reactor => Some("Reactor"),
        CharaSimKind::Morph => Some("Morph"),
        CharaSimKind::Recipe => Some("Skill"),
        CharaSimKind::Familiar => Some("Character"),
        CharaSimKind::CashPackage => Some("Item"),
        CharaSimKind::DamageSkin => Some("Etc"),
        CharaSimKind::ExclusiveEquip => Some("Etc"),
    }
}

fn find_candidate_image(
    images: &[(NodePath, String)],
    folder: Option<&str>,
    name: &str,
) -> Option<NodePath> {
    if let Some(folder_name) = folder
        && let Some((path, _)) = images.iter().find(|(path, image_name)| {
            image_name.eq_ignore_ascii_case(name)
                && path
                    .steps()
                    .next()
                    .is_some_and(|step| step.name.eq_ignore_ascii_case(folder_name))
        })
    {
        return Some(path.clone());
    }
    images
        .iter()
        .find(|(_, image_name)| image_name.eq_ignore_ascii_case(name))
        .map(|(path, _)| path.clone())
}

/// 카탈로그 항목의 트리 위치를 찾는다.
///
/// 배포 구조가 종류마다 달라서 순서대로 시도한다:
/// 1. 이미지 이름이 ID인 경우 — 장비 `01002000.img`, 몹/NPC/스킬 `0100000.img`.
/// 2. 이미지 안쪽 노드인 경우 — 아이템 `0200.img/02000000`, 스킬 `100.img/skill/1001002`(또는 `8000xx.img`).
#[must_use]
pub fn locate(document: &Document, kind: CharaSimKind, id: i32) -> Option<NodePath> {
    let images = image_nodes(document.root(), &NodePath::root(), 4);
    let folder = preferred_folder(kind);
    let mut names: Vec<String> = Vec::new();
    match kind {
        CharaSimKind::Gear => names.push(format!("{id:08}.img")),
        CharaSimKind::Item => {
            for width in [8_usize, 7, 6] {
                names.push(format!("{id:0width$}.img"));
            }
        }
        CharaSimKind::Mob | CharaSimKind::Npc => names.push(format!("{id:07}.img")),
        // 스킬은 이미지가 모델이 아니다 — 이미지 안 `skill/<id>`가 모델이다(아래 분기).
        CharaSimKind::Skill | CharaSimKind::SetItem => {}
        CharaSimKind::Achievement | CharaSimKind::Reactor | CharaSimKind::Familiar => {
            // 실제 배포본은 `Reactor/0002000.img`처럼 7자리 0패딩이다. 패딩·비패딩 둘 다 본다.
            names.push(format!("{id}.img"));
            names.push(format!("{id:07}.img"));
        }
        CharaSimKind::Quest => {
            names.push(format!("{id}.img"));
        }
        CharaSimKind::Map => names.push(format!("{id:09}.img")),
        CharaSimKind::Morph => names.push(format!("{id:04}.img")),
        CharaSimKind::Recipe => {
            // 실제 배포본은 `Recipe_<id/10000>.img/<id>`다(파일 하나에 레시피 여러 개).
            names.push(format!("Recipe_{id}.img"));
            names.push(format!("Recipe_{}.img", id / 10_000));
        }
        _ => {}
    }
    for name in &names {
        if let Some(path) = find_candidate_image(&images, folder, name) {
            return Some(path);
        }
    }
    let category = match kind {
        CharaSimKind::Item => Some(format!("{:04}.img", id / 10_000)),
        CharaSimKind::Skill => Some(skill_category_image(id)),
        // 레시피는 `Recipe_<id/10000>.img/<id>`다.
        CharaSimKind::Recipe => Some(format!("Recipe_{}.img", id / 10_000)),
        _ => None,
    };
    let path = category.and_then(|name| find_candidate_image(&images, folder, &name))?;
    let image = document.open_image_by_path(&path.name_path()).ok()?;
    let (root, prefix) = match kind {
        CharaSimKind::Skill => (image.root.find("skill")?, vec!["skill"]),
        _ => (&image.root, Vec::new()),
    };
    let target = match kind {
        CharaSimKind::Skill => format!("{id:07}"),
        _ => format!("{id}"),
    };
    let index = root
        .children
        .iter()
        .position(|child| child.name == target || child.name == format!("{id:08}"))?;
    let mut result = path;
    for step in prefix {
        let step_index = image
            .root
            .children
            .iter()
            .position(|child| child.name == step)?;
        result = result.join(step_index, step.to_owned());
    }
    Some(result.join(index, root.children[index].name.clone()))
}

/// 컨테이너 트리의 이미지 노드 `(경로, 이름)`(깊이 제한).
fn image_nodes(node: &WzNode, path: &NodePath, depth: usize) -> Vec<(NodePath, String)> {
    let mut out = Vec::new();
    collect_image_nodes(node, path, depth, &mut out);
    out
}

fn collect_image_nodes(
    node: &WzNode,
    path: &NodePath,
    depth: usize,
    out: &mut Vec<(NodePath, String)>,
) {
    if out.len() >= 200_000 {
        return;
    }
    for (index, child) in node.children.iter().enumerate() {
        if child.name.eq_ignore_ascii_case("_Canvas") {
            continue;
        }
        let child_path = path.join(index, child.name.clone());
        if matches!(
            child.value,
            wcr_wz::WzValue::Image(_) | wcr_wz::WzValue::MsImage(_)
        ) {
            out.push((child_path, child.name.clone()));
            continue;
        }
        if depth > 0 {
            collect_image_nodes(child, &child_path, depth - 1, out);
        }
    }
}

fn skill_category_image(id: i32) -> String {
    if id / 10_000_000 == 8 {
        format!("{:03}.img", id / 100)
    } else {
        format!("{:03}.img", id / 10_000)
    }
}

#[cfg(test)]
mod tests {
    use super::{CatalogKind, CatalogState};
    use wcr_core::string_linker::{StringLinker, StringResult, StringTable};

    #[test]
    fn filters_by_name_and_counts_matches() {
        let mut linker = StringLinker::new();
        for (id, name) in [
            (1_002_000, "빨간 모자"),
            (1_002_001, "파란 모자"),
            (1_001_000, "빨간 신발"),
        ] {
            linker.insert(
                StringTable::Eqp,
                id,
                StringResult {
                    name: name.to_owned(),
                    ..StringResult::default()
                },
            );
        }
        let mut state = CatalogState {
            kind: CatalogKind::Gear,
            filter: "빨간".to_owned(),
            ..CatalogState::default()
        };
        state.rebuild_if_needed(&linker, 1);
        assert_eq!(state.matches, 2);
        assert_eq!(state.entries.len(), 2);
        // ID 오름차순(`BTreeMap`) — 1001000(빨간 신발)이 먼저다.
        assert_eq!(state.entries[0].name, "빨간 신발");
        // 같은 입력이면 다시 만들지 않는다.
        let before = state.status.clone();
        state.rebuild_if_needed(&linker, 1);
        assert_eq!(state.status, before);

        // 사전 세대(linker_rev)가 바뀌면 크기가 같아도 다시 만든다.
        linker.insert(
            StringTable::Eqp,
            1_002_000,
            StringResult {
                name: "빨간 왕관".to_owned(),
                ..StringResult::default()
            },
        );
        state.rebuild_if_needed(&linker, 2);
        assert!(state.entries.iter().any(|entry| entry.name == "빨간 왕관"));
    }

    #[test]
    fn empty_dictionary_says_so() {
        let mut state = CatalogState::default();
        state.rebuild_if_needed(&StringLinker::new(), 0);
        assert!(state.entries.is_empty());
        assert!(state.status.contains("아직 없다"));
    }

    #[test]
    fn skill_category_image_uses_special_rule_for_8000xxxx() {
        assert_eq!(super::skill_category_image(1_001_002), "100.img");
        assert_eq!(super::skill_category_image(1_000), "000.img");
        assert_eq!(super::skill_category_image(80_001_234), "800012.img");
    }

    #[test]
    fn image_nodes_skips_canvas_and_candidate_lookup_disambiguates_mob_and_npc() {
        use wcr_wz::{WzImageRef, WzNode};

        let image_ref = || WzImageRef {
            offset: 0,
            size: 0,
            checksum: 0,
            hashed_offset: 0,
            hashed_offset_position: 0,
            file_index: 0,
        };
        let mut root = WzNode::directory("DATA");
        let mut canvas_dir = WzNode::directory("_Canvas");
        canvas_dir.push(WzNode::image("0100100.img", image_ref()));
        root.push(canvas_dir);

        let mut mob_dir = WzNode::directory("Mob");
        mob_dir.push(WzNode::image("0100100.img", image_ref()));
        root.push(mob_dir);

        let mut npc_dir = WzNode::directory("Npc");
        npc_dir.push(WzNode::image("0100100.img", image_ref()));
        root.push(npc_dir);

        let images = super::image_nodes(&root, &crate::path::NodePath::root(), 4);
        let names: Vec<String> = images.iter().map(|(path, _)| path.name_path()).collect();
        assert_eq!(names, vec!["Mob/0100100.img", "Npc/0100100.img"]);

        let mob_path = super::find_candidate_image(
            &images,
            super::preferred_folder(crate::charsim::CharaSimKind::Mob),
            "0100100.img",
        )
        .expect("Mob 이미지");
        assert_eq!(mob_path.name_path(), "Mob/0100100.img");

        let npc_path = super::find_candidate_image(
            &images,
            super::preferred_folder(crate::charsim::CharaSimKind::Npc),
            "0100100.img",
        )
        .expect("Npc 이미지");
        assert_eq!(npc_path.name_path(), "Npc/0100100.img");
    }
}
