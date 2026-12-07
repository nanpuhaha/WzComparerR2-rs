//! `StringLinker` — `String.wz`·`Item.wz`·`Etc.wz`·`Quest.wz`·`Reactor.wz`의 문자열 사전 (CHR-07).
//!
//! 원본 `WzComparerR2.Common/StringLinker.cs`를 옮겼다. 사전 15개(`StringEqp` … `StringMonsterBook`)를
//! [`StringTable`]로 고정하고, 이미지 하나를 열어 [`StringLinker::load_image`]로 넣는다.
//!
//! # 원본과 같은 점
//!
//! * 이미지별 순회 깊이와 키 규칙(`Eqp.img` 3단, `Etc.img` 2단, `Map.img` 2단, 나머지 1단).
//! * `name`/`desc`/`func`/`pdesc`/`streetName`+`mapName` 읽기와 **모든 자식 값을 `extra`에 복사**
//!   (`AddAllValue`).
//! * `Update`(델타 WZ)는 표를 비우지 않고 값만 덮어쓴다. 값이 없는 항목은 이전 값을 유지한다.
//! * `MonsterBook.img`는 앞서 로드된 `Mob` 이름을 복사하고 `episode`를 설명으로 쓴다(로드 순서 의존).
//!
//! # 원본과 다른 점(의도)
//!
//! * `FullPath`(원본 `tree.FullPath`)는 저장하지 않는다. 카드에는 쓰이지 않고, 경로 문자열을
//!   들고 있으면 메모리만 늘어난다.
//! * `find_node_from_source`(원본 866)는 노드를 빌려 주는 API라 소유 구조에서는 쓸 수 없다.
//!   대신 [`StringLinker::sources`]에 마지막으로 넣은 소스 이름만 남겨 진단에 쓴다.
//! * `Skill`의 `SkillH`/`SkillpH`/`SkillhcH`/`SkillExtraH` 목록은 Slice 2(스킬 툴팁)에서 만든다.
//!   지금은 `extra`에 `h`, `h1`, `pdesc` …가 그대로 들어간다.
//!
//! # UOL
//!
//! 각 항목 노드가 UOL이면 이미지 루트 기준으로 따라간다(원본 `tree.ResolveUol()`). 상한은
//! [`UOL_HOPS`]이고, 순환·이미지 밖 참조는 건너뛴다.

use std::collections::BTreeMap;

use wcr_wz::{UolResolution, WzNode, WzValue};

/// UOL 추적 상한(원본은 무제한이지만 손상된 파일에서 멈추지 않기 위해 둔다).
pub const UOL_HOPS: usize = 16;

/// 문자열 사전(원본 `StringLinker`의 필드 15개).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StringTable {
    /// 장비(`Eqp.img`, `StringEqp`).
    Eqp,
    /// 소비·설치·기타·캐시·펫(`Consume.img`/`Ins.img`/`Etc.img`/`Cash.img`/`Pet.img`, `StringItem`).
    Item,
    /// 몹(`Mob.img`).
    Mob,
    /// NPC(`Npc.img`).
    Npc,
    /// 스킬(`Skill.img`, 숫자 키 — `StringSkill`).
    Skill,
    /// 스킬(`Skill.img`, 이름 키 — `StringSkill2`).
    Skill2,
    /// 맵(`Map.img`).
    Map,
    /// 세트(`Etc.wz/SetItemInfo.img`).
    SetItem,
    /// 퀘스트(`Quest.wz/QuestInfo.img`).
    Quest,
    /// 리액터(`Reactor.wz/*.img`).
    Reactor,
    /// 페밀리어 스킬(`Familiar.img`/`FamiliarSkill.img`의 `skill`).
    FamiliarSkill,
    /// 업적(`Etc.wz/Achievement/AchievementData`).
    Achievement,
    /// 월드 아카이브 몹(`Etc.wz/worldArchive.img`).
    WorldArchiveMob,
    /// 월드 아카이브 NPC(`Etc.wz/worldArchive.img`).
    WorldArchiveNpc,
    /// 몬스터북(`MonsterBook.img`).
    MonsterBook,
}

impl StringTable {
    /// 진단용 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Eqp => "Eqp",
            Self::Item => "Item",
            Self::Mob => "Mob",
            Self::Npc => "Npc",
            Self::Skill => "Skill",
            Self::Skill2 => "Skill2",
            Self::Map => "Map",
            Self::SetItem => "SetItem",
            Self::Quest => "Quest",
            Self::Reactor => "Reactor",
            Self::FamiliarSkill => "FamiliarSkill",
            Self::Achievement => "Achievement",
            Self::WorldArchiveMob => "WorldArchiveMob",
            Self::WorldArchiveNpc => "WorldArchiveNpc",
            Self::MonsterBook => "MonsterBook",
        }
    }

    /// 숫자 키를 쓰는 표인가(`Skill2`만 이름 키).
    #[must_use]
    pub const fn is_named(self) -> bool {
        matches!(self, Self::Skill2)
    }

    const fn next(self) -> Option<Self> {
        match self {
            Self::Eqp => Some(Self::Item),
            Self::Item => Some(Self::Mob),
            Self::Mob => Some(Self::Npc),
            Self::Npc => Some(Self::Skill),
            Self::Skill => Some(Self::Skill2),
            Self::Skill2 => Some(Self::Map),
            Self::Map => Some(Self::SetItem),
            Self::SetItem => Some(Self::Quest),
            Self::Quest => Some(Self::Reactor),
            Self::Reactor => Some(Self::FamiliarSkill),
            Self::FamiliarSkill => Some(Self::Achievement),
            Self::Achievement => Some(Self::WorldArchiveMob),
            Self::WorldArchiveMob => Some(Self::WorldArchiveNpc),
            Self::WorldArchiveNpc => Some(Self::MonsterBook),
            Self::MonsterBook => None,
        }
    }
}

