//! 원본 툴팁 렌더러 11종 — 퀘스트·업적·맵·패밀리어·데미지 스킨·캐시 패키지·레시피·리액터·
//! 모프·도움말·월드 아카이브.
//!
//! 이슈 #32가 `WzComparerR2/CharaSimControl/`의 렌더러 23종 중 남은 17종을 옮겼고, 그중
//! **모델 카드 11종**이 여기 있다(나머지 6종은 [`super`]의 장비·아이템·스킬·몹·NPC·세트).
//!
//! # 옮기는 방식
//!
//! 원본은 GDI+로 리소스 비트맵(프레임·아이콘·별)을 붙이고 좌표를 직접 잡는다. 이 크레이트는
//! 픽셀을 모르므로 **원본이 그리는 줄의 순서와 조건 분기**를 [`TooltipCard`]로 옮기고, 리소스
//! 장식(프레임·등급 보석·`UIToolTip_img_Item_Frame2_cover`)은 카드 테두리로 대신한다
//! (`docs/charasim-arch.md` §6). 그림이 내용인 곳(맵 미니맵, 리액터 썸네일, 모프 기본 그림,
//! 패밀리어 커버)은 부르는 쪽이 디코드한 [`IconImage`]를 넘기면 [`CardBlock::Portrait`]로 그린다.
//!
//! # 대조표
//!
//! | 원본 | 함수 | 원본이 그리는 것 |
//! |---|---|---|
//! | `QuestTooltipRenderer.cs`(1,078) | [`quest_card_with`] | 상태 3종 설명·권장 레벨·요구/장소·보상(아이콘·확률·직업·성별)·SP/EXP/메소/인기도/친밀도/전문기술 |
//! | `AchievementTooltipRenderer.cs`(365) | [`achievement_card_with`] | 이름·점수·기간·설명·미션·카테고리·선행·숨김·보상 |
//! | `MapTooltipRenderer.cs`(444) | [`map_card_with`] | 거리/이름/ID·스타포스/아케인/어센틱·설명·BGM·몹(Lv)·NPC·미니맵·맵마크 |
//! | `FamiliarTooltipRender.cs`(429) | [`familiar_card_with`] | 몹 그림·이름·스킬 이름 |
//! | `DamageSkinTooltipRenderer.cs`(633) | [`damageskin_card_with`] | 숫자 표기 4종 표본·확장 효과·단위 |
//! | `CashPackageRender.cs`(575) | [`cashpackage_card_with`] | 판매기간·구매제한·설명·구성품(가격·할인·보너스·기간)·합계 |
//! | `RecipeTooltipRender.cs`(146) | [`recipe_card`] | 제작아이템·제작결과(확률)·제작재료 |
//! | `ReactorTooltipRenderer.cs`(86) | [`reactor_card`] | 이름·클립 수·액션 |
//! | `MorphTooltipRenderer.cs`(53) | [`morph_card`] | 그림 한 장 |
//! | `HelpTooltipRender.cs`(96) | [`help_card`] | 가운데 제목·설명(폭 270) |
//! | `WorldArchiveTooltipRender.cs`(249) | [`world_archive_card`] | 월드 아카이브 문구·몬스터북·NPC 대사 |

use crate::chara::achievement::Achievement;
use crate::chara::cashpackage::{CashPackage, Commodity};
use crate::chara::damageskin::DamageSkin;
use crate::chara::equip::ExclusiveEquip;
use crate::chara::familiar::Familiar;
use crate::chara::item_string::{to_cjk_number_expr, to_thousands_number_expr};
use crate::chara::map::Map;
use crate::chara::morph::Morph;
use crate::chara::quest::Quest;
use crate::chara::reactor::Reactor;
use crate::chara::recipe::Recipe;
use crate::chara::tooltip::{
    CARD_WIDTH, CardBlock, IconImage, InlineImageLookup, MUTED_COLOR, ORANGE, ORANGE_BRIGHT, RED,
    TEXT_COLOR, TooltipCard, TooltipSpan, push_quest_text,
};
use crate::string_linker::{StringLinker, StringTable};
use crate::text::markup::{MAP_BGM, NameResolver, QUEST_DEFAULT, parse_inline_with};

/// 카드 폭보다 넓은 폭(원본 퀘스트 322·캐시 300·레시피 290·맵 자유 폭).
pub const WIDE_CARD_WIDTH: u32 = 322;

fn title(card: &mut TooltipCard, text: impl Into<String>, missing: &str) {
    let text = text.into();
    card.blocks.push(CardBlock::Title {
        text: if text.is_empty() {
            missing.to_owned()
        } else {
            text
        },
        color: TEXT_COLOR,
    });
}

fn line(card: &mut TooltipCard, text: impl Into<String>) {
    card.blocks.push(CardBlock::Line {
        text: text.into(),
        color: TEXT_COLOR,
    });
}

fn colored(card: &mut TooltipCard, text: impl Into<String>, color: crate::tooltip::Color) {
    card.blocks.push(CardBlock::Line {
        text: text.into(),
        color,
    });
}

fn muted(card: &mut TooltipCard, text: impl Into<String>) {
    card.blocks.push(CardBlock::Line {
        text: text.into(),
        color: MUTED_COLOR,
    });
}

fn section(card: &mut TooltipCard, text: impl Into<String>) {
    card.blocks.push(CardBlock::Section {
        text: text.into(),
        color: ORANGE_BRIGHT,
    });
}

fn centered(card: &mut TooltipCard, text: impl Into<String>, color: crate::tooltip::Color) {
    card.blocks.push(CardBlock::Centered {
        text: text.into(),
        color,
    });
}

fn divider(card: &mut TooltipCard) {
    card.blocks.push(CardBlock::Divider);
}

fn portrait(card: &mut TooltipCard, image: Option<IconImage>, max_width: u32, max_height: u32) {
    if let Some(image) = image {
        card.blocks.push(CardBlock::Portrait {
            image: Some(image),
            max_width,
            max_height,
        });
    }
}

fn entry_name(entry: Option<&crate::string_linker::StringResult>) -> Option<String> {
    entry
        .map(|entry| entry.name.clone())
        .filter(|name| !name.is_empty())
}

fn item_name(linker: &StringLinker, id: i32) -> String {
    entry_name(linker.item(id).or_else(|| linker.eqp(id))).unwrap_or_else(|| id.to_string())
}

fn mob_name(linker: &StringLinker, id: i32) -> String {
    entry_name(linker.mob(id)).unwrap_or_else(|| id.to_string())
}

fn npc_name(linker: &StringLinker, id: i32) -> String {
    entry_name(linker.npc(id)).unwrap_or_else(|| id.to_string())
}

/// `StringLinker`로 퀘스트 태그 이름을 푸는 해석기(원본 `ReplaceQuestString`).
///
/// `#a<n>#`의 수집 진행은 [`Quest::check1_items`]의 `mob<n-1>`을 본다(원본과 같다).
#[derive(Debug)]
pub struct QuestNames<'a> {
    /// 문자열 사전.
    pub linker: &'a StringLinker,
    /// 진행도를 볼 퀘스트.
    pub quest: Option<&'a Quest>,
}

impl NameResolver for QuestNames<'_> {
    fn item_name(&self, id: i32) -> Option<String> {
        entry_name(self.linker.item(id).or_else(|| self.linker.eqp(id)))
    }

    fn npc_name(&self, id: i32) -> Option<String> {
        entry_name(self.linker.npc(id))
    }

    fn mob_name(&self, id: i32) -> Option<String> {
        entry_name(self.linker.mob(id))
    }

    fn map_name(&self, id: i32) -> Option<String> {
        self.linker
            .get(StringTable::Map, id)
            .map(|entry| entry.map_name().unwrap_or(&entry.name).to_owned())
            .filter(|name| !name.is_empty())
    }

    fn quest_name(&self, id: i32) -> Option<String> {
        entry_name(self.linker.get(StringTable::Quest, id))
    }

    fn skill_name(&self, id: i32) -> Option<String> {
        entry_name(self.linker.get(StringTable::Skill, id))
    }

    fn quest_progress_tag(&self, digits: &str) -> Option<(i32, i32)> {
        // 원본 `ReplaceQuestString`은 태그를 `a{Quest.ID}`로 보고 나머지를 번호로 쓴후
        // `Check/1`의 `mob<번호-1>`을 본다.
        let quest = self.quest?;
        let index = digits.strip_prefix(&quest.id.to_string())?;
        let index: i32 = index.parse().ok()?;
        let item = quest
            .check1_items
            .get(&format!("mob{}", index.checked_sub(1)?))?;
        Some((0, item.count))
    }
}

/// 이름 해석기를 퀘스트 태그까지 넓힌 [`NameResolver`] 구현(장비·아이템 설명용).
#[derive(Debug)]
pub struct LinkerNames<'a>(pub &'a StringLinker);

