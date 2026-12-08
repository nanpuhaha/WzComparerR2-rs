//! 퀘스트 모델 (CHR-06) — 원본 `Quest.cs`·`QuestReward.cs`.
//!
//! 퀘스트 데이터는 두 모양으로 배포된다: `Quest/QuestData/<ID>.img`(이미지)와
//! `Quest/QuestInfo.img/<ID>`(이미지 안 항목). 둘 다 받는다 — 후자는
//! [`Quest::from_info_node`]로 ID를 넘긴다.
//!
//! # 원본과 같은 점
//!
//! * `.img` 이름이 `^(\d+)\.img$`일 때만 퀘스트다(정보 노드 경로는 ID를 인자로 받는다).
//! * `Check/0`(시작 NPC·레벨), `Check/1`(몹·아이템·NPC·infoex), `Act/1`(보상)을 읽는다.
//!   이미지 모드에서는 이미지 안 경로, 정보 노드 모드에서는 `Quest/Check.img/<ID>/0`,
//!   `Quest/Act.img/<ID>/1`을 조회기로 찾는다(원본 `findNode`).
//! * `Check/0/npc`는 `Npc/<7자리>.img`를 조회해 [`Npc`]를 만든다.
//! * `recommend`의 `lvmin`/`lvmax`(있으면 `lv_limit`)/`except`, `demand/base`.
//! * 보상: `reward`(exp·meso·item), `Act/1`(exp·money·pop·pettameness·6종 성향 경험치·item의
//!   prop/job/gender·sp/*/sp_value·job/*).
//!
//! # 원본과 다른 점(의도)
//!
//! * `UpdateString`(문자열 사전 병합)은 모델이 하지 않는다 — 카드/앱이 `StringTable::Quest`로
//!   이름·설명을 붙인다(원본도 별도 메서드다).
//! * `Dispose`는 없다(소유한 비트맵이 없다).

use std::collections::BTreeMap;

use wcr_wz::WzNode;

use crate::chara::link::{NoLookup, NodeLookup, child_int, child_string, lookup};
use crate::chara::npc::Npc;
use crate::chara::value::{read_int_ex as read_int, read_string};

/// 퀘스트 보상 아이템(원본 `QuestReward.ItemIDnCount`).
///
/// `Default`는 원본 구조체 기본값(`0`)이 아니라 **성별 제한 없음(2)**이다 — `reward` 갈래에는
/// `gender`가 없고, 카드가 이를 보고 남성/여성 전용 문구를 붙이면 안 되기 때문이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestItem {
    /// 아이템 ID.
    pub id: i32,
    /// 수량.
    pub count: i32,
    /// 확률(`Act/1`만).
    pub prob: Option<i32>,
    /// 직업 제한(`Act/1`만, 0이면 없음).
    pub job: i32,
    /// 성별 제한(`Act/1`만, 기본 2).
    pub gender: i32,
}

impl Default for QuestItem {
    fn default() -> Self {
        Self {
            id: 0,
            count: 0,
            prob: None,
            job: 0,
            gender: 2,
        }
    }
}

/// SP 보상(원본 `QuestReward.SPnJob`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpJob {
    /// SP.
    pub sp: i32,
    /// 직업 목록.
    pub jobs: Vec<i32>,
}

/// 퀘스트 보상 묶음(원본 `QuestReward`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestReward {
    /// 경험치.
    pub exp: i32,
    /// 메소.
    pub meso: i32,
    /// 인기도.
    pub pop: i32,
    /// 펫 친밀도.
    pub pet_tameness: i32,
    /// 성향 경험치(`charismaEXP` … — 이름, 값).
    pub attr_exps: Vec<(String, i32)>,
    /// 아이템.
    pub items: Vec<QuestItem>,
    /// SP.
    pub sps: Vec<SpJob>,
}

impl QuestReward {
    /// 값 개수(원본 `Count`).
    #[must_use]
    pub fn count(&self) -> usize {
        usize::from(self.exp > 0)
            + usize::from(self.meso > 0)
            + usize::from(self.pop > 0)
            + usize::from(self.pet_tameness > 0)
            + self.attr_exps.len()
            + self.items.len()
    }

