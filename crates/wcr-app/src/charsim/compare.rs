//! EasyComparer 스냅샷 (CHR-11, 앱 층).
//!
//! 원본 `EasyComparer`는 두 WZ 파일의 노드를 비교해 **바뀐 ID**의 툴팁을 나란히 그린다.
//! 이식에서는 한 창에서 "A로 고정(snapshot)" → 다른 노드를 고른 뒤 "B와 비교"하는 흐름으로
//! 같은 목적을 이룬다: 고정한 모델은 **복사본**이라, 트리를 옮겨 다녀도 A가 바뀌지 않는다.
//!
//! 모델만 만들고 카드는 만들지 않는다(아이콘·잠재 옵션 문구·등장 위치는 비교에 쓰지 않는다).
//! 그래서 비교는 WZ 문서 상태에 의존하지 않고 결정적이다.

use wcr_core::chara::{Gear, Item, Mob, Npc, Skill};
use wcr_core::compare::chara::{
    CharaDiff, CharaKind, diff_gear, diff_item, diff_mob, diff_npc, diff_skill_levels,
};

use super::{CharaSimKind, CharaSimState, resolve_model_root};
use crate::Document;
use crate::path::NodePath;

/// 비교 한쪽에 고정한 모델.
#[derive(Debug, Clone)]
pub enum SnapshotModel {
    /// 장비.
    Gear(Gear),
    /// 아이템.
    Item(Item),
    /// 스킬(비교 레벨 포함).
    Skill {
        /// 모델.
        skill: Skill,
        /// 비교할 레벨.
        level: i32,
    },
    /// 몹.
    Mob(Mob),
    /// NPC.
    Npc(Npc),
}

/// 고정한 스냅샷 하나.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// 종류.
    pub kind: CharaKind,
    /// ID.
    pub id: i32,
    /// 이름(문자열 사전 기준, 없으면 ID).
    pub name: String,
    /// 고정 당시의 트리 경로(화면 표시용).
    pub source: String,
    /// 모델.
    pub model: SnapshotModel,
}

impl Snapshot {
    /// 화면에 보여 줄 한 줄(`장비 1002000 빨간 모자`).
    #[must_use]
    pub fn label(&self) -> String {
        format!("{} {} {}", self.kind.label(), self.id, self.name)
    }
}

/// 카드 종류를 비교 종류로 옮긴다(세트는 비교 대상이 아니다).
#[must_use]
pub const fn compare_kind(kind: CharaSimKind) -> Option<CharaKind> {
    match kind {
        CharaSimKind::Gear => Some(CharaKind::Gear),
        CharaSimKind::Item => Some(CharaKind::Item),
        CharaSimKind::Skill => Some(CharaKind::Skill),
        CharaSimKind::Mob => Some(CharaKind::Mob),
        CharaSimKind::Npc => Some(CharaKind::Npc),
        CharaSimKind::SetItem
        | CharaSimKind::Achievement
        | CharaSimKind::Quest
        | CharaSimKind::Map
        | CharaSimKind::Reactor
        | CharaSimKind::Morph
        | CharaSimKind::Recipe
        | CharaSimKind::Familiar
        | CharaSimKind::CashPackage
        | CharaSimKind::DamageSkin
        | CharaSimKind::ExclusiveEquip => None,
    }
}

/// 선택한 노드에서 비교용 스냅샷을 만든다.
///
/// # Errors
///
/// 이미지가 아니거나, 모델을 찾지 못하거나, 세트처럼 비교할 수 없는 종류면 메시지.
pub fn snapshot(
    document: &mut Document,
    charsim: &CharaSimState,
    path: &NodePath,
    area: CharaSimKind,
) -> Result<Snapshot, String> {
    let (image_path, inner) = document
        .image_ancestor(path)
        .ok_or_else(|| "이미지 노드가 아니다".to_owned())?;
    document.ensure_open(&image_path)?;
    let image = document.open_image_for(path)?;
    let inner_path = inner.name_path();
    let image_name = image_path
        .last()
        .map_or(String::new(), |step| step.name.clone());
    let Some((kind, model_path, id)) =
        resolve_model_root(area, &image.root, &image_name, &inner_path)
    else {
        return Err(format!(
            "{}에서 {} 모델을 찾지 못했다",
            image_path.key(),
            area.label()
        ));
    };
    let root = if model_path.is_empty() {
        &image.root
    } else {
        image
            .root
            .find_path(&model_path)
            .ok_or_else(|| format!("이미지 안에서 {model_path}를 찾지 못했다"))?
    };
    let name = match kind {
        CharaSimKind::Gear => charsim.linker.eqp(id).map(|entry| entry.name.clone()),
        CharaSimKind::Item => charsim.linker.item(id).map(|entry| entry.name.clone()),
        CharaSimKind::Skill => charsim.linker.skill_text(id).map(|text| text.name.clone()),
        CharaSimKind::Mob => charsim.linker.mob(id).map(|entry| entry.name.clone()),
        CharaSimKind::Npc => charsim.linker.npc(id).map(|entry| entry.name.clone()),
        CharaSimKind::SetItem
        | CharaSimKind::Achievement
        | CharaSimKind::Quest
        | CharaSimKind::Map
        | CharaSimKind::Reactor
        | CharaSimKind::Morph
        | CharaSimKind::Recipe
        | CharaSimKind::Familiar
        | CharaSimKind::CashPackage
        | CharaSimKind::DamageSkin
        | CharaSimKind::ExclusiveEquip => None,
    }
    .unwrap_or_else(|| id.to_string());

    let model = match kind {
        CharaSimKind::Gear => SnapshotModel::Gear(
            Gear::from_node(id, root).map_err(|error| format!("장비를 읽지 못했다: {error}"))?,
        ),
        CharaSimKind::Item => SnapshotModel::Item(
            Item::from_node(id, root).map_err(|error| format!("아이템을 읽지 못했다: {error}"))?,
        ),
        CharaSimKind::Skill => {
            let skill = Skill::from_node(id, root);
            let level = if charsim.skill_level_chosen {
                skill.clamp_level(charsim.skill_level)
            } else {
                skill.clamp_level(1.min(skill.max_level()))
            };
            SnapshotModel::Skill { skill, level }
        }
        CharaSimKind::Mob => SnapshotModel::Mob(Mob::from_node(id, root)),
        CharaSimKind::Npc => SnapshotModel::Npc(Npc::from_node(id, root)),
        CharaSimKind::SetItem => return Err("세트는 비교할 수 없다".to_owned()),
        CharaSimKind::Achievement
        | CharaSimKind::Quest
        | CharaSimKind::Map
        | CharaSimKind::Reactor
        | CharaSimKind::Morph
        | CharaSimKind::Recipe
        | CharaSimKind::Familiar
        | CharaSimKind::CashPackage
        | CharaSimKind::DamageSkin
        | CharaSimKind::ExclusiveEquip => {
            return Err(format!(
                "{}{} 아직 비교할 수 없다",
                kind.label(),
                topic_particle(kind.label())
            ));
        }
    };

    let compare = compare_kind(kind).ok_or_else(|| "세트는 비교할 수 없다".to_owned())?;
    Ok(Snapshot {
        kind: compare,
        id,
        name,
        source: path.display(),
        model,
    })
}

