//! 조건부 표시 판정 (MAP-02/03, 이슈 #38 S2a, ADR 0018) — 원본 `PatchVisibility.cs`의 태그·퀘스트 부분.
//!
//! S1([`super::DisplayCondition`])이 읽은 조건을 사용자가 고른 퀘스트 상태·태그 표로 판정한다.
//! 렌더 종류별 켜고 끄기(`BackVisible`·`ObjVisible` …)는 이미 `MapViewOptions`의 `show_*`가 맡으므로
//! 여기서는 옮기지 않는다.
//!
//! # 원본과 같은 점
//!
//! * 태그: 표에 없으면 `default_tag_visible`(기본 참)을 쓴다. 항목의 태그 중 **하나라도** 꺼져
//!   있으면 숨긴다(`Tags.Any(!IsTagVisible)`).
//! * 퀘스트: 표에 없는 퀘스트는 보인다. 표의 값이 -1이면 모든 상태에서 보이고, 그 밖에는 요구
//!   상태와 같을 때만 보인다(`IsQuestVisible`). 조건이 **하나라도** 어긋나면 숨긴다.
//! * 정확 판정(`IsQuestVisibleExact`, NPC 조건용): 표에 없으면 거짓, 있으면 값이 같을 때만 참.

use std::collections::BTreeMap;

use super::condition::DisplayCondition;
use super::special::NpcCondition;

/// 퀘스트 상태 값 -1 — 모든 상태에서 보인다.
pub const ANY_QUEST_STATE: i32 = -1;

/// 태그·퀘스트 표시 상태(원본 `PatchVisibility`의 태그·퀘스트 표).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchVisibility {
    /// 사용자가 정한 태그 표시(정렬 유지 — 원본 `SortedDictionary`).
    tags: BTreeMap<String, bool>,
    /// 표에 없는 태그의 표시 여부(원본 `DefaultTagVisible`, 기본 참).
    pub default_tag_visible: bool,
    /// 퀘스트 ID → 고른 상태.
    quests: BTreeMap<i32, i32>,
    /// (퀘스트 ID, 키) → 고른 상태. 키는 원본처럼 `null`일 수 있다.
    quest_exs: BTreeMap<(i32, Option<String>), i32>,
}

impl Default for PatchVisibility {
    fn default() -> Self {
        Self {
            tags: BTreeMap::new(),
            default_tag_visible: true,
            quests: BTreeMap::new(),
            quest_exs: BTreeMap::new(),
        }
    }
}

impl PatchVisibility {
    /// 태그가 보이는가(`IsTagVisible`).
    #[must_use]
    pub fn is_tag_visible(&self, tag: &str) -> bool {
        self.tags
            .get(tag)
            .copied()
            .unwrap_or(self.default_tag_visible)
    }

    /// 태그 표시를 정한다(`SetTagVisible`).
    pub fn set_tag_visible(&mut self, tag: impl Into<String>, visible: bool) {
        self.tags.insert(tag.into(), visible);
    }

    /// 태그 표를 비운다(`ResetTagVisible()`).
    pub fn reset_tags(&mut self) {
        self.tags.clear();
    }