impl NameResolver for LinkerNames<'_> {
    fn item_name(&self, id: i32) -> Option<String> {
        entry_name(self.0.item(id).or_else(|| self.0.eqp(id)))
    }

    fn npc_name(&self, id: i32) -> Option<String> {
        entry_name(self.0.npc(id))
    }

    fn mob_name(&self, id: i32) -> Option<String> {
        entry_name(self.0.mob(id))
    }

    fn map_name(&self, id: i32) -> Option<String> {
        self.0
            .get(StringTable::Map, id)
            .map(|entry| entry.map_name().unwrap_or(&entry.name).to_owned())
            .filter(|name| !name.is_empty())
    }
}

// ---------------------------------------------------------------------------
// 업적
// ---------------------------------------------------------------------------

/// 업적 카드에 밖에서 채우는 것들.
#[derive(Debug, Clone, Default)]
pub struct AchievementSources {
    /// 보상 아이콘(원본은 첫 보상 하나만 그린다).
    pub reward_icon: Option<IconImage>,
}

/// 업적 카드 — 원본 `AchievementTooltipRenderer.Render`.
#[must_use]
pub fn achievement_card(achievement: &Achievement, linker: &StringLinker) -> TooltipCard {
    achievement_card_with(achievement, linker, &AchievementSources::default())
}

/// 아이콘을 붙인 업적 카드.
#[must_use]
pub fn achievement_card_with(
    achievement: &Achievement,
    linker: &StringLinker,
    sources: &AchievementSources,
) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = entry_name(linker.get(StringTable::Achievement, achievement.id))
        .unwrap_or_else(|| "(null)".to_owned());
    title(&mut card, name, "(null)");

    // 난이도 아이콘은 글자로 대신한다(`normal`이면 원본도 아이콘만 그린다).
    if achievement.difficulty != "normal" && !achievement.difficulty.is_empty() {
        centered(
            &mut card,
            format!("[{}]", achievement.difficulty),
            TEXT_COLOR,
        );
    }
    if achievement.score > 0 {
        line(&mut card, format!("[{}점]", achievement.score));
    }
    if let (Some(start), Some(end)) = (&achievement.start, &achievement.end)
        && let (Some(start), Some(end)) =
            (format_achievement_time(start), format_achievement_time(end))
    {
        line(&mut card, format!("{start} ~ {end}"));
    }
    if let Some(desc) = linker
        .get(StringTable::Achievement, achievement.id)
        .and_then(|entry| entry.desc.clone())
        .filter(|desc| !desc.is_empty())
    {
        for text in desc.lines() {
            muted(&mut card, text);
        }
    }

    // 카테고리(원본 `mainCategory` / `subCategory`를 한국어로).
    let mut category = Vec::new();
    if let Some(main) = achievement.main_category_label() {
        category.push(main.to_owned());
    }
    if let Some(sub) = achievement.sub_category_label() {
        category.push(sub.to_owned());
    }

    // 설명과 아래 영역의 경계(원본은 상단·중단 그림 사이에서 9px 띄운다) — 그릴 것이 있을 때만.
    if achievement.show_missions()
        || achievement.hidden()
        || !achievement.prior_ids.is_empty()
        || !category.is_empty()
    {
        divider(&mut card);
    }

    // 미션(원본은 두 칸으로 그린다 — 카드는 한 줄씩).
    if achievement.show_missions() {
        section(&mut card, "[미션]");
        for mission in &achievement.missions {
            line(&mut card, format!("· {mission}"));
        }
    }

    if !category.is_empty() {
        muted(&mut card, format!("카테고리: {}", category.join(" / ")));
    }

    // 선행 업적(`이름(00001)`).
    if !achievement.prior_ids.is_empty() {
        let names: Vec<String> = achievement
            .prior_ids
            .iter()
            .map(|id| {
                let name = entry_name(linker.get(StringTable::Achievement, *id))
                    .unwrap_or_else(|| "null".to_owned());
                format!("{name}({id:05})")
            })
            .collect();
        muted(&mut card, format!("선행 업적: {}", names.join(", ")));
    }

    // 숨김 업적.
    if achievement.hidden() {
        muted(&mut card, "업적창에 표시되지 않음");
    }

    // 보상(원본은 첫 보상의 아이콘과 설명을 그린다). 보상이 없으면 구분선도 없다 —
    // 원본은 `HasRewards`에 따라 다른 하단 그림을 쓰기 때문이다.
    if achievement.has_rewards() {
        divider(&mut card);
        if let Some(reward) = achievement.rewards.first() {
            portrait(&mut card, sources.reward_icon.clone(), 40, 40);
            let name = item_name(linker, reward.id);
            let mut text = format!("[보상] {name}");
            if !reward.desc.is_empty() {
                text.push_str(&format!(" — {}", reward.desc));
            }
            colored(&mut card, text, ORANGE);
        }
        for reward in achievement.rewards.iter().skip(1) {
            let mut text = format!("[보상] {}", item_name(linker, reward.id));
            if !reward.desc.is_empty() {
                text.push_str(&format!(" — {}", reward.desc));
            }
            colored(&mut card, text, ORANGE);
        }
    }
    card
}

/// 원본 `yyyyMMddHHmmss` → `yyyy년 MM월 dd일 HH시 mm분`.
fn format_achievement_time(text: &str) -> Option<String> {
    // 원본은 `DateTime.TryParseExact("yyyyMMddHHmmss")`로 읽는다 — 범위를 벗어난 값은 줄을 안 그린다.
    if text.len() != 14 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let field = |range: std::ops::Range<usize>| text[range].parse::<u32>().ok();
    let (year, month, day) = (field(0..4)?, field(4..6)?, field(6..8)?);
    let (hour, minute, second) = (field(8..10)?, field(10..12)?, field(12..14)?);
    if year == 0
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    Some(format!(
        "{year:04}년 {month:02}월 {day:02}일 {hour:02}시 {minute:02}분"
    ))
}

// ---------------------------------------------------------------------------
// 퀘스트
// ---------------------------------------------------------------------------

/// 퀘스트 카드의 상태(원본 `Quest.State`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuestState {
    /// 시작 가능(설명 0).
    #[default]
    Available,
    /// 진행 중(설명 1).
    InProgress,
    /// 완료(설명 2).
    Completed,
}

impl QuestState {
    /// 설명 배열의 인덱스.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Available => 0,
            Self::InProgress => 1,
            Self::Completed => 2,
        }
    }

    /// 원본 `stateText`.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Available => "시작 가능",
            Self::InProgress => "진행 중",
            Self::Completed => "완료",
        }
    }
}

/// 퀘스트 카드에 밖에서 채우는 것들.
#[derive(Clone, Copy, Default)]
pub struct QuestSources<'a> {
    /// 상태(원본 `DefaultState` 기본 0).
    pub state: QuestState,
    /// 시작 NPC 그림(원본 `SetNpcImage`).
    pub npc_image: Option<&'a IconImage>,
    /// 보상 아이콘 표(`#i`·`#v`·`#@…@`가 가리키는 그림).
    pub images: Option<&'a dyn InlineImageLookup>,
}

impl std::fmt::Debug for QuestSources<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QuestSources")
            .field("state", &self.state)
            .field("npc_image", &self.npc_image.map(|image| &image.alt))
            .field("images", &self.images.is_some())
            .finish()
    }
}

/// 퀘스트 카드 — 원본 `QuestTooltipRenderer.RenderBase`.
#[must_use]
pub fn quest_card(quest: &Quest, linker: &StringLinker) -> TooltipCard {
    quest_card_with(quest, linker, &QuestSources::default())
}