    /// 하나라도 있는가(원본 `HasValues`).
    #[must_use]
    pub fn has_values(&self) -> bool {
        self.count() > 0
    }

    /// 확률 합의 절댓값(원본 `TotalProb` — `Math.Abs(Items.Sum(i => i.Prob ?? 0))`).
    ///
    /// 항목별 절댓값이 아니라 **합의 절댓값**이다(원본 그대로). 확률이 음수인 항목이 섞이면
    /// 두 값이 달라진다(`-30`·`+20` → 10).
    ///
    /// 합은 `i64`로 넓힌 뒤 포화해 `i32`로 돌려준다 — 원본 C#은 `Math.Abs(int.MinValue)`에서
    /// 예외를 던지고 합이 넘치면 감싸는데, 라이브러리에서 패닉을 내지 않는다.
    #[must_use]
    pub fn total_prob(&self) -> i32 {
        let sum = self
            .items
            .iter()
            .filter_map(|item| item.prob)
            .fold(0_i64, |sum, prob| sum.saturating_add(i64::from(prob)));
        i32::try_from(sum.unsigned_abs()).unwrap_or(i32::MAX)
    }

    /// `reward` 노드에서 만든다(원본 `CreateFromNode` — exp·meso·item).
    #[must_use]
    pub fn from_node(node: Option<&WzNode>) -> Self {
        let Some(node) = node else {
            return Self::default();
        };
        let mut reward = Self {
            exp: child_int(Some(node), "exp", 0),
            meso: child_int(Some(node), "meso", 0),
            ..Self::default()
        };
        if let Some(items) = node.find("item") {
            for item in &items.children {
                let id = child_int(Some(item), "id", 0);
                let count = child_int(Some(item), "count", 0);
                if id > 0 && count > 0 {
                    reward.items.push(QuestItem {
                        id,
                        count,
                        ..QuestItem::default()
                    });
                }
            }
        }
        reward
    }

    /// `Act/1` 노드에서 만든다(원본 `CreateFromAct1Node`).
    #[must_use]
    pub fn from_act1_node(node: Option<&WzNode>) -> Self {
        let Some(node) = node else {
            return Self::default();
        };
        let mut reward = Self {
            exp: child_int(Some(node), "exp", 0),
            meso: child_int(Some(node), "money", 0),
            pop: child_int(Some(node), "pop", 0),
            pet_tameness: child_int(Some(node), "pettameness", 0),
            ..Self::default()
        };
        for attr in [
            "charismaEXP",
            "insightEXP",
            "willEXP",
            "craftEXP",
            "senseEXP",
            "charmEXP",
        ] {
            let value = child_int(Some(node), attr, 0);
            if value > 0 {
                reward.attr_exps.push((attr.to_owned(), value));
            }
        }
        if let Some(items) = node.find("item") {
            for item in &items.children {
                let id = child_int(Some(item), "id", 0);
                let count = child_int(Some(item), "count", 0);
                if id > 0 && count > 0 {
                    reward.items.push(QuestItem {
                        id,
                        count,
                        prob: item.find("prop").and_then(read_int),
                        job: child_int(Some(item), "job", 0),
                        gender: child_int(Some(item), "gender", 2),
                    });
                }
            }
        }
        if let Some(sp) = node.find("sp") {
            for entry in &sp.children {
                let sp_value = child_int(Some(entry), "sp_value", 0);
                if sp_value <= 0 {
                    continue;
                }
                let jobs = entry.find("job").map_or_else(Vec::new, |job| {
                    job.children
                        .iter()
                        .filter_map(read_int)
                        .filter(|id| *id > 0)
                        .collect()
                });
                reward.sps.push(SpJob { sp: sp_value, jobs });
            }
        }
        reward
    }
}

/// `Check/1`의 몹·아이템 항목(원본 `Quest.Check1Item`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Check1Item {
    /// ID.
    pub id: i32,
    /// 수량.
    pub count: i32,
}