/// 스킬 문자열(`StringResultSkill` — `h` 계열).
///
/// `String.wz/Skill.img`의 `h`(요약문)는 스킬 한 줄 설명의 **정본**이다. 원본은
/// `h`가 없으면 `h1`, `h2` …를 이어 붙이고, 최신 클라이언트는 `h_<레벨>`로 레벨별 문구를 더한다.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillText {
    /// 이름.
    pub name: String,
    /// 설명(`desc` — `#x` 토큰 포함 가능).
    pub desc: Option<String>,
    /// `pdesc`.
    pub pdesc: Option<String>,
    /// 레벨별 요약문(`h`, 없으면 `h1..`).
    pub h: Vec<String>,
    /// `ph`(프리미엄 요약문).
    pub ph: Option<String>,
    /// `hch`.
    pub hch: Option<String>,
    /// `h_<레벨>` 덮어쓰기(레벨 → 문구).
    pub extra_h: BTreeMap<i32, String>,
}

impl SkillText {
    /// 다른 출처에서 읽은 문구를 **비어 있지 않은 항목만** 덮어쓴다(`update = true`).
    ///
    /// 예전에는 `Skill.img`를 덮어쓸 때 `String.wz`가 먼저 채운 `desc`/`h`를 통째로 지웠다.
    pub fn merge(&mut self, other: Self) {
        if !other.name.is_empty() {
            self.name = other.name;
        }
        // `Some("")`도 "값이 있다"로 보면 기존 문구를 지운다. `String.wz`에 `desc = ""`가 있으면
        // 화면에서 설명이 사라졌다(교차 리뷰 재현) — 비어 있지 않은 값만 덮어쓴다.
        if other.desc.as_ref().is_some_and(|text| !text.is_empty()) {
            self.desc = other.desc;
        }
        if other.pdesc.as_ref().is_some_and(|text| !text.is_empty()) {
            self.pdesc = other.pdesc;
        }
        if !other.h.is_empty() && other.h.iter().any(|line| !line.is_empty()) {
            self.h = other.h;
        }
        if other.ph.as_ref().is_some_and(|text| !text.is_empty()) {
            self.ph = other.ph;
        }
        if other.hch.as_ref().is_some_and(|text| !text.is_empty()) {
            self.hch = other.hch;
        }
        for (level, text) in other.extra_h {
            if !text.is_empty() {
                self.extra_h.insert(level, text);
            }
        }
    }

    /// 그 레벨의 요약문(원본 `SelectSkillSummary`의 부분).
    ///
    /// `level`이 0 이하면 `None`. `h`가 한 줄뿐이면 레벨과 무관하게 그 줄을 쓴다.
    #[must_use]
    pub fn summary(&self, level: i32) -> Option<&str> {
        if level > 0
            && let Some(text) = self.extra_h.get(&level).map(String::as_str).or_else(|| {
                self.extra_h
                    .range(..level)
                    .next_back()
                    .map(|(_, text)| text.as_str())
            })
        {
            // `h_<레벨>`은 그 레벨부터 유지된다(원본 `SkillExtraH` 순회).
            return Some(text);
        }
        if level <= 0 {
            return None;
        }
        if let Some(text) = self.h.get(usize::try_from(level - 1).ok()?) {
            return Some(text);
        }
        if self.h.len() == 1 {
            return self.h.first().map(String::as_str);
        }
        None
    }
}

/// 사전 한 항목(원본 `StringResult`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringResult {
    /// 이름(원본 `Name`).
    pub name: String,
    /// 설명(원본 `Desc`; NPC는 `func`, 맵은 `mapDesc`).
    pub desc: Option<String>,
    /// 자식 값 전부(원본 `AddAllValue`). `name`/`desc`도 여기 들어 있다.
    pub extra: BTreeMap<String, String>,
}

impl StringResult {
    /// `extra`에서 값을 꺼낸다.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.extra.get(key).map(String::as_str)
    }

    /// 맵이면 `"거리 : 이름"`(원본은 `streetName : mapName`).
    #[must_use]
    pub fn street_name(&self) -> Option<&str> {
        self.get("streetName")
    }

    /// 맵 이름.
    #[must_use]
    pub fn map_name(&self) -> Option<&str> {
        self.get("mapName")
    }
}

/// 이미지가 들어 있는 WZ 묶음(원본 `Load`의 인자 5개).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SourceArea {
    /// `String.wz`.
    String,
    /// `Item.wz`(예: `Special/0910.img`).
    Item,
    /// `Etc.wz`(예: `SetItemInfo.img`).
    Etc,
    /// `Quest.wz`.
    Quest,
    /// `Reactor.wz`.
    Reactor,
}

/// 문자열 사전 묶음.
#[derive(Debug, Clone, Default)]
pub struct StringLinker {
    by_id: BTreeMap<(StringTable, i32), StringResult>,
    by_name: BTreeMap<(StringTable, String), StringResult>,
    skill_texts: BTreeMap<i32, SkillText>,
    sources: Vec<(SourceArea, String)>,
}

impl StringLinker {
    /// 빈 링커.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 표를 모두 비운다(원본 `Load`의 `Clear()`).
    pub fn clear(&mut self) {
        self.by_id.clear();
        self.by_name.clear();
        self.skill_texts.clear();
        self.sources.clear();
    }