/// 상태·그림을 지정한 퀘스트 카드.
#[must_use]
pub fn quest_card_with(
    quest: &Quest,
    linker: &StringLinker,
    sources: &QuestSources<'_>,
) -> TooltipCard {
    let mut card = TooltipCard::new();
    card.width = WIDE_CARD_WIDTH;
    let names = QuestNames {
        linker,
        quest: Some(quest),
    };
    let no_images = crate::chara::tooltip::NoImages;
    let images: &dyn InlineImageLookup = sources.images.unwrap_or(&no_images);

    // 이름(원본 `Compact(…, 200)`).
    let name = entry_name(linker.get(StringTable::Quest, quest.id))
        .or_else(|| quest.name.clone().filter(|name| !name.is_empty()))
        .unwrap_or_else(|| "(null)".to_owned());
    card.blocks.push(CardBlock::Title {
        text: name,
        color: TEXT_COLOR,
    });

    // 권장 레벨.
    if quest.lv_min > 0 {
        let text = if quest.recommend_except && !quest.lv_limit {
            format!("권장 레벨 : {} 이상", quest.lv_min)
        } else {
            let lv_max = if quest.lv_max > 0 {
                quest.lv_max
            } else {
                quest.lv_min.saturating_add(4)
            };
            format!("권장 레벨 : {} ~ {lv_max}", quest.lv_min)
        };
        colored(&mut card, text, QUEST_DEFAULT);
    }

    portrait(&mut card, sources.npc_image.cloned(), 80, 100);

    let state = sources.state;
    let mut content: Vec<String> = Vec::new();
    if state == QuestState::InProgress {
        // 원본 `target0`(요약) · `target1`(요구·완료 NPC) · `target2`(수행 장소).
        let trim = |text: &Option<String>| {
            text.as_ref()
                .map(|text| text.trim_end_matches(['\r', '\n']).to_owned())
                .filter(|text| !text.is_empty())
        };
        let summary = trim(&quest.summary);
        let demand = trim(&quest.demand_base).or_else(|| trim(&quest.demand_summary));
        let mut second = Vec::new();
        if let Some(demand) = &demand {
            second.push(demand.clone());
        }
        if quest.check1_npc_id > 0 {
            let prefix = if demand.is_some() { "> " } else { "" };
            // 원본은 `#$p{GetNpcName}#에게 가자`를 만든다 — NPC 이름만 청록으로 물들고
            // `에게 가자`는 기본색으로 돌아온다.
            second.push(format!(
                "{prefix}#$p{}#에게 가자",
                npc_name(linker, quest.check1_npc_id)
            ));
        }
        let mut groups = Vec::new();
        if let Some(summary) = summary {
            groups.push(summary);
        }
        if !second.is_empty() {
            groups.push(second.join("\n"));
        }
        if let Some(place) = trim(&quest.place_summary) {
            groups.push(format!("수행 장소 :\n{place}"));
        }
        content.push(groups.join("\n\n"));
    }
    if let Some(desc) = &quest.desc[state.index()]
        && !desc.is_empty()
    {
        content.push(desc.clone());
    }
    for chunk in &content {
        if chunk.is_empty() {
            continue;
        }
        push_quest_text(&mut card, chunk, QUEST_DEFAULT, &names, images);
    }

    // 보상(시작 가능·진행 중) 또는 완료 보상(완료).
    if state != QuestState::Completed {
        if quest.reward.has_values() {
            divider(&mut card);
            section(&mut card, "[보상]");
            push_quest_reward(&mut card, &quest.reward, linker, &names, images);
        }
    } else if quest.act1_reward.has_values() {
        divider(&mut card);
        section(&mut card, "[완료 보상]");
        push_act1_reward(&mut card, &quest.act1_reward, linker, &names, images);
    }

    // 상태(원본은 카드 아래에 그린다).
    let mut state_text = format!("상태: {}", state.label());
    if quest.blocked {
        state_text.push_str(" / 퀘스트 시작 불가");
    }
    muted(&mut card, state_text);
    card
}

/// 원본 `DrawRewardItems` — 아이템 이름과 수량(아이콘 자리는 표가 있을 때).
fn push_quest_reward(
    card: &mut TooltipCard,
    reward: &crate::chara::quest::QuestReward,
    linker: &StringLinker,
    names: &QuestNames<'_>,
    images: &dyn InlineImageLookup,
) {
    for item in &reward.items {
        let mut spans: Vec<TooltipSpan> = Vec::new();
        let key = format!("item:{}", item.id);
        if let Some(icon) = names.item_icon(item.id).or_else(|| images.image(&key)) {
            spans.push(TooltipSpan::Image {
                image: icon,
                width: 32,
                height: 32,
            });
        }
        spans.push(TooltipSpan::text(
            format!(" {} x {}", item_name(linker, item.id), item.count),
            TEXT_COLOR,
        ));
        card.blocks.push(CardBlock::InlineLine { spans });
    }
    if reward.exp > 0 {
        line(card, format!("경험치 {}", reward.exp));
    }
    if reward.meso > 0 {
        line(card, format!("메소 {}", reward.meso));
    }
    if reward.pop > 0 {
        line(card, format!("인기도 {}", reward.pop));
    }
}

/// 원본 `DrawAct1RewardItems` — 확률·직업·성별·SP/EXP/메소/인기도/친밀도/전문기술.
fn push_act1_reward(
    card: &mut TooltipCard,
    reward: &crate::chara::quest::QuestReward,
    linker: &StringLinker,
    names: &QuestNames<'_>,
    images: &dyn InlineImageLookup,
) {
    let total_prob = reward.total_prob().max(0);
    for item in &reward.items {
        let mut spans: Vec<TooltipSpan> = Vec::new();
        let key = format!("item:{}", item.id);
        if let Some(icon) = names.item_icon(item.id).or_else(|| images.image(&key)) {
            spans.push(TooltipSpan::Image {
                image: icon,
                width: 32,
                height: 32,
            });
        }
        let mut text = format!(" {} {}개", item_name(linker, item.id), item.count);
        if let Some(prob) = item.prob
            && total_prob > 0
        {
            let percent = f64::from(prob.unsigned_abs()) / f64::from(total_prob) * 100.0;
            text.push_str(&format!(" ({percent:.2}%)"));
        }
        if item.job >= 0 {
            let jobs = quest_job_texts(item.job);
            if !jobs.is_empty() {
                text.push_str(&format!(" ({})", jobs.join(", ")));
            }
        }
        if (0..2).contains(&item.gender) {
            text.push_str(if item.gender == 0 { " (남)" } else { " (여)" });
        }
        spans.push(TooltipSpan::text(text, TEXT_COLOR));
        card.blocks.push(CardBlock::InlineLine { spans });
    }
    for sp in &reward.sps {
        let jobs: Vec<&str> = sp
            .jobs
            .iter()
            .map(|job| crate::chara::item_string::job_name(*job).unwrap_or(""))
            .filter(|name| !name.is_empty())
            .collect();
        if jobs.is_empty() {
            line(card, format!("{} sp", sp.sp));
        } else {
            line(card, format!("{} sp ({})", sp.sp, jobs.join(", ")));
        }
    }
    if reward.exp > 0 {
        line(card, format!("{} exp", reward.exp));
    }
    if reward.meso > 0 {
        line(card, format!("{} 메소", reward.meso));
    }
    if reward.pop > 0 {
        line(card, format!("{}", reward.pop));
    }
    if reward.pet_tameness > 0 {
        line(card, format!("{}", reward.pet_tameness));
    }
    if !reward.attr_exps.is_empty() {
        let attrs: Vec<String> = reward
            .attr_exps
            .iter()
            .filter_map(|(key, value)| {
                let label = match key.as_str() {
                    "charismaEXP" => "카리스마",
                    "insightEXP" => "통찰력",
                    "willEXP" => "의지",
                    "craftEXP" => "손재주",
                    "senseEXP" => "감성",
                    "charmEXP" => "매력",
                    _ => return None,
                };
                Some(format!("{label} {value}"))
            })
            .collect();
        if !attrs.is_empty() {
            line(card, format!(" {}", attrs.join(",")));
        }
    }
}

/// `item.Job` 비트 → 직업 이름(원본 `DrawAct1RewardItems`).
fn quest_job_texts(job: i32) -> Vec<&'static str> {
    const JOBS: [&str; 6] = ["초보자", "전사", "마법사", "궁수", "도적", "해적"];
    let mut texts = Vec::new();
    for (index, name) in JOBS.iter().enumerate() {
        if job & (1 << index) != 0 {
            texts.push(*name);
        }
    }
    texts
}

// ---------------------------------------------------------------------------
// 맵
// ---------------------------------------------------------------------------

/// 맵 카드에 밖에서 채우는 것들.
#[derive(Debug, Clone, Default)]
pub struct MapSources {
    /// 미니맵 그림(원본 `miniMap/canvas`).
    pub minimap: Option<IconImage>,
    /// 맵 마크 그림(원본 `Map/MapHelper.img/mark/<mapMark>`).
    pub map_mark: Option<IconImage>,
    /// 몹 레벨(`Mob/<id>.img/info/level`) — 원본은 이름 뒤에 `(Lv.N)`을 붙인다.
    pub mob_levels: std::collections::BTreeMap<i32, i32>,
}

/// 맵 카드 — 원본 `MapTooltipRenderer.Render`.
#[must_use]
pub fn map_card(map: &Map, linker: &StringLinker) -> TooltipCard {
    map_card_with(map, linker, &MapSources::default())
}

/// 미니맵·맵마크를 붙인 맵 카드.
#[must_use]
pub fn map_card_with(map: &Map, linker: &StringLinker, sources: &MapSources) -> TooltipCard {
    let mut card = TooltipCard::new();
    card.width = WIDE_CARD_WIDTH;

    // 이름(원본은 거리와 이름을 두 줄로, ID를 오른쪽에 붙인다).
    let entry = linker
        .get(StringTable::Map, map.map_id)
        .or_else(|| map.link.and_then(|link| linker.get(StringTable::Map, link)));
    let street = entry
        .and_then(|entry| entry.street_name())
        .unwrap_or("(null)")
        .to_owned();
    let name = entry
        .and_then(|entry| entry.map_name())
        .unwrap_or("(null)")
        .to_owned();
    card.blocks.push(CardBlock::Title {
        text: street,
        color: TEXT_COLOR,
    });
    line(&mut card, name);
    muted(&mut card, format!("ID:{}", map.map_id));

    // 스타포스·아케인포스·어센틱포스(원본은 아이콘 + 숫자).
    if map.barrier > 0 {
        colored(
            &mut card,
            format!("[스타포스] {}", map.barrier),
            ORANGE_BRIGHT,
        );
    } else if map.barrier_arc > 0 {
        colored(
            &mut card,
            format!("[아케인포스] {}", map.barrier_arc),
            ORANGE,
        );
    } else if map.barrier_aut > 0 {
        colored(&mut card, format!("[어센틱포스] {}", map.barrier_aut), RED);
    }

    // 맵 마크·미니맵 그림.
    portrait(&mut card, sources.map_mark.clone(), 40, 40);
    portrait(&mut card, sources.minimap.clone(), CARD_WIDTH, 160);

    // 설명(`mapDesc`).
    if let Some(desc) = entry.and_then(|entry| entry.desc.clone())
        && !desc.is_empty()
    {
        for text in desc.lines() {
            line(&mut card, text);
        }
    }

    // 배경음.
    if let Some(bgm) = &map.bgm
        && !bgm.is_empty()
    {
        colored(&mut card, bgm, MAP_BGM);
    }

    // 몹(이름 + (Lv.N), 빨강).
    for mob in &map.mobs {
        let mut text = mob_name(linker, *mob);
        if let Some(level) = sources.mob_levels.get(mob) {
            text.push_str(&format!("(Lv.{level})"));
        }
        colored(&mut card, text, RED);
    }

    // NPC(청록).
    for npc in &map.npcs {
        colored(
            &mut card,
            npc_name(linker, *npc),
            crate::chara::tooltip::CYAN,
        );
    }
    card
}