/// 퀘스트 하나(원본 `Quest`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Quest {
    /// 퀘스트 ID.
    pub id: i32,
    /// 최소 레벨.
    pub lv_min: i32,
    /// 최대 레벨.
    pub lv_max: i32,
    /// 차단됨.
    pub blocked: bool,
    /// 추천 레벨 상한이 있는가(원본 `LvLimit`).
    pub lv_limit: bool,
    /// 추천에서 제외(원본 `RecommendExcept`).
    pub recommend_except: bool,
    /// 이름(정보 노드의 `name`).
    pub name: Option<String>,
    /// 요구 조건 문구(`demand/base`).
    pub demand_base: Option<String>,
    /// `demandSummary`.
    pub demand_summary: Option<String>,
    /// `placeSummary`.
    pub place_summary: Option<String>,
    /// `rewardSummary`.
    pub reward_summary: Option<String>,
    /// `summary`.
    pub summary: Option<String>,
    /// 설명 0/1/2.
    pub desc: [Option<String>; 3],
    /// 시작 NPC(`Check/0/npc`).
    pub check0_npc: Option<Npc>,
    /// 완료 NPC ID(`Check/1/npc`).
    pub check1_npc_id: i32,
    /// 보상(`reward`).
    pub reward: QuestReward,
    /// 완료 보상(`Act/1`).
    pub act1_reward: QuestReward,
    /// 훈장 분류.
    pub medal_category: i32,
    /// 분류(`category` — `|`로 나눈 숫자).
    pub category: Vec<i32>,
    /// `Check/1`의 몹·아이템(`"mob0"`·`"item0"` 같은 키).
    pub check1_items: BTreeMap<String, Check1Item>,
    /// `Check/1/infoex`(변수 이름 → 조건 참).
    pub check1_infoex: BTreeMap<String, bool>,
}