    /// 항목 하나를 직접 넣는다(테스트·데모용).
    pub fn insert(&mut self, table: StringTable, id: i32, result: StringResult) {
        self.by_id.insert((table, id), result);
    }

    /// 이름 키 항목을 넣는다(`Skill2`).
    pub fn insert_named(
        &mut self,
        table: StringTable,
        name: impl Into<String>,
        result: StringResult,
    ) {
        self.by_name.insert((table, name.into()), result);
    }

    /// 숫자 키로 조회한다.
    #[must_use]
    pub fn get(&self, table: StringTable, id: i32) -> Option<&StringResult> {
        self.by_id.get(&(table, id))
    }

    /// 이름 키로 조회한다.
    #[must_use]
    pub fn get_named(&self, table: StringTable, name: &str) -> Option<&StringResult> {
        self.by_name.get(&(table, name.to_owned()))
    }

    /// 장비 이름.
    #[must_use]
    pub fn eqp(&self, id: i32) -> Option<&StringResult> {
        self.get(StringTable::Eqp, id)
    }

    /// 아이템 이름.
    #[must_use]
    pub fn item(&self, id: i32) -> Option<&StringResult> {
        self.get(StringTable::Item, id)
    }

    /// 스킬 문자열(`h` 계열 포함).
    #[must_use]
    pub fn skill_text(&self, id: i32) -> Option<&SkillText> {
        self.skill_texts.get(&id)
    }

    /// 몹 이름.
    #[must_use]
    pub fn mob(&self, id: i32) -> Option<&StringResult> {
        self.get(StringTable::Mob, id)
    }

    /// NPC 이름.
    #[must_use]
    pub fn npc(&self, id: i32) -> Option<&StringResult> {
        self.get(StringTable::Npc, id)
    }