// ---------------------------------------------------------------------------
// 패밀리어
// ---------------------------------------------------------------------------

/// 패밀리어 카드에 밖에서 채우는 것들.
#[derive(Debug, Clone, Default)]
pub struct FamiliarSources {
    /// 몹 그림(원본 `FamiliarCover` 또는 연결 몹의 `Default`).
    pub cover: Option<IconImage>,
    /// 등급(원본 `FamiliarTier` — 4 이상이면 전설 테두리).
    pub tier: i32,
}

/// 패밀리어 카드 — 원본 `FamiliarTooltipRender`.
#[must_use]
pub fn familiar_card(familiar: &Familiar, linker: &StringLinker) -> TooltipCard {
    familiar_card_with(familiar, linker, &FamiliarSources::default())
}

/// 그림을 붙인 패밀리어 카드.
#[must_use]
pub fn familiar_card_with(
    familiar: &Familiar,
    linker: &StringLinker,
    sources: &FamiliarSources,
) -> TooltipCard {
    let mut card = TooltipCard::new();
    // 제목은 패밀리어(몹) 이름이다. 스킬 이름은 다음 줄에 붙인다.
    title(
        &mut card,
        mob_name(linker, familiar.mob_id),
        &format!("패밀리어 {}", familiar.id),
    );
    portrait(&mut card, sources.cover.clone(), 150, 150);
    if let Some(name) = entry_name(linker.get(StringTable::FamiliarSkill, familiar.skill_id)) {
        line(&mut card, name);
    }
    // 원본 `FamiliarTooltipRender`의 등급별 보석 색 — 2/5 에픽, 3/6 유니크, 4/7 전설.
    if let Some((label, color)) = match sources.tier {
        0 => None,
        1 => Some(("[레어]", ORANGE_BRIGHT)),
        2 | 5 => Some(("[에픽]", ORANGE_BRIGHT)),
        3 | 6 => Some(("[유니크]", ORANGE_BRIGHT)),
        4 | 7 => Some(("[전설]", ORANGE_BRIGHT)),
        _ => None,
    } {
        colored(&mut card, label, color);
    }
    muted(&mut card, format!("패밀리어 {}", familiar.id));
    card
}

// ---------------------------------------------------------------------------
// 데미지 스킨
// ---------------------------------------------------------------------------

/// 데미지 스킨 카드에 밖에서 채우는 것들.
#[derive(Debug, Clone, Copy)]
pub struct DamageSkinSources {
    /// 표본 숫자(원본 `DamageSkinNumber`).
    pub number: i64,
    /// 단위를 한 줄에 붙이는가(원본 `DisplayUnitOnSingleLine`).
    pub display_unit_on_single_line: bool,
    /// MSEA 표기를 고정하는가(원본 `AlwaysUseMseaFormat`).
    pub always_use_msea: bool,
}

impl Default for DamageSkinSources {
    fn default() -> Self {
        Self {
            number: 12_345_678,
            display_unit_on_single_line: false,
            always_use_msea: false,
        }
    }
}

/// 데미지 스킨 카드 — 원본 `DamageSkinTooltipRenderer`.
///
/// 원본은 숫자 그림을 이어 붙여 표본을 그린다. 카드는 **어떤 숫자 문자열로 그리는지**를 보여
/// 준다(`GetCustomSample`의 `numberStr` 분기와 같다) — 그림이 없어도 표기가 맞는지 검증된다.
#[must_use]
pub fn damageskin_card(skin: &DamageSkin) -> TooltipCard {
    damageskin_card_with(skin, &DamageSkinSources::default())
}

/// 표본 숫자를 지정한 데미지 스킨 카드.
#[must_use]
pub fn damageskin_card_with(skin: &DamageSkin, sources: &DamageSkinSources) -> TooltipCard {
    let mut card = TooltipCard::new();
    card.width = WIDE_CARD_WIDTH;
    title(&mut card, format!("데미지 스킨 {}", skin.id), "데미지 스킨");
    if let Some(desc) = &skin.desc
        && !desc.is_empty()
    {
        for text in desc.lines() {
            muted(&mut card, text);
        }
    }

    // 원본 `GetCustomSample`의 `numberStr` 선택.
    let number = sources.number;
    let plain = number.to_string();
    let selected = if sources.display_unit_on_single_line {
        plain.clone()
    } else {
        match skin.custom_type.as_deref() {
            Some("hangul") => to_cjk_number_expr(number, true),
            Some("hangulUnit") => to_cjk_number_expr(number, false),
            Some("glUnit") => to_thousands_number_expr(number, sources.always_use_msea),
            Some("glUnit2") => to_thousands_number_expr(number, true),
            _ => {
                if skin.mini_unit.images > 0 {
                    to_cjk_number_expr(number, false)
                } else {
                    plain.clone()
                }
            }
        }
    };
    line(&mut card, format!("[표본] {selected}"));
    if selected != plain {
        muted(&mut card, format!("숫자 그대로: {plain}"));
    }
    if let Some(custom) = &skin.custom_type {
        muted(&mut card, format!("표기: {custom}"));
    }

    divider(&mut card);
    line(
        &mut card,
        format!(
            "일반 {}개 · 크리 {}개",
            skin.mini_digit.images, skin.mini_critical_digit.images
        ),
    );
    line(
        &mut card,
        format!(
            "단위 {}개 · 크리 단위 {}개",
            skin.mini_unit.images, skin.mini_critical_unit.images
        ),
    );
    if skin.extract_item_id != 0 {
        muted(&mut card, format!("추출 아이템 {}", skin.extract_item_id));
    }
    card
}

// ---------------------------------------------------------------------------
// 캐시 패키지
// ---------------------------------------------------------------------------

/// 캐시 패키지 카드에 밖에서 채우는 것들.
#[derive(Debug, Default)]
pub struct CashPackageSources {
    /// 구성품(`CharaSimLoader.LoadedCommoditiesBySN`).
    pub commodities: Vec<Commodity>,
    /// 패키지 자신의 판매 정보(`LoadedCommoditiesByItemId`).
    pub package_commodity: Option<Commodity>,
    /// 아이콘 표(`item:<id>`).
    pub icons: Option<Box<dyn CashPackageIcons>>,
}

impl std::fmt::Debug for dyn CashPackageIcons {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CashPackageIcons")
    }
}

/// 구성품 아이콘을 주는 쪽(앱·테스트).
pub trait CashPackageIcons {
    /// 아이템 ID의 아이콘.
    fn icon(&self, item_id: i32) -> Option<IconImage>;
}

/// 캐시 패키지 카드 — 원본 `CashPackageTooltipRender`.
#[must_use]
pub fn cashpackage_card(package: &CashPackage, linker: &StringLinker) -> TooltipCard {
    cashpackage_card_with(package, linker, &CashPackageSources::default())
}