/// 두 스냅샷의 차이를 계산한다(신버전 = `right`).
///
/// # Errors
///
/// 종류가 다르면 메시지.
pub fn diff(left: &Snapshot, right: &Snapshot) -> Result<CharaDiff, String> {
    if left.kind != right.kind {
        return Err(format!(
            "종류가 다르다: {} ↔ {}",
            left.kind.label(),
            right.kind.label()
        ));
    }
    match (&left.model, &right.model) {
        (SnapshotModel::Gear(old), SnapshotModel::Gear(new)) => {
            Ok(diff_gear(old, new, &right.name))
        }
        (SnapshotModel::Item(old), SnapshotModel::Item(new)) => {
            Ok(diff_item(old, new, &right.name))
        }
        (
            SnapshotModel::Skill {
                skill: old,
                level: left_level,
            },
            SnapshotModel::Skill {
                skill: new,
                level: right_level,
            },
        ) => Ok(diff_skill_levels(
            old,
            *left_level,
            new,
            *right_level,
            &right.name,
        )),
        (SnapshotModel::Mob(old), SnapshotModel::Mob(new)) => Ok(diff_mob(old, new, &right.name)),
        (SnapshotModel::Npc(old), SnapshotModel::Npc(new)) => Ok(diff_npc(old, new, &right.name)),
        _ => Err("모델 종류가 맞지 않는다".to_owned()),
    }
}

fn topic_particle(word: &str) -> &'static str {
    // 마지막 글자의 받침 유무로 조사를 고른다(업적→은, 모프→는).
    let Some(last) = word.chars().next_back() else {
        return "는";
    };
    if !('가'..='힣').contains(&last) {
        return "는";
    }
    let jongseong = (last as u32).saturating_sub('가' as u32) % 28;
    if jongseong == 0 { "는" } else { "은" }
}

#[cfg(test)]
mod tests {
    use wcr_core::chara::Skill;
    use wcr_core::compare::CharaKind;
    use wcr_wz::WzNode;

    use super::{Snapshot, SnapshotModel, diff};

    #[test]
    fn particles_follow_the_final_consonant() {
        assert_eq!(super::topic_particle("업적"), "은");
        assert_eq!(super::topic_particle("맵"), "은");
        assert_eq!(super::topic_particle("모프"), "는");
        assert_eq!(super::topic_particle("캐시 패키지"), "는");
        assert_eq!(super::topic_particle(""), "는");
    }

    /// `common/maxLevel`과 `level/1`~`level/10`(패드 10~100)이 있는 최소 스킬 노드.
    fn skill_node() -> WzNode {
        let mut root = WzNode::directory("1001002");
        let mut common = WzNode::directory("common");
        common.push(WzNode::int("maxLevel", 10));
        root.push(common);
        let mut level = WzNode::directory("level");
        for index in 1..=10 {
            let mut entry = WzNode::directory(index.to_string());
            entry.push(WzNode::int("pad", index * 10));
            level.push(entry);
        }
        root.push(level);
        root
    }

    fn snapshot(level: i32) -> Snapshot {
        let skill = Skill::from_node(1_001_002, &skill_node());
        Snapshot {
            kind: CharaKind::Skill,
            id: skill.id,
            name: "테스트 스킬".to_owned(),
            source: "100.img/skill/1001002".to_owned(),
            model: SnapshotModel::Skill { skill, level },
        }
    }

    /// A·B가 같은 스킬이라도 **각자의 레벨**로 비교해야 한다(Minor 3).
    #[test]
    fn skill_diff_uses_each_side_level() {
        let first = diff(&snapshot(1), &snapshot(10)).expect("스킬 비교");
        let pad = first.find("pad").expect("pad 차이");
        assert_eq!(pad.old.as_deref(), Some("10"));
        assert_eq!(pad.new.as_deref(), Some("100"));
        assert_eq!(
            pad.kind,
            wcr_core::compare::ChangeKind::Increased,
            "레벨이 다르면 스탯 차이가 보여야 한다: {first:?}"
        );

        // 같은 레벨이면 차이가 없다.
        let same = diff(&snapshot(10), &snapshot(10)).expect("스킬 비교");
        assert!(same.is_empty(), "같은 레벨인데 차이가 있다: {same:?}");
    }
}