    /// 표의 (ID, 항목)을 ID 오름차순으로 돌려준다(카탈로그·검색).
    ///
    /// `BTreeMap`이라 순서가 결정적이다 — 같은 사전이면 화면 목록도 항상 같다.
    pub fn iter_table(
        &self,
        table: StringTable,
    ) -> impl Iterator<Item = (i32, &StringResult)> + '_ {
        self.by_id
            .range((table, i32::MIN)..=(table, i32::MAX))
            .map(|((_, id), result)| (*id, result))
    }

    /// 표별 항목 수.
    #[must_use]
    pub fn table_len(&self, table: StringTable) -> usize {
        let id_count = self
            .by_id
            .range((table, i32::MIN)..=(table, i32::MAX))
            .count();
        let name_count = match table.next() {
            Some(next) => self
                .by_name
                .range((table, String::new())..(next, String::new()))
                .count(),
            None => self.by_name.range((table, String::new())..).count(),
        };
        id_count + name_count
    }

    /// 전체 항목 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len() + self.by_name.len()
    }

    /// 비어 있는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty() && self.by_name.is_empty()
    }

    /// 지금까지 넣은 소스(영역, 이미지 이름).
    pub fn sources(&self) -> impl Iterator<Item = (SourceArea, &str)> {
        self.sources
            .iter()
            .map(|(area, name)| (*area, name.as_str()))
    }

    /// 이미지 하나를 파싱해 표에 넣는다.
    ///
    /// `image`는 원본 노드 이름(`Eqp.img`, `0910.img` …), `root`는 연 이미지의 루트다.
    /// `update`가 참이면 기존 항목을 남기고 값만 덮어쓴다(원본 `Update`).
    ///
    /// 돌려주는 값은 이번에 넣은 항목 수다(모르는 이미지면 0).
    pub fn load_image(
        &mut self,
        area: SourceArea,
        image: &str,
        root: &WzNode,
        update: bool,
    ) -> usize {
        let count = match (area, image) {
            (SourceArea::String, "Pet.img" | "Cash.img" | "Ins.img" | "Consume.img") => self
                .entries_one_level_at(root, &[], root, StringTable::Item, update, |link| Entry {
                    name: read_text(link, "name"),
                    desc: read_text(link, "desc"),
                }),
            (SourceArea::String, "Etc.img") => {
                // Etc.img/Consume|Install|Etc/ID
                let mut count = 0;
                for group in &root.children {
                    count += self.entries_one_level_at(
                        root,
                        &[group.name.as_str()],
                        group,
                        StringTable::Item,
                        update,
                        |link| Entry {
                            name: read_text(link, "name"),
                            desc: read_text(link, "desc"),
                        },
                    );
                }
                count
            }
            (SourceArea::String, "Familiar.img" | "FamiliarSkill.img") => {
                let mut count = 0;
                for group in &root.children {
                    if group.name == "skill" {
                        count += self.entries_one_level_at(
                            root,
                            &[group.name.as_str()],
                            group,
                            StringTable::FamiliarSkill,
                            update,
                            |link| Entry {
                                name: read_text(link, "name"),
                                desc: read_text(link, "desc"),
                            },
                        );
                    }
                }
                count
            }
            (SourceArea::String, "Mob.img") => {
                self.entries_one_level_at(root, &[], root, StringTable::Mob, update, |link| Entry {
                    name: read_text(link, "name"),
                    desc: None,
                })
            }
            (SourceArea::String, "MonsterBook.img") => {
                // 앞서 로드한 Mob 이름을 복사하고 episode를 설명으로 쓴다.
                let mut count = 0;
                for entry in &root.children {
                    let Some(id) = parse_id(&entry.name) else {
                        continue;
                    };
                    let Some(mob) = self.by_id.get(&(StringTable::Mob, id)).cloned() else {
                        continue;
                    };
                    let Some((link, link_path)) = resolved_node_and_path(root, &[], entry) else {
                        continue;
                    };
                    let Some(episode_node) = link.find("episode") else {
                        continue;
                    };
                    let Some(episode) = resolved_at_path(root, &link_path, episode_node) else {
                        continue;
                    };
                    let mut result = self.take_existing(StringTable::MonsterBook, id, update);
                    apply_entry(
                        &mut result,
                        Entry {
                            name: (!mob.name.is_empty()).then_some(mob.name),
                            desc: value_text(episode),
                        },
                    );
                    merge_extra(&mut result.extra, read_extra(link), update);
                    self.by_id.insert((StringTable::MonsterBook, id), result);
                    count += 1;
                }
                count
            }
            (SourceArea::String, "Npc.img") => {
                self.entries_one_level_at(root, &[], root, StringTable::Npc, update, |link| Entry {
                    name: read_text(link, "name"),
                    desc: read_text(link, "func"),
                })
            }
            (SourceArea::String, "Map.img") => {
                let mut count = 0;
                for group in &root.children {
                    count += self.entries_one_level_at(
                        root,
                        &[group.name.as_str()],
                        group,
                        StringTable::Map,
                        update,
                        |link| {
                            let street = read_text(link, "streetName");
                            let map = read_text(link, "mapName");
                            Entry {
                                name: match (&street, &map) {
                                    (Some(street), Some(map)) => Some(format!("{street} : {map}")),
                                    (_, Some(map)) => Some(map.clone()),
                                    _ => None,
                                },
                                desc: read_text(link, "mapDesc"),
                            }
                        },
                    );
                }
                count
            }
            (SourceArea::String, "Skill.img") => {
                let mut count = 0;
                for entry in &root.children {
                    let Some(link) = resolved_at(root, &[], entry) else {
                        continue;
                    };
                    let entry_values = Entry {
                        name: read_text(link, "name"),
                        desc: read_text(link, "desc"),
                    };
                    let extra = read_extra(link);

                    let mut result = self.take_named(StringTable::Skill2, &entry.name, update);
                    apply_entry(
                        &mut result,
                        Entry {
                            name: entry_values.name.clone(),
                            desc: entry_values.desc.clone(),
                        },
                    );
                    merge_extra(&mut result.extra, extra.clone(), update);
                    self.by_name
                        .insert((StringTable::Skill2, entry.name.clone()), result.clone());

                    let text = read_skill_text(link, &result);
                    if entry.name.len() >= 7
                        && let Some(id) = parse_id(&entry.name)
                    {
                        // `update = true`(다른 출처를 덧씌우는 경우)에는 **기존 문구를 지우지 않고**
                        // 새 값이 있는 항목만 덮어쓴다. 예전에는 통째로 갈아 끼워 `desc`/`h`가 사라졌다.
                        match self.skill_texts.get_mut(&id) {
                            Some(existing) if update => existing.merge(text),
                            _ => {
                                self.skill_texts.insert(id, text);
                            }
                        }

                        let mut merged = self.take_existing(StringTable::Skill, id, update);
                        apply_entry(&mut merged, entry_values);
                        merge_extra(&mut merged.extra, extra, update);
                        self.by_id.insert((StringTable::Skill, id), merged);
                        count += 1;
                    }
                }
                count
            }
            (SourceArea::String, "Eqp.img") => {
                // Eqp.img/Eqp/분류/ID — 원본은 세 겹을 고정으로 돈다(396~414).
                let mut count = 0;
                for group in &root.children {
                    for category in &group.children {
                        count += self.entries_one_level_at(
                            root,
                            &[group.name.as_str(), category.name.as_str()],
                            category,
                            StringTable::Eqp,
                            update,
                            |link| Entry {
                                name: read_text(link, "name"),
                                desc: read_text(link, "desc"),
                            },
                        );
                    }
                }
                count
            }
            (SourceArea::Item, "0910.img") => {
                self.entries_one_level_at(root, &[], root, StringTable::Item, update, |link| {
                    Entry {
                        name: read_text(link, "name"),
                        desc: read_text(link, "desc"),
                    }
                })
            }
            (SourceArea::Etc, "SetItemInfo.img") => {
                self.entries_one_level_at(root, &[], root, StringTable::SetItem, update, |link| {
                    Entry {
                        name: read_text(link, "name"),
                        desc: read_text(link, "desc"),
                    }
                })
            }
            (SourceArea::Quest, "QuestInfo.img" | "QuestInfo") => {
                self.entries_one_level_at(root, &[], root, StringTable::Quest, update, |link| {
                    Entry {
                        name: read_text(link, "name"),
                        desc: read_text(link, "desc"),
                    }
                })
            }
            (SourceArea::Reactor, _) => {
                self.entries_one_level_at(root, &[], root, StringTable::Reactor, update, |link| {
                    Entry {
                        name: read_text(link, "name"),
                        desc: read_text(link, "desc"),
                    }
                })
            }
            (_, "AchievementData") => self.entries_one_level_at(
                root,
                &[],
                root,
                StringTable::Achievement,
                update,
                |link| Entry {
                    name: read_text(link, "name"),
                    desc: read_text(link, "desc"),
                },
            ),
            (_, "worldArchive.img") => 0,
            _ => return 0,
        };
        self.sources.push((area, image.to_owned()));
        count
    }

    /// 자식이 모두 숫자 ID인 디렉터리를 표에 넣는다(UOL은 이미지 루트 기준으로 따라간다).
    fn entries_one_level_at(
        &mut self,
        image_root: &WzNode,
        dir_segments: &[&str],
        dir: &WzNode,
        table: StringTable,
        update: bool,
        build: impl Fn(&WzNode) -> Entry,
    ) -> usize {
        let mut count = 0;
        for entry in &dir.children {
            let Some(id) = parse_id(&entry.name) else {
                continue;
            };
            let Some(link) = resolved_at(image_root, dir_segments, entry) else {
                continue;
            };
            let mut result = self.take_existing(table, id, update);
            apply_entry(&mut result, build(link));
            merge_extra(&mut result.extra, read_extra(link), update);
            self.by_id.insert((table, id), result);
            count += 1;
        }
        count
    }

    fn take_existing(&self, table: StringTable, id: i32, update: bool) -> StringResult {
        if update {
            self.by_id.get(&(table, id)).cloned().unwrap_or_default()
        } else {
            StringResult::default()
        }
    }

    fn take_named(&self, table: StringTable, name: &str, update: bool) -> StringResult {
        if update {
            self.by_name
                .get(&(table, name.to_owned()))
                .cloned()
                .unwrap_or_default()
        } else {
            StringResult::default()
        }
    }
}