impl Quest {
    /// `.img` 이름에서 퀘스트 ID를 꺼낸다(원본 `^(\d+)\.img$`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img")?;
        if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// 이미지 노드에서 만든다(원본 `Quest.CreateFromNode(node, …)`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        Self::from_node_with(node, &NoLookup)
    }

    /// 조회기를 쓰는 이미지 모드(원본 `findNode` 인자).
    #[must_use]
    pub fn from_node_with<L: NodeLookup + ?Sized>(node: &WzNode, find: &L) -> Option<Self> {
        let id = Self::id_from_name(&node.name)?;
        Some(Self::read(
            id,
            Some(node),
            node.find("QuestInfo"),
            false,
            find,
        ))
    }

    /// `Quest/QuestInfo.img/<ID>` 항목에서 만든다(원본 `fromInfoNode` 경로).
    #[must_use]
    pub fn from_info_node<L: NodeLookup + ?Sized>(id: i32, node: &WzNode, find: &L) -> Self {
        Self::read(id, None, Some(node), true, find)
    }

    fn read<L: NodeLookup + ?Sized>(
        id: i32,
        root: Option<&WzNode>,
        info: Option<&WzNode>,
        info_mode: bool,
        find: &L,
    ) -> Self {
        let mut quest = Self {
            id,
            ..Self::default()
        };
        let mut recommend_node = None;
        let mut demand_node = None;
        if let Some(info) = info {
            for prop in &info.children {
                match prop.name.as_str() {
                    "name" => quest.name = read_string(prop),
                    "0" => quest.desc[0] = read_string(prop),
                    "1" => quest.desc[1] = read_string(prop),
                    "2" => quest.desc[2] = read_string(prop),
                    "blocked" => quest.blocked = read_int(prop).unwrap_or(0) == 1,
                    "reward" => quest.reward = QuestReward::from_node(Some(prop)),
                    "category" => {
                        for part in read_string(prop)
                            .unwrap_or_else(|| "0|0".to_owned())
                            .split('|')
                        {
                            if let Ok(value) = part.trim().parse() {
                                quest.category.push(value);
                            }
                        }
                    }
                    "medalCategory" => {
                        quest.medal_category = read_int(prop).unwrap_or(0);
                    }
                    "recommend" => recommend_node = Some(prop),
                    "demand" => demand_node = Some(prop),
                    "demandSummary" => quest.demand_summary = read_string(prop),
                    "placeSummary" => quest.place_summary = read_string(prop),
                    "rewardSummary" => quest.reward_summary = read_string(prop),
                    "summary" => quest.summary = read_string(prop),
                    _ => {}
                }
            }
        }

        let check0 = if info_mode {
            lookup(find, &format!("Quest/Check.img/{id}/0"))
        } else {
            child(root, "Check").and_then(|check| check.find("0"))
        };
        if let Some(check0) = check0 {
            for prop in &check0.children {
                match prop.name.as_str() {
                    "npc" => {
                        let npc_id = read_int(prop).unwrap_or(0);
                        let path = format!("Npc/{npc_id:07}.img");
                        quest.check0_npc =
                            lookup(find, &path).map(|node| Npc::from_node(npc_id, node));
                    }
                    "lvmin" => quest.lv_min = read_int(prop).unwrap_or(0),
                    "lvmax" => quest.lv_max = read_int(prop).unwrap_or(0),
                    _ => {}
                }
            }
        }

        let check1 = if info_mode {
            lookup(find, &format!("Quest/Check.img/{id}/1"))
        } else {
            child(root, "Check").and_then(|check| check.find("1"))
        };
        if let Some(check1) = check1 {
            for prop in &check1.children {
                match prop.name.as_str() {
                    "mob" | "item" => {
                        for entry in &prop.children {
                            let id = child_int(Some(entry), "id", 0);
                            let count = child_int(Some(entry), "count", 0);
                            quest.check1_items.insert(
                                format!("{}{}", prop.name, entry.name),
                                Check1Item { id, count },
                            );
                        }
                    }
                    "npc" => quest.check1_npc_id = read_int(prop).unwrap_or(0),
                    "infoex" => {
                        for entry in &prop.children {
                            let variable =
                                child_string(Some(entry), "exVariable").unwrap_or_default();
                            let cond = child_int(Some(entry), "cond", 0);
                            quest.check1_infoex.entry(variable).or_insert(cond > 0);
                        }
                    }
                    _ => {}
                }
            }
        }

        let act1 = if info_mode {
            lookup(find, &format!("Quest/Act.img/{id}/1"))
        } else {
            child(root, "Act").and_then(|act| act.find("1"))
        };
        quest.act1_reward = QuestReward::from_act1_node(act1);

        if let Some(recommend) = recommend_node {
            for prop in &recommend.children {
                match prop.name.as_str() {
                    "lvmin" => quest.lv_min = read_int(prop).unwrap_or(0),
                    "lvmax" => {
                        quest.lv_max = read_int(prop).unwrap_or(0);
                        quest.lv_limit = true;
                    }
                    "except" => quest.recommend_except = true,
                    _ => {}
                }
            }
        }
        if let Some(demand) = demand_node {
            for prop in &demand.children {
                if prop.name == "base" {
                    quest.demand_base = read_string(prop);
                }
            }
        }
        quest
    }

    /// 남은 설명 줄이 있는가(0/1/2 중 하나라도).
    #[must_use]
    pub fn has_desc(&self) -> bool {
        self.desc.iter().any(Option::is_some)
    }
}