/// 구성품을 붙인 캐시 패키지 카드.
#[must_use]
pub fn cashpackage_card_with(
    package: &CashPackage,
    linker: &StringLinker,
    sources: &CashPackageSources,
) -> TooltipCard {
    let mut card = TooltipCard::new();
    card.width = WIDE_CARD_WIDTH;
    let name = package
        .name
        .clone()
        .filter(|name| !name.is_empty())
        .or_else(|| entry_name(linker.item(package.item_id)))
        .unwrap_or_else(|| "(null)".to_owned());
    title(&mut card, format!("[캐시 패키지] {name}"), "(null)");

    // 판매기간·구매 제한(원본 `topAttrList`, 빨강).
    if let Some(package_commodity) = &sources.package_commodity {
        if package_commodity.term_start > 0 || package_commodity.term_end.is_some() {
            colored(&mut card, format_sale_term(package_commodity), RED);
        }
        if package_commodity.limit_max > 0 {
            let limit = match package_commodity.limit_max {
                1 => "메이플 ID".to_owned(),
                2 => "월드".to_owned(),
                3 => "넥슨 ID".to_owned(),
                other => other.to_string(),
            };
            colored(&mut card, format!("< {limit} 당 구매 제한 >"), RED);
        } else if package_commodity.limit > 0 && package_commodity.limit != 2 {
            let limit = match package_commodity.limit {
                3 => "넥슨 ID".to_owned(),
                4 => "캐릭터".to_owned(),
                other => other.to_string(),
            };
            colored(&mut card, format!("< {limit} 한정판매 >"), RED);
        }
    }

    // 설명 + 넥슨캐시 안내(원본 `desc` 뒤에 덧붙인다).
    let mut desc = package.desc.clone().unwrap_or_default();
    if !desc.is_empty() {
        desc.push('\n');
    }
    // 원본 `onlyCashTrade`는 **패키지 구성품** 중 `Bonus == 2`를 볼 때만 참이 된다(전체 상품 표를
    // 훑지 않는다).
    let only_cash_trade = package.sn.iter().any(|sn| {
        sources
            .commodities
            .iter()
            .any(|item| item.sn == *sn && item.bonus == 2)
    });
    if package.only_cash == 0 {
        let bonus = if only_cash_trade {
            "(보너스 아이템 포함)"
        } else {
            "(보너스 아이템 제외)"
        };
        desc.push_str(&format!(
            "넥슨캐시로 구매하면 사용 전 1회에 한해 타인과 교환 할 수 있습니다. {bonus}"
        ));
    } else {
        desc.push_str("넥슨캐시로만 구매할 수 있습니다.");
        if only_cash_trade {
            desc.push_str("\n넥슨캐시로 구매하면 사용 전 1회에 한해 타인과 교환 할 수 있습니다. (보너스 아이템 포함)");
        }
    }
    {
        let names = LinkerNames(linker);
        let empty = crate::chara::tooltip::NoImages;
        let inline = parse_inline_with(&desc, TEXT_COLOR, &names, Default::default());
        crate::chara::tooltip::push_inline(&mut card, &inline, &empty);
    }

    divider(&mut card);

    // 구성품(원본은 최대 3열로 그리고, 가격·할인·보너스·기간을 붙인다).
    let mut total_price = 0_i64;
    let mut total_original = 0_i64;
    for sn in &package.sn {
        let Some(commodity) = sources
            .commodities
            .iter()
            .find(|commodity| commodity.sn == *sn)
        else {
            muted(&mut card, format!("SN {sn}"));
            continue;
        };
        let name = item_name(linker, commodity.item_id);
        let mut spans: Vec<TooltipSpan> = Vec::new();
        if let Some(icon) = sources
            .icons
            .as_deref()
            .and_then(|icons| icons.icon(commodity.item_id))
        {
            spans.push(TooltipSpan::Image {
                image: icon,
                width: 32,
                height: 32,
            });
        }
        let mut info = format!(" {name}");
        if commodity.count > 1 {
            info.push_str(&format!(" {}개", commodity.count));
        }
        if commodity.bonus == 0 {
            if commodity.original_price > 0 && commodity.price < commodity.original_price {
                info.push_str(&format!(
                    "  {}캐시  {}캐시",
                    commodity.original_price, commodity.price
                ));
                total_original += i64::from(commodity.original_price);
            } else {
                info.push_str(&format!("  {}캐시", commodity.price));
                total_original += i64::from(commodity.price);
            }
            total_price += i64::from(commodity.price);
        } else {
            let price = if commodity.original_price > 0 {
                commodity.original_price
            } else {
                commodity.price
            };
            info.push_str(&format!("  {price}캐시"));
            total_original += i64::from(price);
        }
        if commodity.period > 0 {
            info.push_str(&format!("  {}일동안 사용 가능", commodity.period));
        }
        let color = if commodity.bonus == 0 {
            TEXT_COLOR
        } else {
            RED
        };
        spans.push(TooltipSpan::text(info, color));
        card.blocks.push(CardBlock::InlineLine { spans });
    }

    // 할인율(원본 `DrawDiscountNum`).
    if total_original > 0 && total_price != total_original {
        // 원본은 `(int)(100 - 100.0 * totalPrice / totalOriginalPrice)` — 소수부를 버린다.
        let percent = (100.0 - 100.0 * total_price as f64 / total_original as f64) as i64;
        colored(&mut card, format!("-{percent}%"), ORANGE_BRIGHT);
    }

    divider(&mut card);
    if total_price == total_original {
        line(&mut card, format!("합계 {}캐시", total_price));
    } else {
        let mut spans = vec![
            TooltipSpan::text(format!("합계 {total_original}캐시 "), TEXT_COLOR),
            TooltipSpan::text(format!("{total_price}캐시"), TEXT_COLOR),
        ];
        spans.push(TooltipSpan::text(" ← 할인 적용", ORANGE_BRIGHT));
        card.blocks.push(CardBlock::InlineLine { spans });
    }
    if package.sn.is_empty() {
        muted(&mut card, "구성품 없음");
    }
    card
}

/// 원본 판매기간 문구(`termStart`·`termEnd`).
///
/// 원본은 `"< 판매기간 :"`으로 시작해 조각을 이어 붙이고 마지막에 `" >"`를 붙인다(그래서
/// `: 2026년` 사이에는 공백이 하나다). `termEnd`에 `/`가 없으면 원본 `Convert.ToInt32`가
/// 예외를 던지는데, 라이브러리는 그 경우 종료일 없이 둔다.
fn format_sale_term(commodity: &Commodity) -> String {
    let mut term = String::from("< 판매기간 :");
    if commodity.term_start > 0 {
        let start = commodity.term_start;
        term.push_str(&format!(
            " {}년 {}월 {}일",
            start / 1_000_000,
            (start / 10_000) % 100,
            (start / 100) % 100
        ));
    }
    if commodity.term_start > 0 && commodity.term_end.is_some() {
        term.push_str("\n~");
    } else {
        term.push_str(" ~");
    }
    if let Some(end) = &commodity.term_end
        && let Some((date, time)) = end.split_once('/')
        && let (Ok(date), Ok(time)) = (date.parse::<i64>(), time.parse::<i64>())
    {
        term.push_str(&format!(
            " {}년 {}월 {}일 {}시 {}분 {}초",
            date / 10_000,
            (date / 100) % 100,
            date % 100,
            time / 10_000,
            (time / 100) % 100,
            time % 100
        ));
    }
    term.push_str(" >");
    term
}

// ---------------------------------------------------------------------------
// 레시피
// ---------------------------------------------------------------------------

/// 레시피 카드 — 원본 `RecipeTooltipRender.RenderRecipe`.
#[must_use]
pub fn recipe_card(recipe: &Recipe, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    card.width = 290;
    let mut title_text = "제작아이템".to_owned();
    if recipe.recipe_id != 0 && !recipe.target_items.is_empty() {
        let main = recipe.main_target_item_id();
        if main != 0 {
            title_text.push_str(&format!(" - {}", item_name(linker, main)));
        }
    }
    centered(&mut card, title_text, crate::chara::tooltip::GREEN);

    section(&mut card, "제작결과");
    for item in &recipe.target_items {
        card.blocks.push(CardBlock::Row {
            left: vec![(
                format!("{} x {}", item_name(linker, item.item_id), item.count),
                TEXT_COLOR,
            )],
            right: vec![(format!("{}%", item.prob_weight), TEXT_COLOR)],
        });
    }
    card.blocks.push(CardBlock::Spacer { height: 4 });
    section(&mut card, "제작재료");
    for item in &recipe.recipe_items {
        line(
            &mut card,
            format!("{} x {}", item_name(linker, item.item_id), item.count),
        );
    }
    card
}

// ---------------------------------------------------------------------------
// 리액터·모프·도움말
// ---------------------------------------------------------------------------

/// 리액터 카드 — 원본 `ReactorTooltipRenderer.Render`.
#[must_use]
pub fn reactor_card(reactor: &Reactor) -> TooltipCard {
    reactor_card_with(reactor, None)
}

/// 썸네일을 붙인 리액터 카드.
#[must_use]
pub fn reactor_card_with(reactor: &Reactor, thumbnail: Option<IconImage>) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = reactor
        .name
        .clone()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "(null)".to_owned());
    portrait(&mut card, thumbnail, 200, 150);
    title(&mut card, format!("이름: {name}"), "(null)");
    line(&mut card, format!("클립: {}개", reactor.clip_count));
    if let Some(action) = reactor.action.as_ref().filter(|action| !action.is_empty()) {
        line(&mut card, format!("액션: {action}"));
    }
    card
}

/// 모프 카드 — 원본 `MorphTooltipRenderer.Render`(그림 한 장에 ID).
#[must_use]
pub fn morph_card(morph: &Morph) -> TooltipCard {
    morph_card_with(morph, None)
}

/// 기본 그림을 붙인 모프 카드.
#[must_use]
pub fn morph_card_with(morph: &Morph, image: Option<IconImage>) -> TooltipCard {
    let mut card = TooltipCard::new();
    portrait(&mut card, image, 260, 260);
    muted(&mut card, format!("모프 {:04}", morph.id));
    // 원본은 그림만 그린다. 그림이 없는 데이터에서 빈 카드가 되지 않도록 크기만 남긴다.
    if let Some((width, height)) = morph.default_size {
        muted(&mut card, format!("{width}×{height}"));
    }
    card
}