/// 항목에서 뽑은 기본 값.
#[derive(Debug, Default)]
struct Entry {
    name: Option<String>,
    desc: Option<String>,
}

fn apply_entry(result: &mut StringResult, entry: Entry) {
    if let Some(name) = entry.name
        && (!name.is_empty() || result.name.is_empty())
    {
        result.name = name;
    }
    if let Some(desc) = entry.desc
        && (!desc.is_empty() || result.desc.as_deref().is_none_or(str::is_empty))
    {
        result.desc = Some(desc);
    }
}

fn merge_extra(
    target: &mut BTreeMap<String, String>,
    incoming: BTreeMap<String, String>,
    update: bool,
) {
    if !update {
        *target = incoming;
        return;
    }
    for (key, value) in incoming {
        if !value.is_empty() || !target.contains_key(&key) {
            target.insert(key, value);
        }
    }
}

/// 원본 `AddAllValue`: 자식의 값 전부를 문자열로 복사한다.
fn read_extra(node: &WzNode) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for child in &node.children {
        if let Some(text) = value_text(child) {
            map.insert(child.name.clone(), text);
        }
    }
    map
}

/// 원본 `GetDefaultString`.
fn read_text(node: &WzNode, key: &str) -> Option<String> {
    node.find(key).and_then(value_text)
}

/// 노드 값 → 문자열(원본 `Convert.ToString`).
fn value_text(node: &WzNode) -> Option<String> {
    match &node.value {
        WzValue::String(text) => Some(text.clone()),
        WzValue::Int(value) => Some(value.to_string()),
        WzValue::Short(value) => Some(value.to_string()),
        WzValue::Long(value) => Some(value.to_string()),
        WzValue::UInt(value) => Some(value.to_string()),
        WzValue::Bool(value) => Some(if *value { "True" } else { "False" }.to_owned()),
        WzValue::Float(value) => Some(value.to_string()),
        WzValue::Double(value) => Some(value.to_string()),
        _ => None,
    }
}

/// 이름이 숫자인가(선행 0 허용, 원본 `Int32.TryParse`).
fn parse_id(name: &str) -> Option<i32> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    name.parse().ok()
}

/// 항목 노드(필요하면 이미지 루트 기준으로 UOL을 따라간 것)를 찾는다.
fn resolved_at<'a>(
    image_root: &'a WzNode,
    dir_segments: &[&str],
    node: &'a WzNode,
) -> Option<&'a WzNode> {
    if matches!(node.value, WzValue::Uol(_)) {
        let path = if dir_segments.is_empty() {
            node.name.clone()
        } else {
            format!("{}/{}", dir_segments.join("/"), node.name)
        };
        match image_root.resolve_uol(&path, UOL_HOPS) {
            UolResolution::Found(target) => image_root.find_path(&target),
            _ => None,
        }
    } else {
        Some(node)
    }
}

fn resolved_node_and_path<'a>(
    image_root: &'a WzNode,
    dir_segments: &[&str],
    node: &'a WzNode,
) -> Option<(&'a WzNode, String)> {
    let path = if dir_segments.is_empty() {
        node.name.clone()
    } else {
        format!("{}/{}", dir_segments.join("/"), node.name)
    };
    if matches!(node.value, WzValue::Uol(_)) {
        match image_root.resolve_uol(&path, UOL_HOPS) {
            UolResolution::Found(target) => image_root.find_path(&target).map(|n| (n, target)),
            _ => None,
        }
    } else {
        Some((node, path))
    }
}

fn resolved_at_path<'a>(
    image_root: &'a WzNode,
    parent_path: &str,
    node: &'a WzNode,
) -> Option<&'a WzNode> {
    if matches!(node.value, WzValue::Uol(_)) {
        let path = if parent_path.is_empty() {
            node.name.clone()
        } else {
            format!("{parent_path}/{}", node.name)
        };
        match image_root.resolve_uol(&path, UOL_HOPS) {
            UolResolution::Found(target) => image_root.find_path(&target),
            _ => None,
        }
    } else {
        Some(node)
    }
}