    /// 주어진 태그만 표에서 지운다(`ResetTagVisible(string[])`).
    pub fn reset_tags_of<'a>(&mut self, tags: impl IntoIterator<Item = &'a str>) {
        for tag in tags {
            self.tags.remove(tag);
        }
    }

    /// 사용자가 정한 태그 표(이름순).
    pub fn tag_entries(&self) -> impl Iterator<Item = (&str, bool)> {
        self.tags
            .iter()
            .map(|(tag, visible)| (tag.as_str(), *visible))
    }

    /// 퀘스트가 그 상태에서 보이는가(`IsQuestVisible(id, state)`).
    #[must_use]
    pub fn is_quest_visible(&self, id: i32, state: i32) -> bool {
        self.quests
            .get(&id)
            .is_none_or(|chosen| *chosen == ANY_QUEST_STATE || *chosen == state)
    }

    /// 퀘스트가 정확히 그 상태로 정해져 있는가(`IsQuestVisibleExact(id, state)`).
    #[must_use]
    pub fn is_quest_visible_exact(&self, id: i32, state: i32) -> bool {
        self.quests.get(&id) == Some(&state)
    }

    /// 퀘스트 상태를 고른다(`SetQuestVisible(id, state)`). -1은 모든 상태.
    pub fn set_quest(&mut self, id: i32, state: i32) {
        self.quests.insert(id, state);
    }

    /// 퀘스트 확장 키가 그 상태에서 보이는가(`IsQuestVisible(id, key, state)`).
    #[must_use]
    pub fn is_quest_ex_visible(&self, id: i32, key: Option<&str>, state: i32) -> bool {
        self.quest_exs
            .get(&(id, key.map(str::to_owned)))
            .is_none_or(|chosen| *chosen == ANY_QUEST_STATE || *chosen == state)
    }

    /// 퀘스트 확장 키 상태를 고른다(`SetQuestVisible(id, key, state)`).
    pub fn set_quest_ex(&mut self, id: i32, key: Option<String>, state: i32) {
        self.quest_exs.insert((id, key), state);
    }

    /// 고른 퀘스트 상태(ID순).
    pub fn quest_entries(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.quests.iter().map(|(id, state)| (*id, *state))
    }

    /// 고른 퀘스트 확장 상태(ID·키순).
    pub fn quest_ex_entries(&self) -> impl Iterator<Item = (i32, Option<&str>, i32)> + '_ {
        self.quest_exs
            .iter()
            .map(|((id, key), state)| (*id, key.as_deref(), *state))
    }

    /// 항목의 조건이 모두 맞는가(원본 `GetMesh`의 태그·`Quest`·`Questex` 검사).
    #[must_use]
    pub fn allows(&self, condition: &DisplayCondition) -> bool {
        condition.tags.iter().all(|tag| self.is_tag_visible(tag))
            && condition
                .quests
                .iter()
                .all(|quest| self.is_quest_visible(quest.id, quest.state))
            && condition
                .quest_exs
                .iter()
                .all(|quest| self.is_quest_ex_visible(quest.id, quest.key.as_deref(), quest.state))
    }

    /// 파티클 배치가 보이는가 — 배치 태그 + 부모 퀘스트 + 배치 퀘스트
    /// (원본 `ParticleItem.ForPlacement`와 `GetMeshParticle`).
    #[must_use]
    pub fn allows_particle(&self, parent: &DisplayCondition, placement: &DisplayCondition) -> bool {
        self.allows(placement)
            && parent
                .quests
                .iter()
                .all(|quest| self.is_quest_visible(quest.id, quest.state))
    }

    /// `startHidden` 배치가 지금 숨는가(원본 `GetMeshParticle`).
    ///
    /// 원본은 `startHidden`이어도 배치 태그 중 하나가 **표에서 명시적으로 켜져** 있으면 그린다
    /// (`TagsVisible.TryGetValue(tag, out v) && v` — 기본값 `DefaultTagVisible`은 보지 않는다).
    /// 그래서 `/tag <이름> on`이나 옵션 창 토글로 이벤트 파티클을 드러낼 수 있다.
    #[must_use]
    pub fn hides_start_hidden(&self, start_hidden: bool, placement: &DisplayCondition) -> bool {
        start_hidden
            && !placement
                .tags
                .iter()
                .any(|tag| self.tags.get(tag.as_str()) == Some(&true))
    }

    /// NPC `condition*` 중 지금 맞는 첫 묶음(원본 `MapData.CreateSMAnimator`).
    ///
    /// 맞는 조건: 퀘스트 조건이 하나 이상 있고 **모두** 정확히 고른 상태이거나, `now`
    /// (`yyyyMMddHHmm`)가 `dateStart..=dateEnd` 안이다. 처음 맞는 것이 이긴다.
    #[must_use]
    pub fn select_npc_condition<'a>(
        &self,
        conditions: &'a [NpcCondition],
        now: i64,
    ) -> Option<&'a NpcCondition> {
        conditions.iter().find(|condition| {
            let quests_match = !condition.quests.is_empty()
                && condition
                    .quests
                    .iter()
                    .all(|quest| self.is_quest_visible_exact(quest.id, quest.state));
            // 기간 노드가 없으면 원본은 0 ≤ now ≤ 0 — 사실상 거짓이다.
            let range = condition.date.map_or((0, 0), |date| (date.start, date.end));
            quests_match || (range.0 <= now && now <= range.1)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{ANY_QUEST_STATE, PatchVisibility};
    use crate::map::condition::{DisplayCondition, QuestCondition, QuestExCondition};
    use crate::map::special::{DateRange, NpcCondition};

    fn cond(tags: &[&str], quests: &[(i32, i32)]) -> DisplayCondition {
        DisplayCondition {
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            quests: quests
                .iter()
                .map(|(id, state)| QuestCondition {
                    id: *id,
                    state: *state,
                })
                .collect(),
            quest_exs: Vec::new(),
        }
    }

    #[test]
    fn start_hidden_is_revealed_only_by_an_explicitly_shown_tag() {
        let mut visibility = PatchVisibility::default();
        let tagged = cond(&["evt", "night"], &[]);
        assert!(
            !visibility.hides_start_hidden(false, &tagged),
            "숨김 배치가 아니면 그대로"
        );
        // 기본값(`DefaultTagVisible` 참)만으로는 드러나지 않는다.
        assert!(visibility.hides_start_hidden(true, &tagged));
        assert!(visibility.hides_start_hidden(true, &DisplayCondition::default()));
        visibility.set_tag_visible("night", false);
        assert!(
            visibility.hides_start_hidden(true, &tagged),
            "꺼진 태그는 드러내지 않는다"
        );
        visibility.set_tag_visible("evt", true);
        assert!(
            !visibility.hides_start_hidden(true, &tagged),
            "켜진 태그 하나면 드러난다"
        );
        visibility.reset_tags_of(["evt"]);
        assert!(
            visibility.hides_start_hidden(true, &tagged),
            "초기화하면 다시 숨는다"
        );
    }

    #[test]
    fn default_shows_everything() {
        let visibility = PatchVisibility::default();
        assert!(visibility.allows(&cond(&["night", "1000"], &[(1000, 1)])));
        assert!(visibility.allows(&DisplayCondition::default()));
    }

    #[test]
    fn any_hidden_tag_hides_the_item() {
        let mut visibility = PatchVisibility::default();
        visibility.set_tag_visible("night", false);
        assert!(!visibility.allows(&cond(&["day", "night"], &[])));
        assert!(visibility.allows(&cond(&["day"], &[])));
        visibility.default_tag_visible = false;
        assert!(
            !visibility.allows(&cond(&["day"], &[])),
            "표에 없으면 기본값"
        );
        assert!(
            visibility.allows(&cond(&[], &[])),
            "태그 없는 항목은 기본값과 무관"
        );
        visibility.reset_tags_of(["night"]);
        assert_eq!(visibility.tag_entries().count(), 0);
    }

    #[test]
    fn quest_state_table_rules() {
        let mut visibility = PatchVisibility::default();
        assert!(visibility.is_quest_visible(1000, 2), "표에 없으면 보인다");
        assert!(
            !visibility.is_quest_visible_exact(1000, 2),
            "정확 판정은 거짓"
        );
        visibility.set_quest(1000, 1);
        assert!(visibility.is_quest_visible(1000, 1));
        assert!(!visibility.is_quest_visible(1000, 2));
        assert!(!visibility.allows(&cond(&[], &[(1000, 1), (1000, 2)])));
        visibility.set_quest(1000, ANY_QUEST_STATE);
        assert!(visibility.is_quest_visible(1000, 2));
        assert!(!visibility.is_quest_visible_exact(1000, 2));
    }

    #[test]
    fn quest_ex_keys_distinguish_missing_key() {
        let mut visibility = PatchVisibility::default();
        visibility.set_quest_ex(500, Some("stage".to_owned()), 3);
        let mut condition = DisplayCondition::default();
        condition.quest_exs.push(QuestExCondition {
            id: 500,
            key: Some("stage".to_owned()),
            state: 2,
        });
        assert!(!visibility.allows(&condition));
        condition.quest_exs[0].key = None;
        assert!(visibility.allows(&condition), "키가 다르면 표에 없는 것");
    }

    #[test]
    fn particle_uses_placement_tags_and_both_quest_lists() {
        let mut visibility = PatchVisibility::default();
        visibility.set_tag_visible("parent", false);
        visibility.set_quest(7, 1);
        let parent = cond(&["parent"], &[(7, 2)]);
        let placement = cond(&["child"], &[]);
        assert!(
            !visibility.allows_particle(&parent, &placement),
            "부모 퀘스트"
        );
        let parent = cond(&["parent"], &[(7, 1)]);
        assert!(
            visibility.allows_particle(&parent, &placement),
            "태그는 배치 것만 본다"
        );
    }

    #[test]
    fn npc_condition_first_match_by_exact_quests_or_date() {
        let conditions = vec![
            NpcCondition {
                name: "condition0".to_owned(),
                quests: vec![QuestCondition { id: 1, state: 2 }],
                date: None,
                actions: Vec::new(),
            },
            NpcCondition {
                name: "condition1".to_owned(),
                quests: Vec::new(),
                date: Some(DateRange {
                    start: 202_401_010_000,
                    end: 202_412_312_359,
                }),
                actions: Vec::new(),
            },
            NpcCondition {
                name: "condition2".to_owned(),
                quests: Vec::new(),
                date: None,
                actions: Vec::new(),
            },
        ];
        let mut visibility = PatchVisibility::default();
        let now = 202_406_010_000;
        assert_eq!(
            visibility
                .select_npc_condition(&conditions, now)
                .map(|c| c.name.as_str()),
            Some("condition1"),
            "퀘스트를 고르지 않았으면 정확 판정이 거짓 → 기간으로"
        );
        visibility.set_quest(1, 2);
        assert_eq!(
            visibility
                .select_npc_condition(&conditions, now)
                .map(|c| c.name.as_str()),
            Some("condition0")
        );
        assert!(
            PatchVisibility::default()
                .select_npc_condition(&conditions, 202_501_010_000)
                .is_none(),
            "기간 밖이고 조건 없는 묶음은 맞지 않는다"
        );
    }
}