fn child<'a>(node: Option<&'a WzNode>, name: &str) -> Option<&'a WzNode> {
    node?.find(name)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use wcr_wz::WzNode;

    use super::{Check1Item, Quest, QuestReward};
    use crate::chara::link::NodeLookup;

    struct Bag<'a> {
        nodes: BTreeMap<String, &'a WzNode>,
    }

    impl NodeLookup for Bag<'_> {
        fn find(&self, path: &str) -> Option<&WzNode> {
            self.nodes.get(path).copied()
        }
    }

    fn quest_image() -> WzNode {
        let mut node = WzNode::directory("1000.img");
        let mut info = WzNode::directory("QuestInfo");
        info.push(WzNode::string("name", "시작 퀘스트"));
        info.push(WzNode::string("0", "첫 줄"));
        info.push(WzNode::int("blocked", 1));
        info.push(WzNode::string("category", "3|7"));
        info.push(WzNode::int("medalCategory", 2));
        let mut reward = WzNode::directory("reward");
        reward.push(WzNode::int("exp", 500));
        reward.push(WzNode::int("meso", 1000));
        let mut item = WzNode::directory("item");
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("id", 2_000_000));
        first.push(WzNode::int("count", 3));
        item.push(first);
        reward.push(item);
        info.push(reward);
        let mut recommend = WzNode::directory("recommend");
        recommend.push(WzNode::int("lvmin", 10));
        recommend.push(WzNode::int("lvmax", 20));
        recommend.push(WzNode::int("except", 0));
        info.push(recommend);
        let mut demand = WzNode::directory("demand");
        demand.push(WzNode::string("base", "레벨 10 이상"));
        info.push(demand);
        node.push(info);

        let mut check = WzNode::directory("Check");
        let mut check0 = WzNode::directory("0");
        check0.push(WzNode::int("npc", 1_000_000));
        check0.push(WzNode::int("lvmin", 10));
        check.push(check0);
        let mut check1 = WzNode::directory("1");
        let mut mob = WzNode::directory("mob");
        let mut mob0 = WzNode::directory("0");
        mob0.push(WzNode::int("id", 100_100));
        mob0.push(WzNode::int("count", 10));
        mob.push(mob0);
        check1.push(mob);
        check1.push(WzNode::int("npc", 1_000_001));
        let mut infoex = WzNode::directory("infoex");
        let mut entry = WzNode::directory("0");
        entry.push(WzNode::string("exVariable", "var1"));
        entry.push(WzNode::int("cond", 1));
        infoex.push(entry);
        check1.push(infoex);
        check.push(check1);
        node.push(check);

        let mut act = WzNode::directory("Act");
        let mut act1 = WzNode::directory("1");
        act1.push(WzNode::int("exp", 300));
        act1.push(WzNode::int("money", 200));
        act1.push(WzNode::int("pop", 3));
        act1.push(WzNode::int("charismaEXP", 10));
        let mut act_item = WzNode::directory("item");
        let mut act_item0 = WzNode::directory("0");
        act_item0.push(WzNode::int("id", 2_000_001));
        act_item0.push(WzNode::int("count", 1));
        act_item0.push(WzNode::int("prop", 50));
        act_item0.push(WzNode::int("gender", 1));
        act_item.push(act_item0);
        act1.push(act_item);
        let mut sp = WzNode::directory("sp");
        let mut sp0 = WzNode::directory("0");
        sp0.push(WzNode::int("sp_value", 2));
        let mut job = WzNode::directory("job");
        job.push(WzNode::int("0", 100));
        job.push(WzNode::int("1", 0));
        sp0.push(job);
        sp.push(sp0);
        act1.push(sp);
        act.push(act1);
        node.push(act);
        node
    }

    #[test]
    fn parses_image_quest() {
        let node = quest_image();
        let mut npc = WzNode::directory("1000000.img");
        npc.push(WzNode::directory("info"));
        let bag = Bag {
            nodes: BTreeMap::from([("Npc/1000000.img".to_owned(), &npc)]),
        };
        let quest = Quest::from_node_with(&node, &bag).expect("quest");
        assert_eq!(quest.id, 1000);
        assert_eq!(quest.name.as_deref(), Some("시작 퀘스트"));
        assert!(quest.blocked);
        assert_eq!(quest.category, vec![3, 7]);
        assert_eq!(quest.medal_category, 2);
        assert_eq!(quest.reward.exp, 500);
        assert_eq!(quest.reward.items[0].count, 3);
        assert_eq!(quest.lv_min, 10);
        assert_eq!(quest.lv_max, 20);
        assert!(quest.lv_limit);
        // 원본은 `recommend/except` 노드가 있으면 값을 보지 않고 참으로 둔다.
        assert!(quest.recommend_except);
        assert_eq!(quest.demand_base.as_deref(), Some("레벨 10 이상"));
        assert!(quest.check0_npc.is_some());
        assert_eq!(quest.check1_npc_id, 1_000_001);
        assert_eq!(
            quest.check1_items.get("mob0"),
            Some(&Check1Item {
                id: 100_100,
                count: 10
            })
        );
        assert_eq!(quest.check1_infoex.get("var1"), Some(&true));
        assert_eq!(quest.act1_reward.exp, 300);
        assert_eq!(quest.act1_reward.meso, 200);
        assert_eq!(quest.act1_reward.pop, 3);
        assert_eq!(
            quest.act1_reward.attr_exps,
            vec![("charismaEXP".to_owned(), 10)]
        );
        assert_eq!(quest.act1_reward.total_prob(), 50);
        assert_eq!(quest.act1_reward.sps[0].sp, 2);
        assert_eq!(quest.act1_reward.sps[0].jobs, vec![100]);
    }

    #[test]
    fn info_mode_uses_lookup_for_check_and_act() {
        let mut info = WzNode::directory("2000");
        info.push(WzNode::string("summary", "요약"));
        let mut check0 = WzNode::directory("0");
        check0.push(WzNode::int("lvmin", 30));
        let mut check1 = WzNode::directory("1");
        check1.push(WzNode::int("npc", 1_000_002));
        let mut act1 = WzNode::directory("1");
        act1.push(WzNode::int("money", 900));
        let bag = Bag {
            nodes: BTreeMap::from([
                ("Quest/Check.img/2000/0".to_owned(), &check0),
                ("Quest/Check.img/2000/1".to_owned(), &check1),
                ("Quest/Act.img/2000/1".to_owned(), &act1),
            ]),
        };
        let quest = Quest::from_info_node(2000, &info, &bag);
        assert_eq!(quest.id, 2000);
        assert_eq!(quest.summary.as_deref(), Some("요약"));
        assert_eq!(quest.lv_min, 30);
        assert_eq!(quest.check1_npc_id, 1_000_002);
        assert_eq!(quest.act1_reward.meso, 900);
    }

    #[test]
    fn total_prob_is_abs_of_sum_like_upstream() {
        let mut reward = QuestReward::default();
        reward.items.push(super::QuestItem {
            prob: Some(-30),
            ..super::QuestItem::default()
        });
        reward.items.push(super::QuestItem {
            prob: Some(20),
            ..super::QuestItem::default()
        });
        // 원본은 합(-10)의 절댓값 10이다(항목별 절댓값의 합 50이 아니다).
        assert_eq!(reward.total_prob(), 10);
    }

    /// 회귀(교차 리뷰 B3): 큰 확률에서도 디버그 빌드 패닉·음수가 나오지 않는다.
    #[test]
    fn total_prob_saturates_instead_of_panicking() {
        let mut reward = QuestReward::default();
        reward.items.push(super::QuestItem {
            prob: Some(i32::MIN),
            ..super::QuestItem::default()
        });
        assert_eq!(reward.total_prob(), i32::MAX, "i32::MIN.abs() 패닉 방지");

        let mut reward = QuestReward::default();
        for _ in 0..3 {
            reward.items.push(super::QuestItem {
                prob: Some(i32::MAX),
                ..super::QuestItem::default()
            });
        }
        assert_eq!(reward.total_prob(), i32::MAX, "합 오버플로 포화");
    }

    /// 회귀(교차 리뷰 M4): `reward`(성장 보상) 갈래 아이템은 성별 제한이 없다(2).
    #[test]
    fn reward_items_have_no_gender_restriction() {
        let quest = Quest::from_node(&quest_image()).expect("quest");
        let item = quest.reward.items.first().expect("보상 아이템");
        assert_eq!(item.gender, 2);
        assert_eq!(item.job, 0);
        assert_eq!(item.prob, None);
    }

    #[test]
    fn non_numeric_names_are_not_quests() {
        assert!(Quest::from_node(&WzNode::directory("QuestInfo")).is_none());
        assert_eq!(Quest::id_from_name("1000.img"), Some(1000));
    }

    #[test]
    fn reward_count_matches_upstream() {
        let mut reward = QuestReward::default();
        assert_eq!(reward.count(), 0);
        assert!(!reward.has_values());
        reward.exp = 1;
        reward.meso = 2;
        reward.items.push(super::QuestItem::default());
        assert_eq!(reward.count(), 3);
        assert!(reward.has_values());
    }
}