/// `String.wz/Skill.img` 항목 하나에서 스킬 문자열을 만든다.
fn read_skill_text(link: &WzNode, result: &StringResult) -> SkillText {
    let mut text = SkillText {
        name: result.name.clone(),
        desc: read_text(link, "desc"),
        pdesc: read_text(link, "pdesc"),
        ph: read_text(link, "ph"),
        hch: read_text(link, "hch"),
        ..SkillText::default()
    };
    if let Some(summary) = read_text(link, "h").filter(|summary| !summary.is_empty()) {
        text.h.push(summary);
    } else {
        // `h`가 빈 문자열이면 `h1`부터 모은다(예전에는 빈 `h` 하나만 넣어 문구가 사라졌다).
        for index in 1.. {
            match read_text(link, &format!("h{index}")) {
                Some(summary) if !summary.is_empty() => text.h.push(summary),
                _ => break,
            }
        }
    }
    for child in &link.children {
        if let Some(level) = child.name.strip_prefix("h_")
            && let Ok(level) = level.parse::<i32>()
            && level > 0
            && let Some(summary) = value_text(child)
        {
            text.extra_h.insert(level, summary);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{SourceArea, StringLinker, StringTable};

    fn string_result(name: &str, desc: Option<&str>) -> StringLinker {
        let mut linker = StringLinker::new();
        let mut image = WzNode::directory("Mob.img");
        let mut mob = WzNode::directory("100100");
        mob.push(WzNode::string("name", name));
        if let Some(desc) = desc {
            mob.push(WzNode::string("desc", desc));
        }
        mob.push(WzNode::int("level", 3));
        image.push(mob);
        linker.load_image(SourceArea::String, "Mob.img", &image, false);
        linker
    }

    #[test]
    fn mob_entries_become_name_and_extra() {
        let linker = string_result("달팽이", Some("작은 달팽이"));
        let mob = linker.mob(100_100).expect("mob");
        assert_eq!(mob.name, "달팽이");
        // 원본은 Mob의 Desc를 채우지 않는다(자식 값은 extra에만 복사된다).
        assert_eq!(mob.desc, None);
        assert_eq!(mob.get("desc"), Some("작은 달팽이"));
        assert_eq!(mob.get("level"), Some("3"));
        assert_eq!(linker.table_len(StringTable::Mob), 1);
    }

    #[test]
    fn eqp_entries_are_three_levels_deep() {
        let mut linker = StringLinker::new();
        let mut image = WzNode::directory("Eqp.img");
        let mut group = WzNode::directory("Eqp");
        let mut cap = WzNode::directory("Cap");
        let mut entry = WzNode::directory("1002000");
        entry.push(WzNode::string("name", "빨간 모자"));
        cap.push(entry);
        group.push(cap);
        image.push(group);

        assert_eq!(
            linker.load_image(SourceArea::String, "Eqp.img", &image, false),
            1
        );
        assert_eq!(
            linker.eqp(1_002_000).map(|entry| entry.name.as_str()),
            Some("빨간 모자")
        );
    }

    #[test]
    fn etc_entries_are_two_levels_deep() {
        let mut linker = StringLinker::new();
        let mut image = WzNode::directory("Etc.img");
        let mut group = WzNode::directory("Etc");
        let mut entry = WzNode::directory("04000000");
        entry.push(WzNode::string("name", "초보자"));
        group.push(entry);
        image.push(group);
        linker.load_image(SourceArea::String, "Etc.img", &image, false);
        assert_eq!(
            linker.item(4_000_000).map(|entry| entry.name.as_str()),
            Some("초보자")
        );
    }

    #[test]
    fn update_keeps_old_values_when_new_is_missing() {
        let mut linker = string_result("달팽이", Some("old"));
        let mut update = WzNode::directory("Mob.img");
        let mut mob = WzNode::directory("100100");
        mob.push(WzNode::string("name", "파란 달팽이"));
        update.push(mob);
        linker.load_image(SourceArea::String, "Mob.img", &update, true);
        let entry = linker.mob(100_100).expect("mob");
        assert_eq!(entry.name, "파란 달팽이");
        assert_eq!(
            entry.get("desc"),
            Some("old"),
            "없는 값은 이전 것을 유지한다"
        );
        assert_eq!(entry.get("level"), Some("3"));
    }

    #[test]
    fn non_update_load_replaces_table_entry() {
        let mut linker = string_result("달팽이", Some("old"));
        let mut second = WzNode::directory("Mob.img");
        let mut mob = WzNode::directory("100100");
        mob.push(WzNode::string("name", "새 이름"));
        second.push(mob);
        linker.load_image(SourceArea::String, "Mob.img", &second, false);
        let entry = linker.mob(100_100).expect("mob");
        assert_eq!(entry.name, "새 이름");
        assert_eq!(entry.get("desc"), None, "Load는 기존 값을 지운다");
    }

    #[test]
    fn unknown_image_is_ignored() {
        let mut linker = StringLinker::new();
        let image = WzNode::directory("UI.img");
        assert_eq!(
            linker.load_image(SourceArea::String, "UI.img", &image, false),
            0
        );
        assert!(linker.is_empty());
    }

    #[test]
    fn map_name_combines_street_and_map() {
        let mut linker = StringLinker::new();
        let mut image = WzNode::directory("Map.img");
        let mut group = WzNode::directory("victoria");
        let mut entry = WzNode::directory("100000000");
        entry.push(WzNode::string("streetName", "헤네시스"));
        entry.push(WzNode::string("mapName", "헤네시스"));
        group.push(entry);
        image.push(group);
        linker.load_image(SourceArea::String, "Map.img", &image, false);
        let map = linker.get(StringTable::Map, 100_000_000).expect("map");
        assert_eq!(map.name, "헤네시스 : 헤네시스");
    }

    #[test]
    fn monster_book_copies_mob_name() {
        let mut linker = string_result("달팽이", None);
        let mut book = WzNode::directory("MonsterBook.img");
        let mut entry = WzNode::directory("100100");
        entry.push(WzNode::string("episode", "1화"));
        book.push(entry);
        linker.load_image(SourceArea::String, "MonsterBook.img", &book, false);
        let card = linker
            .get(StringTable::MonsterBook, 100_100)
            .expect("monsterbook");
        assert_eq!(card.name, "달팽이");
        assert_eq!(card.desc.as_deref(), Some("1화"));
    }

    #[test]
    fn uol_entry_node_is_resolved_to_its_target() {
        let mut linker = StringLinker::new();
        let mut image = WzNode::directory("Mob.img");
        let mut target = WzNode::directory("100100");
        target.push(WzNode::string("name", "달팽이"));
        image.push(target);
        let mut link = WzNode::directory("100101");
        link.value = wcr_wz::WzValue::Uol("100100".to_owned());
        image.push(link);

        assert_eq!(
            linker.load_image(SourceArea::String, "Mob.img", &image, false),
            2
        );
        assert_eq!(
            linker.mob(100_101).map(|entry| entry.name.as_str()),
            Some("달팽이"),
            "UOL 항목은 가리키는 노드를 읽어야 한다"
        );
    }

    #[test]
    fn uol_entry_is_followed_inside_image() {
        let mut linker = StringLinker::new();
        let mut image = WzNode::directory("Mob.img");
        let mut target = WzNode::directory("100100");
        target.push(WzNode::string("name", "달팽이"));
        image.push(target);
        let mut link = WzNode::directory("100101");
        link.push(WzNode::string("name", "../100100/name"));
        image.push(link);
        // name 값은 문자열이라 UOL이 아니다 — 항목 노드 자체가 UOL인 경우만 따라간다.
        linker.load_image(SourceArea::String, "Mob.img", &image, false);
        assert_eq!(
            linker.mob(100_101).map(|entry| entry.name.as_str()),
            Some("../100100/name")
        );
    }

    #[test]
    fn skill_entries_land_in_both_tables() {
        let mut linker = StringLinker::new();
        let mut image = WzNode::directory("Skill.img");
        let mut skill = WzNode::directory("1001002");
        skill.push(WzNode::string("name", "슬래시 블러스트"));
        skill.push(WzNode::string("desc", "설명"));
        image.push(skill);
        linker.load_image(SourceArea::String, "Skill.img", &image, false);
        assert_eq!(
            linker
                .get(StringTable::Skill, 1_001_002)
                .map(|entry| entry.name.as_str()),
            Some("슬래시 블러스트")
        );
        assert_eq!(
            linker
                .get_named(StringTable::Skill2, "1001002")
                .map(|entry| entry.name.as_str()),
            Some("슬래시 블러스트")
        );
    }

    #[test]
    fn cross_category_uol_resolves_relative_to_image_root() {
        let mut linker = StringLinker::new();
        // Eqp.img: Eqp/Weapon/1302000 -> ../Coat/1040000
        let mut eqp = WzNode::directory("Eqp.img");
        let mut group = WzNode::directory("Eqp");
        let mut coat = WzNode::directory("Coat");
        let mut target_coat = WzNode::directory("1040000");
        target_coat.push(WzNode::string("name", "흰 반팔 티셔츠"));
        coat.push(target_coat);
        let mut weapon = WzNode::directory("Weapon");
        let mut uol_weapon = WzNode::directory("1302000");
        uol_weapon.value = wcr_wz::WzValue::Uol("../Coat/1040000".to_owned());
        weapon.push(uol_weapon);
        group.push(coat);
        group.push(weapon);
        eqp.push(group);
        assert_eq!(
            linker.load_image(SourceArea::String, "Eqp.img", &eqp, false),
            2
        );
        assert_eq!(
            linker.eqp(1_302_000).map(|entry| entry.name.as_str()),
            Some("흰 반팔 티셔츠")
        );

        // Etc.img: Consume/2000000 -> ../Etc/4000000
        let mut etc = WzNode::directory("Etc.img");
        let mut etc_group = WzNode::directory("Etc");
        let mut etc_target = WzNode::directory("4000000");
        etc_target.push(WzNode::string("name", "달팽이의 껍질"));
        etc_group.push(etc_target);
        let mut consume_group = WzNode::directory("Consume");
        let mut consume_uol = WzNode::directory("2000000");
        consume_uol.value = wcr_wz::WzValue::Uol("../Etc/4000000".to_owned());
        consume_group.push(consume_uol);
        etc.push(etc_group);
        etc.push(consume_group);
        assert_eq!(
            linker.load_image(SourceArea::String, "Etc.img", &etc, false),
            2
        );
        assert_eq!(
            linker.item(2_000_000).map(|entry| entry.name.as_str()),
            Some("달팽이의 껍질")
        );

        // Map.img: victoria/100000000 -> ../ludus/220000000
        let mut map = WzNode::directory("Map.img");
        let mut ludus = WzNode::directory("ludus");
        let mut ludi = WzNode::directory("220000000");
        ludi.push(WzNode::string("streetName", "루더스 호수"));
        ludi.push(WzNode::string("mapName", "루디브리엄"));
        ludus.push(ludi);
        let mut victoria = WzNode::directory("victoria");
        let mut map_uol = WzNode::directory("100000000");
        map_uol.value = wcr_wz::WzValue::Uol("../ludus/220000000".to_owned());
        victoria.push(map_uol);
        map.push(ludus);
        map.push(victoria);
        assert_eq!(
            linker.load_image(SourceArea::String, "Map.img", &map, false),
            2
        );
        assert_eq!(
            linker
                .get(StringTable::Map, 100_000_000)
                .map(|entry| entry.name.as_str()),
            Some("루더스 호수 : 루디브리엄")
        );

        // Familiar.img: skill/9000 -> ../base/9001
        let mut familiar = WzNode::directory("Familiar.img");
        let mut fam_base = WzNode::directory("base");
        let mut fam_target = WzNode::directory("9001");
        fam_target.push(WzNode::string("name", "회복"));
        fam_base.push(fam_target);
        let mut fam_skill = WzNode::directory("skill");
        let mut fam_uol = WzNode::directory("9000");
        fam_uol.value = wcr_wz::WzValue::Uol("../base/9001".to_owned());
        fam_skill.push(fam_uol);
        familiar.push(fam_base);
        familiar.push(fam_skill);
        assert_eq!(
            linker.load_image(SourceArea::String, "Familiar.img", &familiar, false),
            1
        );
        assert_eq!(
            linker
                .get(StringTable::FamiliarSkill, 9_000)
                .map(|entry| entry.name.as_str()),
            Some("회복")
        );
    }

    #[test]
    fn monster_book_resolves_uol_entries_and_episode() {
        let mut linker = string_result("달팽이", None);
        let mut mob2 = WzNode::directory("Mob.img");
        let mut m2 = WzNode::directory("100101");
        m2.push(WzNode::string("name", "파란 달팽이"));
        mob2.push(m2);
        linker.load_image(SourceArea::String, "Mob.img", &mob2, true);

        let mut book = WzNode::directory("MonsterBook.img");
        let mut base = WzNode::directory("100100");
        base.push(WzNode::string("episode", "1화"));
        book.push(base);
        let mut link = WzNode::directory("100101");
        link.value = wcr_wz::WzValue::Uol("100100".to_owned());
        book.push(link);

        assert_eq!(
            linker.load_image(SourceArea::String, "MonsterBook.img", &book, false),
            2
        );
        assert_eq!(
            linker
                .get(StringTable::MonsterBook, 100_101)
                .and_then(|entry| entry.desc.as_deref()),
            Some("1화")
        );
    }

    #[test]
    fn update_preserves_existing_name_and_desc_when_delta_is_empty() {
        let mut linker = StringLinker::new();
        let mut base_npc = WzNode::directory("Npc.img");
        let mut n = WzNode::directory("200000");
        n.push(WzNode::string("name", "로저"));
        n.push(WzNode::string("func", "상점"));
        base_npc.push(n);
        linker.load_image(SourceArea::String, "Npc.img", &base_npc, false);

        let mut delta_npc = WzNode::directory("Npc.img");
        let mut dn = WzNode::directory("200000");
        dn.push(WzNode::string("name", ""));
        dn.push(WzNode::string("func", ""));
        delta_npc.push(dn);
        linker.load_image(SourceArea::String, "Npc.img", &delta_npc, true);

        let npc = linker.npc(200_000).expect("npc");
        assert_eq!(npc.name, "로저");
        assert_eq!(npc.desc.as_deref(), Some("상점"));

        // Skill.img update=true 때도 빈 이름/설명이 기존 값을 덮어쓰지 않는다.
        let mut base_skill = WzNode::directory("Skill.img");
        let mut s = WzNode::directory("1001002");
        s.push(WzNode::string("name", "슬래시"));
        s.push(WzNode::string("desc", "기존 설명"));
        base_skill.push(s);
        linker.load_image(SourceArea::String, "Skill.img", &base_skill, false);

        let mut delta_skill = WzNode::directory("Skill.img");
        let mut ds = WzNode::directory("1001002");
        ds.push(WzNode::string("name", ""));
        ds.push(WzNode::string("desc", ""));
        delta_skill.push(ds);
        linker.load_image(SourceArea::String, "Skill.img", &delta_skill, true);

        let skill = linker.get(StringTable::Skill, 1_001_002).expect("skill");
        assert_eq!(skill.name, "슬래시");
        assert_eq!(skill.desc.as_deref(), Some("기존 설명"));
    }

    #[test]
    fn unknown_image_is_not_recorded_in_sources_and_plus_skill_id_is_rejected() {
        let mut linker = StringLinker::new();
        let ui = WzNode::directory("UI.img");
        assert_eq!(
            linker.load_image(SourceArea::String, "UI.img", &ui, false),
            0
        );
        assert_eq!(linker.sources().count(), 0);

        let mut skill_img = WzNode::directory("Skill.img");
        let mut plus = WzNode::directory("+1001002");
        plus.push(WzNode::string("name", "잘못된 ID"));
        skill_img.push(plus);
        assert_eq!(
            linker.load_image(SourceArea::String, "Skill.img", &skill_img, false),
            0
        );
        assert_eq!(linker.get(StringTable::Skill, 1_001_002), None);
        assert_eq!(linker.sources().count(), 1);
    }

    #[test]
    fn iter_table_and_table_len_use_exact_table_ranges() {
        let mut linker = StringLinker::new();
        let mut mob = WzNode::directory("Mob.img");
        let mut m1 = WzNode::directory("100100");
        m1.push(WzNode::string("name", "달팽이"));
        let mut m2 = WzNode::directory("100101");
        m2.push(WzNode::string("name", "파란 달팽이"));
        mob.push(m1);
        mob.push(m2);
        linker.load_image(SourceArea::String, "Mob.img", &mob, false);

        let mut skill = WzNode::directory("Skill.img");
        let mut s = WzNode::directory("1001002");
        s.push(WzNode::string("name", "스킬"));
        skill.push(s);
        linker.load_image(SourceArea::String, "Skill.img", &skill, false);

        assert_eq!(linker.table_len(StringTable::Mob), 2);
        assert_eq!(linker.table_len(StringTable::Skill), 1);
        assert_eq!(linker.table_len(StringTable::Skill2), 1);
        assert_eq!(linker.iter_table(StringTable::Mob).count(), 2);
        assert_eq!(linker.iter_table(StringTable::Eqp).count(), 0);
    }
}