/// 도움말 카드 — 원본 `HelpTooltipRender.RenderHelp`.
///
/// 원본 폭은 `FlexibleWidth`이면 제목·설명 폭(최대 270)이고 아니면 270이다. 설명은
/// `GearGraphics.DrawString`(마크업 파서)으로 그리므로 `\\n` 이스케이프·색 태그가 풀린다.
#[must_use]
pub fn help_card(pair: &crate::chara::TooltipHelp) -> TooltipCard {
    let mut card = TooltipCard::new();
    card.width = 270;
    if !pair.title.is_empty() {
        centered(&mut card, pair.title.clone(), TEXT_COLOR);
    }
    if !pair.desc.is_empty() {
        // 원본은 `string.Format(desc, 0)` — `{0}`이 0으로 바뀐다.
        let desc = pair.desc.replace("{0}", "0");
        push_markup_text(&mut card, &desc, TEXT_COLOR);
    }
    card
}

/// 마크업 문자열을 카드 줄로 붙인다(그림 표 없이 — 글자와 색만).
fn push_markup_text(card: &mut TooltipCard, text: &str, default_color: crate::tooltip::Color) {
    let inline = parse_inline_with(
        text,
        default_color,
        &crate::text::markup::NoNames,
        Default::default(),
    );
    crate::chara::tooltip::push_inline(card, &inline, &crate::chara::tooltip::NoImages);
}

// ---------------------------------------------------------------------------
// 월드 아카이브
// ---------------------------------------------------------------------------

/// 월드 아카이브 카드의 문구(원본 `WorldArchiveTooltipRender`의 세 속성).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldArchiveLines {
    /// `WorldArchiveMessage`(월드 아카이브 설명).
    pub world_archive: Option<String>,
    /// `MonsterBookMessage`(몬스터북 설명).
    pub monster_book: Option<String>,
    /// `NpcQuoteMessage`(NPC 대사 묶음).
    pub npc_quote: Option<String>,
}

impl WorldArchiveLines {
    /// 세 문구가 모두 비었는가(원본은 그러면 `null`을 돌려준다).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.world_archive.as_ref().is_none_or(String::is_empty)
            && self.monster_book.as_ref().is_none_or(String::is_empty)
            && self.npc_quote.as_ref().is_none_or(String::is_empty)
    }
}

/// 월드 아카이브 카드 — 원본 `WorldArchiveTooltipRender.RenderBase`.
#[must_use]
pub fn world_archive_card(lines: &WorldArchiveLines) -> TooltipCard {
    let mut card = TooltipCard::new();
    card.width = WIDE_CARD_WIDTH;
    title(&mut card, "World Archive", "World Archive");

    // 원본은 월드 아카이브 문구가 없고 NPC 대사만 있으면 `(정보 없음)`을 쓴다.
    let mut desc = lines.world_archive.clone().filter(|text| !text.is_empty());
    if desc.is_none()
        && lines
            .npc_quote
            .as_ref()
            .is_some_and(|text| !text.is_empty())
    {
        desc = Some("(정보 없음)".to_owned());
    }
    let drew_desc = desc.is_some();
    if let Some(desc) = desc {
        for text in split_world_archive_lines(&desc) {
            push_world_archive_line(&mut card, &text);
        }
    }
    // 원본은 앞선 문구를 그렸을 때만(`drawLines`) `[몬스터북]`·`NPC 대사` 앞에 구분선을 넣는다.
    let mut drew_lines = drew_desc;
    if let Some(book) = lines.monster_book.as_ref().filter(|text| !text.is_empty()) {
        if drew_lines {
            divider(&mut card);
        }
        colored(&mut card, "[몬스터북]", ORANGE);
        for text in split_world_archive_lines(book) {
            line(&mut card, text);
        }
        drew_lines = true;
    }
    if let Some(quote) = lines.npc_quote.as_ref().filter(|text| !text.is_empty()) {
        if drew_lines {
            divider(&mut card);
        }
        colored(&mut card, "NPC 대사", crate::chara::tooltip::GREEN);
        for text in split_world_archive_lines(quote) {
            if text.trim().is_empty() {
                continue;
            }
            line(&mut card, format!(" - {text}"));
        }
    }
    card
}

/// 월드 아카이브 문구 한 줄 — 원본은 `#e`를 짙게, `#n`을 닫기, `#s#…#s#`를 취소선으로 바꿔
/// `DrawString`에 넘긴다. 카드는 글자가 하나라 굵기·취소선은 버리고 글자와 색만 남긴다.
fn push_world_archive_line(card: &mut TooltipCard, text: &str) {
    let markup = strikethrough_to_font_tag(&text.replace("#e", "#$^e").replace("#n", "#$$"));
    let inline = parse_inline_with(
        &markup,
        TEXT_COLOR,
        &crate::text::markup::NoNames,
        crate::text::markup::ColorScheme::WorldArchive,
    );
    crate::chara::tooltip::push_inline(card, &inline, &crate::chara::tooltip::NoImages);
}

/// 원본 `Regex.Replace(text, "#s#(.+?)#s#", "#$^s$1#$$")` — 가장 가까운 짝을 잡는다.
fn strikethrough_to_font_tag(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("#s#") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 3..];
        let Some(end) = after.find("#s#") else {
            out.push_str(&rest[start..]);
            return out;
        };
        out.push_str("#$^s");
        out.push_str(&after[..end]);
        out.push_str("#$$");
        rest = &after[end + 3..];
    }
    out.push_str(rest);
    out
}

/// 원본 `SplitLine` — 여러 줄바꿈 표기를 모두 나눈다.
///
/// 원본은 `string.Split(new[]{"\r\n", "\\r\\n", "\\r", "\\n", "\r", "\n"})`로 한 번에
/// 나뉘므로 CRLF도 **두 줄이 아니라 한 번** 나뉜다(`\r`→`\n`, `\n`의 이중 치환이 아니다).
fn split_world_archive_lines(text: &str) -> Vec<String> {
    const SEPARATORS: [&str; 6] = ["\r\n", "\\r\\n", "\\r", "\\n", "\r", "\n"];
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        match SEPARATORS.iter().find(|sep| rest.starts_with(**sep)) {
            Some(separator) => {
                lines.push(std::mem::take(&mut current));
                rest = &rest[separator.len()..];
            }
            None => {
                let ch = rest.chars().next().unwrap_or_default();
                current.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
        }
    }
    lines.push(current);
    lines
}

// ---------------------------------------------------------------------------
// 전용 장비(원본 `GearTooltipRender2`의 `DrawExclusiveEquip`)
// ---------------------------------------------------------------------------

/// 전용 장비 카드(원본 툴팁의 "함께 착용" 안내).
#[must_use]
pub fn exclusive_equip_card(equip: &ExclusiveEquip, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    title(
        &mut card,
        equip.info.clone().unwrap_or_default(),
        "전용 장비",
    );
    if let Some(msg) = &equip.msg
        && !msg.is_empty()
    {
        muted(&mut card, msg);
    }
    for id in &equip.items {
        line(&mut card, item_name(linker, *id));
    }
    card
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{
        AchievementSources, CashPackageSources, DamageSkinSources, FamiliarSources, MapSources,
        QuestNames, QuestSources, QuestState, WorldArchiveLines, achievement_card_with,
        cashpackage_card_with, damageskin_card_with, familiar_card, familiar_card_with, help_card,
        map_card_with, morph_card, quest_card_with, reactor_card, recipe_card, world_archive_card,
    };
    use crate::chara::TooltipHelp;
    use crate::chara::achievement::Achievement;
    use crate::chara::cashpackage::{CashPackage, Commodity};
    use crate::chara::damageskin::DamageSkin;
    use crate::chara::familiar::Familiar;
    use crate::chara::map::Map;
    use crate::chara::morph::Morph;
    use crate::chara::quest::Quest;
    use crate::chara::reactor::Reactor;
    use crate::chara::recipe::Recipe;
    use crate::text::markup::NameResolver;
    use std::collections::BTreeMap;

    use crate::string_linker::{SourceArea, StringLinker, StringResult, StringTable};

    fn linker() -> StringLinker {
        let mut linker = StringLinker::new();
        let mut eqp = WzNode::directory("Eqp.img");
        let mut group = WzNode::directory("Eqp");
        let mut cap = WzNode::directory("Cap");
        let mut entry = WzNode::directory("1002000");
        entry.push(WzNode::string("name", "빨간 모자"));
        cap.push(entry);
        group.push(cap);
        eqp.push(group);
        linker.load_image(SourceArea::String, "Eqp.img", &eqp, false);

        let mut item = WzNode::directory("Consume.img");
        let mut potion = WzNode::directory("2000000");
        potion.push(WzNode::string("name", "빨간 포션"));
        item.push(potion);
        let mut etc = WzNode::directory("4000000");
        etc.push(WzNode::string("name", "달팽이의 껍질"));
        item.push(etc);
        linker.load_image(SourceArea::String, "Consume.img", &item, false);
        let mut map_extra = BTreeMap::new();
        map_extra.insert("streetName".to_owned(), "빅토리아 아일랜드".to_owned());
        map_extra.insert("mapName".to_owned(), "헤네시스".to_owned());
        linker.insert(
            StringTable::Mob,
            100_100,
            StringResult {
                name: "달팽이".to_owned(),
                ..StringResult::default()
            },
        );
        linker.insert(
            StringTable::Map,
            100_000_000,
            StringResult {
                name: "헤네시스".to_owned(),
                extra: map_extra,
                ..StringResult::default()
            },
        );
        linker
    }

    fn quest() -> Quest {
        let mut node = WzNode::directory("1234.img");
        let mut info = WzNode::directory("QuestInfo");
        info.push(WzNode::string("name", "첫 퀘스트"));
        info.push(WzNode::string("summary", "요약 문장"));
        info.push(WzNode::string("demandSummary", "\"달팽이\"를 5마리 처치"));
        // 설명 0/1/2는 `QuestInfo`의 직계 자식이다(원본 `Quest.CreateFromNode`).
        info.push(WzNode::string(
            "0",
            "#p9000000#에게 가서 #t2000000#을 받아라.\\n#o100100# 처치",
        ));
        info.push(WzNode::string("1", "#a12341# 마리를 잡았다."));
        node.push(info);
        let mut check = WzNode::directory("Check");
        let mut zero = WzNode::directory("0");
        zero.push(WzNode::int("lvmin", 10));
        check.push(zero);
        let mut one = WzNode::directory("1");
        let mut mob = WzNode::directory("mob");
        let mut mob0 = WzNode::directory("0");
        mob0.push(WzNode::int("id", 100_100));
        mob0.push(WzNode::int("count", 5));
        mob.push(mob0);
        one.push(mob);
        one.push(WzNode::int("npc", 9_000_000));
        check.push(one);
        node.push(check);
        Quest::from_node(&node).expect("quest")
    }

    fn quest_linker() -> StringLinker {
        let mut linker = linker();
        linker.insert(
            StringTable::Npc,
            9_000_000,
            StringResult {
                name: "로저".to_owned(),
                ..StringResult::default()
            },
        );
        linker.insert(
            StringTable::Quest,
            1234,
            StringResult {
                name: "첫 퀘스트".to_owned(),
                ..StringResult::default()
            },
        );
        linker
    }

    #[test]
    fn quest_card_follows_state_and_strips_tags() {
        let linker = quest_linker();
        let quest = quest();
        // 진행 중: 요약·요구·완료 NPC·진행도, 설명 태그(#p/#t/#o)를 푼다.
        let card = quest_card_with(
            &quest,
            &linker,
            &QuestSources {
                state: QuestState::InProgress,
                ..QuestSources::default()
            },
        );
        let plain = card.plain_text();
        assert!(plain.contains("첫 퀘스트"), "{plain}");
        assert!(plain.contains("권장 레벨 : 10 ~ 14"), "{plain}");
        assert!(plain.contains("요약 문장"), "{plain}");
        assert!(plain.contains("\"달팽이\"를 5마리 처치"), "{plain}");
        assert!(plain.contains("> 로저에게 가자"), "{plain}");
        assert!(plain.contains("0 / 5 마리를 잡았다."), "{plain}");
        assert!(plain.contains("상태: 진행 중"), "{plain}");

        // 시작 가능: 설명 0의 `#p`·`#t`·`#o` 태그를 이름으로 푼다.
        let available = quest_card_with(&quest, &linker, &QuestSources::default()).plain_text();
        assert!(
            available.contains("로저에게 가서 빨간 포션을 받아라."),
            "{available}"
        );
        assert!(available.contains("달팽이 처치"), "{available}");
        assert!(!available.contains("#p"), "태그가 남았다: {available}");
        assert!(available.contains("상태: 시작 가능"), "{available}");
    }

    #[test]
    fn quest_card_does_not_print_reversed_level_range() {
        let mut node = WzNode::directory("2.img");
        let mut check = WzNode::directory("Check");
        let mut zero = WzNode::directory("0");
        zero.push(WzNode::int("lvmin", 10));
        check.push(zero);
        node.push(check);
        let quest = Quest::from_node(&node).expect("quest");
        let plain = quest_card_with(&quest, &linker(), &QuestSources::default()).plain_text();
        assert!(
            plain.contains("[레벨") || plain.contains("권장 레벨 : 10 ~ 14"),
            "{plain}"
        );
        assert!(!plain.contains("~ 0]"), "{plain}");
    }

    #[test]
    fn achievement_card_lists_missions_and_rewards() {
        let mut node = WzNode::directory("1.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("score", 10));
        let mut ui = WzNode::directory("uiType");
        ui.push(WzNode::string("uiForm", "all"));
        info.push(ui);
        node.push(info);
        let mut mission = WzNode::directory("mission");
        let mut first = WzNode::directory("0");
        first.push(WzNode::string("name", "미션 하나"));
        mission.push(first);
        node.push(mission);
        let achievement = Achievement::from_node(&node).expect("achievement");
        let card = achievement_card_with(&achievement, &linker(), &AchievementSources::default());
        let plain = card.plain_text();
        assert!(plain.contains("[10점]"), "{plain}");
        assert!(plain.contains("미션 하나"), "{plain}");
    }

    #[test]
    fn map_card_shows_street_name_and_mobs() {
        let mut node = WzNode::directory("100000000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("barrier", 20));
        info.push(WzNode::string("bgm", "Bgm00/GoPicnic"));
        node.push(info);
        let mut life = WzNode::directory("life");
        let mut mob = WzNode::directory("0");
        mob.push(WzNode::string("type", "m"));
        mob.push(WzNode::int("id", 100_100));
        life.push(mob);
        node.push(life);
        let map = Map::from_node(&node).expect("map");
        let mut sources = MapSources::default();
        sources.mob_levels.insert(100_100, 3);
        let plain = map_card_with(&map, &linker(), &sources).plain_text();
        assert!(plain.contains("[스타포스] 20"), "{plain}");
        assert!(plain.contains("Bgm00/GoPicnic"), "{plain}");
        assert!(plain.contains("달팽이(Lv.3)"), "{plain}");
        assert!(plain.contains("ID:100000000"), "{plain}");
    }

    #[test]
    fn damageskin_card_uses_the_display_format() {
        let skin = DamageSkin::from_node(&WzNode::directory("7")).expect("skin");
        let card = damageskin_card_with(
            &skin,
            &DamageSkinSources {
                number: 12_345,
                ..DamageSkinSources::default()
            },
        );
        let plain = card.plain_text();
        assert!(plain.contains("데미지 스킨 7"), "{plain}");
        assert!(plain.contains("12345"), "{plain}");
    }

    #[test]
    fn cashpackage_card_lists_items_and_total() {
        let mut node = WzNode::directory("9999");
        node.push(WzNode::string("name", "스타터 패키지"));
        let mut sn = WzNode::directory("SN");
        sn.push(WzNode::int("0", 100));
        sn.push(WzNode::int("1", 101));
        node.push(sn);
        let package = CashPackage::from_node(&node, Some(&node)).expect("package");
        let mut commodities = Vec::new();
        for (sn, item_id, price) in [(100, 2_000_000, 500), (101, 4_000_000, 300)] {
            commodities.push(Commodity {
                sn,
                item_id,
                count: 1,
                price,
                ..Commodity::default()
            });
        }
        let plain = cashpackage_card_with(
            &package,
            &linker(),
            &CashPackageSources {
                commodities,
                ..CashPackageSources::default()
            },
        )
        .plain_text();
        assert!(plain.contains("스타터 패키지"), "{plain}");
        assert!(plain.contains("빨간 포션"), "{plain}");
        assert!(plain.contains("달팽이의 껍질"), "{plain}");
        assert!(plain.contains("800캐시"), "{plain}");
    }

    #[test]
    fn recipe_card_lists_results_and_materials() {
        let mut node = WzNode::directory("92000000");
        let mut target = WzNode::directory("target");
        let mut zero = WzNode::directory("0");
        zero.push(WzNode::int("item", 2_000_000));
        zero.push(WzNode::int("count", 1));
        zero.push(WzNode::int("probWeight", 100));
        target.push(zero);
        node.push(target);
        let mut recipe = WzNode::directory("recipe");
        let mut material = WzNode::directory("0");
        material.push(WzNode::int("item", 4_000_000));
        material.push(WzNode::int("count", 10));
        recipe.push(material);
        node.push(recipe);
        let recipe = Recipe::from_node(&node).expect("recipe");
        let plain = recipe_card(&recipe, &linker()).plain_text();
        assert!(plain.contains("제작아이템 - 빨간 포션"), "{plain}");
        assert!(plain.contains("제작재료"), "{plain}");
        assert!(plain.contains("달팽이의 껍질 x 10"), "{plain}");
        assert!(plain.contains("100%"), "{plain}");
    }

    #[test]
    fn reactor_and_morph_cards_keep_ids() {
        let reactor = Reactor::from_node(&WzNode::directory("1000.img")).expect("reactor");
        let plain = reactor_card(&reactor).plain_text();
        assert!(plain.contains("이름: (null)"), "{plain}");
        assert!(plain.contains("클립: 0개"), "{plain}");
        let morph = Morph::from_node(&WzNode::directory("0001.img")).expect("morph");
        assert!(morph_card(&morph).plain_text().contains("모프 0001"));
    }

    #[test]
    fn familiar_card_titles_with_the_mob() {
        let mut node = WzNode::directory("1000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("MobID", 100_100));
        node.push(info);
        let familiar = Familiar::from_node(&node).expect("familiar");
        let plain = familiar_card(&familiar, &linker()).plain_text();
        assert!(plain.starts_with("달팽이"), "{plain}");
    }

    #[test]
    fn help_card_centers_the_title_and_replaces_the_argument() {
        let plain = help_card(&TooltipHelp::new("제목", "값은 {0}입니다")).plain_text();
        assert!(plain.contains("제목"), "{plain}");
        assert!(plain.contains("값은 0입니다"), "{plain}");
    }

    #[test]
    fn world_archive_card_splits_every_newline_form() {
        let card = world_archive_card(&WorldArchiveLines {
            world_archive: Some("첫줄\\n둘째".to_owned()),
            monster_book: Some("설명".to_owned()),
            npc_quote: Some("대사1\n대사2".to_owned()),
        });
        let plain = card.plain_text();
        assert!(plain.contains("첫줄"), "{plain}");
        assert!(plain.contains("둘째"), "{plain}");
        assert!(plain.contains("[몬스터북]"), "{plain}");
        assert!(plain.contains(" - 대사1"), "{plain}");
        assert!(plain.contains(" - 대사2"), "{plain}");
    }

    /// 원본은 월드 아카이브 문구가 없고 NPC 대사만 있으면 `(정보 없음)`을 쓴다.
    #[test]
    fn world_archive_with_only_npc_quote_says_no_information() {
        let card = world_archive_card(&WorldArchiveLines {
            npc_quote: Some("대사".to_owned()),
            ..WorldArchiveLines::default()
        });
        assert!(card.plain_text().contains("(정보 없음)"));
    }

    #[test]
    fn world_archive_keeps_crlf_one_break_and_parses_markup() {
        // 원본 `SplitLine`은 CRLF를 **한 번** 나뉜다(\r→\n 다음 \n 중복 치환이 아니다).
        let card = world_archive_card(&WorldArchiveLines {
            world_archive: Some("a\r\nb".to_owned()),
            monster_book: Some("설명".to_owned()),
            ..WorldArchiveLines::default()
        });
        let plain = card.plain_text();
        assert!(plain.contains("a\nb"), "{plain:?}");
        assert!(!plain.contains("a\n\nb"), "빈 줄이 끼었다: {plain:?}");

        // `#e`·`#n`·`#s#…#s#`·`#c`는 원본 표에 따라 해석되고 태그가 남지 않는다.
        let card = world_archive_card(&WorldArchiveLines {
            world_archive: Some("#e굵게#n 보통 #s#취소#s# #c회색#".to_owned()),
            ..WorldArchiveLines::default()
        });
        let plain = card.plain_text();
        assert_eq!(plain, "World Archive\n굵게 보통 취소 회색", "{plain:?}");
    }

    #[test]
    fn help_card_splits_escaped_newlines_and_markup() {
        // 원본 `HelpTooltipRender`는 `GearGraphics.DrawString`(마크업 파서)을 쓴다.
        let card = help_card(&TooltipHelp::new("제목", "줄1\\n#c강조# {0}"));
        let plain = card.plain_text();
        assert_eq!(plain, "제목\n줄1\n강조 0", "{plain:?}");
    }

    #[test]
    fn achievement_card_omits_divider_without_rewards_and_rejects_bad_dates() {
        let mut node = WzNode::directory("3.img");
        let mut info = WzNode::directory("info");
        let mut period = WzNode::directory("period");
        // 25시 59분 59초 — `DateTime.TryParseExact`가 거부하는 값이다.
        period.push(WzNode::string("start", "20261201255959"));
        period.push(WzNode::string("end", "20261231235959"));
        info.push(period);
        node.push(info);
        let achievement = Achievement::from_node(&node).expect("achievement");
        let plain = achievement_card_with(&achievement, &linker(), &AchievementSources::default())
            .plain_text();
        assert!(!plain.contains("년"), "잘못된 날짜를 그렸다: {plain}");
        assert!(
            !plain.ends_with("---"),
            "보상이 없는데 구분선이 있다: {plain}"
        );
    }

    #[test]
    fn familiar_tier_labels_follow_the_original_switch() {
        let mut node = WzNode::directory("1000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("MobID", 100_100));
        node.push(info);
        let familiar = Familiar::from_node(&node).expect("familiar");
        let label = |tier| {
            familiar_card_with(&familiar, &linker(), &FamiliarSources { cover: None, tier })
                .plain_text()
        };
        assert!(!label(0).contains('['), "등급 0은 보석이 없다");
        assert!(label(2).contains("[에픽]"));
        assert!(label(3).contains("[유니크]"));
        assert!(label(4).contains("[전설]"));
        assert!(label(5).contains("[에픽]"), "5는 에픽이다(원본 switch)");
        assert!(label(6).contains("[유니크]"), "6은 유니크다(원본 switch)");
        assert!(label(7).contains("[전설]"), "7은 전설이다(원본 switch)");
    }

    #[test]
    fn quest_card_survives_extreme_numbers() {
        // B2c — `lvmin = i32::MAX`에서 권장 레벨 덧셈이 넘치면 안 된다.
        let mut node = WzNode::directory("4.img");
        let mut check = WzNode::directory("Check");
        let mut zero = WzNode::directory("0");
        zero.push(WzNode::int("lvmin", i32::MAX));
        check.push(zero);
        node.push(check);
        let quest = Quest::from_node(&node).expect("quest");
        let plain = quest_card_with(&quest, &linker(), &QuestSources::default()).plain_text();
        assert!(
            plain.contains(&format!("권장 레벨 : {} ~ {}", i32::MAX, i32::MAX)),
            "{plain}"
        );

        // B2a — 완료 보상의 `prob = i32::MIN`이 `abs()`로 넘치면 안 된다.
        let mut node = WzNode::directory("5.img");
        let mut act = WzNode::directory("Act");
        let mut act1 = WzNode::directory("1");
        let mut items = WzNode::directory("item");
        for (index, prob) in [(0, i32::MIN), (1, 1)] {
            let mut item = WzNode::directory(index.to_string());
            item.push(WzNode::int("id", 4_000_000));
            item.push(WzNode::int("count", 1));
            item.push(WzNode::int("prop", prob));
            items.push(item);
        }
        act1.push(items);
        act.push(act1);
        node.push(act);
        let quest = Quest::from_node(&node).expect("quest");
        let plain = quest_card_with(
            &quest,
            &linker(),
            &QuestSources {
                state: QuestState::Completed,
                ..QuestSources::default()
            },
        )
        .plain_text();
        assert!(plain.contains("[완료 보상]"), "{plain}");

        // B2d — 진행도 조회가 0·음수 번호에서 빠짐셈으로 넘치면 안 된다.
        let names = QuestNames {
            linker: &linker(),
            quest: Some(&quest),
        };
        assert_eq!(
            names.quest_progress_tag(&format!("{}{}", quest.id, "0")),
            None
        );
        assert_eq!(names.quest_progress_tag(&i32::MIN.to_string()), None);
    }

    #[test]
    fn cashpackage_only_cash_trade_scans_package_items_only() {
        let mut node = WzNode::directory("9999");
        node.push(WzNode::string("name", "스타터 패키지"));
        let mut sn = WzNode::directory("SN");
        sn.push(WzNode::int("0", 100));
        node.push(sn);
        let package = CashPackage::from_node(&node, Some(&node)).expect("package");
        let unrelated = Commodity {
            sn: 999,
            item_id: 2_000_000,
            price: 100,
            bonus: 2,
            ..Commodity::default()
        };
        let included = Commodity {
            sn: 100,
            item_id: 2_000_000,
            price: 100,
            bonus: 0,
            ..Commodity::default()
        };
        let plain = cashpackage_card_with(
            &package,
            &linker(),
            &CashPackageSources {
                commodities: vec![included.clone(), unrelated.clone()],
                ..CashPackageSources::default()
            },
        )
        .plain_text();
        assert!(
            plain.contains("보너스 아이템 제외"),
            "패키지 밖 상품까지 보면 안 된다: {plain}"
        );

        let bonus_item = Commodity {
            sn: 100,
            item_id: 2_000_000,
            price: 100,
            bonus: 2,
            ..Commodity::default()
        };
        let plain = cashpackage_card_with(
            &package,
            &linker(),
            &CashPackageSources {
                commodities: vec![bonus_item],
                ..CashPackageSources::default()
            },
        )
        .plain_text();
        assert!(plain.contains("보너스 아이템 포함"), "{plain}");
    }
}
