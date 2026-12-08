//! 툴팁 카드 뷰모델 (CHR-10 1차).
//!
//! 원본 `WzComparerR2/CharaSimControl/GearTooltipRender2.cs`의 `RenderBase`(169)가 그리는
//! **줄의 순서**를 그대로 옮긴, 렌더 비의존 자료구조다. `wcr-core`는 픽셀을 모르고, 이 카드를
//! `wcr-render`가 RGBA8로 그린다(ADR 0013).
//!
//! ```text
//! Gear + StringLinker --(gear_card)--> TooltipCard --(wcr-render::tooltip_paint)--> RGBA8
//! ```
//!
//! # 원본과 맞춘 것
//!
//! * 폭 261px, 이름 23px, 일반 줄 15px, 구분선, 아이콘+요구치 영역 94px.
//! * 별 줄(최대 스타만큼), 이름(성별·강화 접미), 등급, 라벨, 장비 분류, 공격속도, 속성 정렬
//!   (`(int)prop < 100`만), 업그레이드 횟수, 잠재 불가, 가위 횟수.
//! * 색은 `GearGraphics.cs` 상수 값(배경 `ARGB(204,0,51,85)`, 이름 흰색, 강조 주황·초록·청록).
//!
//! # 미룬 것
//!
//! * 직업 아이콘 줄(`DrawJobReq`)은 문구 한 줄로 대신한다(아래 [`CardBlock::Job`]).
//!
//! 이슈 #32: 원본 렌더러 23종을 모두 옮겼다 — 장비·아이템·스킬·몹·NPC·세트(기존)와
//! [`models`]의 퀘스트·업적·맵·패밀리어·데미지 스킨·캐시 패키지·레시피·리액터·모프·도움말·
//! 월드 아카이브. 인라인 이미지(`#@id/w/h@`)는 [`CardBlock::InlineLine`]으로 글자 사이에 그대로
//! 남고, `wcr-render`가 [`IconImage`]를 끼워 그린다.
//!
//! Slice 2: 교환 제한 요약 줄([`Gear::attribute_strings`]), 잠재/에디셔널 잠재, 플레임(추가 속성),
//! 스크롤 `+n` 이름, 별 채움 수, 그리고 스킬·몹·NPC·세트 카드([`others`]).
//! 마크업은 [`crate::summary`]/[`crate::text::markup`]이 색 조각으로 풀고, 카드는
//! [`CardBlock::Spans`]로 받는다.

use crate::chara::addition::Addition;
use crate::chara::gear::{Gear, GearGrade};
use crate::chara::gear_prop::GearPropType;
use crate::chara::item::Item;
use crate::chara::item_prop::ItemPropType;
use crate::chara::potential::Potential;
use crate::chara::text;
use crate::string_linker::StringLinker;
use crate::text::markup::{
    ColorScheme as MarkupColorScheme, InlinePiece, InlineText, NameResolver, RichText,
    parse as parse_markup, parse_inline_with,
};
use crate::tooltip::Color;

pub mod models;
pub mod others;

pub use models::{
    AchievementSources, CashPackageIcons, CashPackageSources, DamageSkinSources, FamiliarSources,
    LinkerNames, MapSources, QuestNames, QuestSources, QuestState, WorldArchiveLines,
    achievement_card, achievement_card_with, cashpackage_card, cashpackage_card_with,
    damageskin_card, damageskin_card_with, exclusive_equip_card, familiar_card, familiar_card_with,
    help_card, map_card, map_card_with, morph_card, morph_card_with, quest_card, quest_card_with,
    reactor_card, reactor_card_with, recipe_card, world_archive_card,
};
pub use others::{mob_card, npc_card, setitem_card, skill_card, skill_card_with_cross};

/// 카드 폭(원본 `new Bitmap(261, …)`).
pub const CARD_WIDTH: u32 = 261;
/// 좌우 여백(원본 x=13).
pub const PADDING_X: u32 = 13;
/// 일반 줄 높이(원본 `picH += 15`).
pub const LINE_HEIGHT: u32 = 15;
/// 이름 줄 높이(원본 `picH += 23`).
pub const TITLE_HEIGHT: u32 = 23;
/// 아이콘+요구치 영역 높이(원본 `picH += 94`).
pub const HERO_HEIGHT: u32 = 94;

/// 툴팁 배경(`GearGraphics.GearBackColor` = ARGB 204,0,51,85).
pub const CARD_BACKGROUND: Color = Color::rgb(0, 51, 85);
/// 배경 알파(원본 204).
pub const CARD_BACKGROUND_ALPHA: u8 = 204;
/// 기본 글자색.
pub const TEXT_COLOR: Color = Color::WHITE;
/// 보조 글자색(`GrayColor2` ARGB 153,153,153).
pub const MUTED_COLOR: Color = Color::rgb(153, 153, 153);
/// 강조 주황(`OrangeBrush2` ARGB 255,170,0).
pub const ORANGE: Color = Color::rgb(255, 170, 0);
/// 밝은 주황(`OrangeBrush3Color` ARGB 255,204,0).
pub const ORANGE_BRIGHT: Color = Color::rgb(255, 204, 0);
/// 초록(`GreenBrush2` ARGB 204,255,0).
pub const GREEN: Color = Color::rgb(204, 255, 0);
/// 청록(`gearCyanColor` ARGB 102,255,255).
pub const CYAN: Color = Color::rgb(102, 255, 255);
/// 경고 빨강(`BlockRedBrush` ARGB 255,0,102).
pub const RED: Color = Color::rgb(255, 0, 102);
/// BTS 라벨(ARGB 187,102,238).
pub const BTS_COLOR: Color = Color::rgb(187, 102, 238);
/// BLACKPINK 라벨(ARGB 255,136,170).
pub const BLACKPINK_COLOR: Color = Color::rgb(255, 136, 170);
/// 스페셜 라벨(`GearNameBrushA` ARGB 187,187,187).
pub const SPECIAL_LABEL_COLOR: Color = Color::rgb(187, 187, 187);
/// 레드 라벨(`GearNameBrushH` ARGB 255,0,102).
pub const RED_LABEL_COLOR: Color = Color::rgb(255, 0, 102);
/// 블랙 라벨(`GearNameBrushF` ARGB 255,205,0).
pub const BLACK_LABEL_COLOR: Color = Color::rgb(255, 205, 0);
/// 마스터 라벨(`BlueBrush` ARGB 0,204,255).
pub const MASTER_LABEL_COLOR: Color = Color::rgb(0, 204, 255);

/// 아이콘 그림(RGBA8, 이미 디코드된 것).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconImage {
    /// 폭.
    pub width: u32,
    /// 높이.
    pub height: u32,
    /// 원본 캔버스 배율(`1 << scale`).
    pub scale: u32,
    /// RGBA8 픽셀(길이 = width*height*4).
    pub rgba: Vec<u8>,
    /// 스크린 리더용 이름.
    pub alt: String,
}

impl IconImage {
    /// 비어 있는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let expected = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        self.width == 0 || self.height == 0 || expected != Some(self.rgba.len())
    }
}

/// 요구치 묶음(원본 `DrawGearReq`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReqStats {
    /// 요구 레벨(`reqLevel`).
    pub level: i32,
    /// 요구 인기도(`reqPOP`).
    pub pop: i32,
    /// 요구 STR.
    pub str_: i32,
    /// 요구 DEX.
    pub dex: i32,
    /// 요구 INT.
    pub int: i32,
    /// 요구 LUK.
    pub luk: i32,
    /// 착용 레벨 감소(`reduceReq`).
    pub reduce: i32,
}

impl ReqStats {
    /// 하나라도 0이 아닌가.
    #[must_use]
    pub fn any(&self) -> bool {
        self.level != 0
            || self.pop != 0
            || self.str_ != 0
            || self.dex != 0
            || self.int != 0
            || self.luk != 0
    }
}

/// 인라인 한 칸 — 글자 또는 그림(원본 `TextBlock`의 조각).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TooltipSpan {
    /// 글자.
    Text {
        /// 글자.
        text: String,
        /// 색.
        color: Color,
    },
    /// 그림(퀘스트 보상 아이콘·`#@id/w/h@`).
    Image {
        /// 그림.
        image: IconImage,
        /// 요청된 폭(0이면 그림 크기).
        width: u32,
        /// 요청된 높이(0이면 그림 크기).
        height: u32,
    },
}

impl TooltipSpan {
    /// 글자 조각.
    #[must_use]
    pub fn text(text: impl Into<String>, color: Color) -> Self {
        Self::Text {
            text: text.into(),
            color,
        }
    }
}

/// 카드 블록.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardBlock {
    /// 이름(가운데, 23px).
    Title {
        /// 글자.
        text: String,
        /// 색.
        color: Color,
    },
    /// 가운데 정렬 줄.
    Centered {
        /// 글자.
        text: String,
        /// 색.
        color: Color,
    },
    /// 왼쪽 정렬 줄.
    Line {
        /// 글자.
        text: String,
        /// 색.
        color: Color,
    },
    /// 줄 안의 색이 다른 조각들(예: 이름 + `(복구 가능 횟수 : 0)`).
    Spans {
        /// 조각 목록.
        spans: Vec<(String, Color)>,
    },
    /// 별 줄(채워진 수 / 전체 수). 15개마다 줄을 바꾼다.
    Stars {
        /// 채워진 별.
        filled: u32,
        /// 전체 별.
        total: u32,
    },
    /// 글자와 그림이 섞인 줄(퀘스트 설명·보상).
    InlineLine {
        /// 조각 목록.
        spans: Vec<TooltipSpan>,
    },
    /// 구분선(점선).
    Divider,
    /// 아이콘 + 요구치 영역.
    Hero {
        /// 아이콘(없으면 자리만).
        icon: Option<IconImage>,
        /// 요구치.
        req: ReqStats,
    },
    /// 직업 제한 줄(원본의 직업 아이콘 줄을 대신한다).
    Job {
        /// 글자.
        text: String,
    },
    /// 왼쪽 정렬 소제목(세트 효과 제목, `잠재옵션` …).
    Section {
        /// 글자.
        text: String,
        /// 색.
        color: Color,
    },
    /// 왼쪽·오른쪽 두 칸 줄(세트 부위: 이름 / 분류).
    Row {
        /// 왼쪽 칸.
        left: Vec<(String, Color)>,
        /// 오른쪽 칸(오른쪽 정렬).
        right: Vec<(String, Color)>,
    },
    /// 그림 한 장(몹·NPC 초상). 카드 폭 안에서 비율을 지켜 줄인다.
    Portrait {
        /// 그림(없으면 자리만).
        image: Option<IconImage>,
        /// 최대 폭.
        max_width: u32,
        /// 최대 높이.
        max_height: u32,
    },
    /// 세로 여백.
    Spacer {
        /// 높이(px).
        height: u32,
    },
}

/// 툴팁 한 장.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TooltipCard {
    /// 폭(px).
    pub width: u32,
    /// 블록(위→아래).
    pub blocks: Vec<CardBlock>,
}

impl TooltipCard {
    /// 빈 카드(폭 261).
    #[must_use]
    pub fn new() -> Self {
        Self {
            width: CARD_WIDTH,
            blocks: Vec::new(),
        }
    }

    fn line(&mut self, text: impl Into<String>, color: Color) {
        self.blocks.push(CardBlock::Line {
            text: text.into(),
            color,
        });
    }

    /// 색 조각 한 줄을 붙인다.
    pub fn push_spans(&mut self, spans: Vec<(String, Color)>) {
        self.blocks.push(CardBlock::Spans { spans });
    }

    fn centered(&mut self, text: impl Into<String>, color: Color) {
        self.blocks.push(CardBlock::Centered {
            text: text.into(),
            color,
        });
    }

    /// 평문(골든·로그용). 블록 사이는 줄바꿈, 구분선은 `---`.
    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut lines = Vec::new();
        for block in &self.blocks {
            match block {
                CardBlock::Title { text, .. }
                | CardBlock::Centered { text, .. }
                | CardBlock::Line { text, .. }
                | CardBlock::Section { text, .. }
                | CardBlock::Job { text } => lines.push(text.clone()),
                CardBlock::Spans { spans } => {
                    lines.push(spans.iter().map(|(text, _)| text.as_str()).collect());
                }
                CardBlock::Stars { filled, total } => {
                    lines.push(format!("[별 {filled}/{total}]"));
                }
                CardBlock::InlineLine { spans } => lines.push(
                    spans
                        .iter()
                        .map(|span| match span {
                            TooltipSpan::Text { text, .. } => text.clone(),
                            TooltipSpan::Image { image, .. } => format!("[그림: {}]", image.alt),
                        })
                        .collect(),
                ),
                CardBlock::Divider => lines.push("---".to_owned()),
                CardBlock::Hero { icon, req } => {
                    let alt = icon.as_ref().map_or("없음", |icon| icon.alt.as_str());
                    lines.push(format!(
                        "[아이콘: {alt}] 요구 Lv.{}{}{} STR {} DEX {} INT {} LUK {}",
                        req.level,
                        if req.reduce != 0 {
                            format!("(-{})", req.reduce)
                        } else {
                            String::new()
                        },
                        if req.pop != 0 {
                            format!(" 인기도 {}", req.pop)
                        } else {
                            String::new()
                        },
                        req.str_,
                        req.dex,
                        req.int,
                        req.luk
                    ));
                }
                CardBlock::Spacer { height } => lines.push(format!("[여백 {height}]")),
                CardBlock::Row { left, right } => lines.push(format!(
                    "{}\t{}",
                    left.iter()
                        .map(|(text, _)| text.as_str())
                        .collect::<String>(),
                    right
                        .iter()
                        .map(|(text, _)| text.as_str())
                        .collect::<String>()
                )),
                CardBlock::Portrait { image, .. } => {
                    let alt = image.as_ref().map_or("없음", |image| image.alt.as_str());
                    lines.push(format!("[그림: {alt}]"));
                }
            }
        }
        lines.join("\n")
    }
}

/// 장비 툴팁 카드 — 원본 `GearTooltipRender2.RenderBase` 순서.
#[must_use]
pub fn gear_card(gear: &Gear, linker: &StringLinker) -> TooltipCard {
    gear_card_with_sources(gear, linker, &GearCardSources::default())
}

/// 아이콘을 붙인 장비 툴팁 카드.
#[must_use]
pub fn gear_card_with_icon(
    gear: &Gear,
    linker: &StringLinker,
    icon: Option<IconImage>,
) -> TooltipCard {
    gear_card_with_sources(
        gear,
        linker,
        &GearCardSources {
            icon,
            ..GearCardSources::default()
        },
    )
}

/// 장비 카드에 밖에서 채우는 것들(아이콘·잠재 옵션 문구).
#[derive(Debug, Clone, Default)]
pub struct GearCardSources {
    /// 아이콘.
    pub icon: Option<IconImage>,
    /// `Item/ItemOption.img`로 만든 잠재 옵션(원본 `Gear.Options`).
    pub potentials: Vec<Potential>,
    /// 에디셔널 잠재 옵션(원본 `Gear.AdditionalOptions`).
    pub additional_potentials: Vec<Potential>,
}

/// 잠재 등급 색(원본 `GearGraphics.GetPotentialTextBrush`).
#[must_use]
pub const fn potential_color(grade: GearGrade) -> Color {
    match grade {
        GearGrade::B | GearGrade::C | GearGrade::Special => CYAN,
        GearGrade::A => Color::rgb(153, 102, 255),
        GearGrade::S => Color::rgb(255, 205, 0),
        GearGrade::Ss => GREEN,
    }
}

/// 마크업 문자열을 [`CardBlock::Spans`] 줄들로 붙인다.
pub fn push_markup(card: &mut TooltipCard, text: &str, default_color: Color) {
    push_rich(card, &parse_markup(text, default_color));
}

/// [`RichText`]의 줄들을 [`CardBlock::Spans`]로 붙인다.
pub fn push_rich(card: &mut TooltipCard, rich: &RichText) {
    for line in &rich.lines {
        if line.is_empty() {
            card.blocks.push(CardBlock::Spacer {
                height: LINE_HEIGHT,
            });
            continue;
        }
        card.blocks.push(CardBlock::Spans {
            spans: line
                .iter()
                .map(|span| (span.text.clone(), span.color))
                .collect(),
        });
    }
}

/// 인라인 이미지 표(원본 `ImageTable`).
///
/// `wcr-core`는 WZ 캔버스를 디코드하지 않는다 — 부르는 쪽(앱·테스트)이 이미 디코드한
/// [`IconImage`]를 넘긴다. `#i<id>#`는 `item:<id>` 키로 묻는다.
pub trait InlineImageLookup {
    /// 키에 해당하는 그림.
    fn image(&self, key: &str) -> Option<IconImage>;
}

/// 그림이 없는 표.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoImages;

impl InlineImageLookup for NoImages {
    fn image(&self, _key: &str) -> Option<IconImage> {
        None
    }
}

/// [`InlineText`]를 [`CardBlock::InlineLine`]으로 붙인다(그림은 표에서 찾는다).
///
/// 표에 없는 그림은 `alt`만 남기는 대신 **자리만** 남긴다(원본도 그린 것이 없다).
pub fn push_inline(card: &mut TooltipCard, text: &InlineText, images: &dyn InlineImageLookup) {
    for line in &text.lines {
        let mut spans: Vec<TooltipSpan> = Vec::new();
        for piece in line {
            match piece {
                InlinePiece::Text(span) => {
                    if span.text.is_empty() {
                        continue;
                    }
                    match spans.last_mut() {
                        Some(TooltipSpan::Text { text, color }) if *color == span.color => {
                            text.push_str(&span.text);
                        }
                        _ => spans.push(TooltipSpan::text(&span.text, span.color)),
                    }
                }
                InlinePiece::Image(spec) => {
                    let Some(image) = images.image(&spec.id) else {
                        continue;
                    };
                    spans.push(TooltipSpan::Image {
                        image,
                        width: spec.width,
                        height: spec.height,
                    });
                }
            }
        }
        card.blocks.push(CardBlock::InlineLine { spans });
    }
}

/// 퀘스트 문자열을 인라인 카드 줄로 붙인다(원본 `QuestTooltipRenderer.ReplaceQuestString` 경로).
pub fn push_quest_text(
    card: &mut TooltipCard,
    text: &str,
    default_color: Color,
    names: &dyn NameResolver,
    images: &dyn InlineImageLookup,
) {
    let inline = parse_inline_with(text, default_color, names, MarkupColorScheme::Quest);
    push_inline(card, &inline, images);
}

/// 추가 속성(플레임) 문구 줄들.
pub fn addition_lines(additions: &[Addition]) -> Vec<String> {
    let mut lines = Vec::new();
    for addition in additions {
        if let Some(block) = addition.summary() {
            lines.extend(block);
        }
    }
    lines
}

/// 아이콘을 붙인 장비 카드(잠재·플레임·스크롤 포함).
#[must_use]
pub fn gear_card_with_sources(
    gear: &Gear,
    linker: &StringLinker,
    sources: &GearCardSources,
) -> TooltipCard {
    let mut card = TooltipCard::new();
    let cash = gear.is_cash();

    // 1. 별(원본 DrawStar2). 슬롯 수는 max(GetMaxStar, Star)이고, Star는 로더가 채운다.
    let max_star = gear.max_star().max(gear.star).max(0);
    if !gear.flag(GearPropType::BlockUpgradeStarforce) && max_star > 0 {
        card.blocks.push(CardBlock::Stars {
            filled: u32::try_from(gear.star.max(0)).unwrap_or(0),
            total: u32::try_from(max_star).unwrap_or(0),
        });
    }

    // 2. 이름(+성별, +스크롤 `+n`).
    let mut name = linker
        .eqp(gear.id)
        .map_or_else(|| "(null)".to_owned(), |entry| entry.name.clone());
    match gear.gender() {
        0 => name.push_str(" (남)"),
        1 => name.push_str(" (여)"),
        _ => {}
    }
    if gear.scroll_up > 0 {
        name.push_str(&format!(" (+{})", gear.scroll_up));
    }
    card.blocks.push(CardBlock::Title {
        text: name,
        color: TEXT_COLOR,
    });

    // 3. 등급.
    if gear.flag(GearPropType::SpecialGrade) {
        card.centered("(스페셜 아이템)", TEXT_COLOR);
    } else if !cash && let Some(label) = gear.grade.label() {
        card.centered(label, TEXT_COLOR);
    }

    // 4. 라벨.
    if let Some((text, color)) = label_line(gear) {
        card.centered(text, color);
        if gear.flag(GearPropType::LimitedLabel)
            && let Some(grade) = &gear.limited_label.grade_tooltip
        {
            card.centered(grade.replace("%d", "0"), color);
        }
    }

    // 5. 교환·이동 제한 요약(원주 `GetGearAttributeString`, 주황, 261-13px에서 접는다).
    let attributes = gear.attribute_strings();
    if !attributes.is_empty() {
        for line in wrap_attribute_lines(&attributes, 248) {
            card.centered(line, ORANGE);
        }
    }

    // 6. 구분선.
    card.blocks.push(CardBlock::Divider);

    // 7. 아이콘 + 요구치.
    card.blocks.push(CardBlock::Hero {
        icon: sources.icon.clone(),
        req: ReqStats {
            level: gear.value(GearPropType::ReqLevel),
            pop: gear.value(GearPropType::ReqPop),
            str_: gear.value(GearPropType::ReqStr),
            dex: gear.value(GearPropType::ReqDex),
            int: gear.value(GearPropType::ReqInt),
            luk: gear.value(GearPropType::ReqLuk),
            reduce: gear.value(GearPropType::ReduceReq),
        },
    });

    // 8. 직업 제한(원본의 아이콘 줄).
    if let Some(text) = text::job_requirement_text(gear.value(GearPropType::ReqJob)) {
        card.blocks.push(CardBlock::Job {
            text: format!("직업 : {text}"),
        });
    }

    // 9. 구분선.
    card.blocks.push(CardBlock::Divider);

    // 10. 슈페리얼·내구도.
    if gear.value(GearPropType::SuperiorEqp) > 0 {
        card.centered("슈페리얼", GREEN);
    }
    if gear.props.contains_key(&GearPropType::Durability) {
        card.line("내구도 : 100%", GREEN);
    }

    // 11. 장비 분류.
    if let Some(text) = text::gear_type_text(gear.gear_type, cash) {
        card.line(text, TEXT_COLOR);
    }

    // 12. 공격속도(무기·카타라에 없으면 6으로 본다 — 원본 640 부근).
    let mut speed = gear.value(GearPropType::AttackSpeed);
    if speed == 0
        && (gear.gear_type.is_weapon()
            || gear.gear_type == crate::chara::gear_type::GearType::KATARA)
    {
        speed = 6;
    }
    if !cash && speed > 0 {
        let label = text::attack_speed_string(speed);
        let step = if (2..=9).contains(&speed) {
            format!(" ({}단계)", 10 - speed)
        } else {
            String::new()
        };
        card.line(format!("공격속도 : {label}{step}"), TEXT_COLOR);
    }

    // 13. 로봇 등급.
    if gear.value(GearPropType::Grade) > 0 {
        card.line(
            format!("등급 : {}", gear.value(GearPropType::Grade)),
            TEXT_COLOR,
        );
    }

    // 14. 일반 속성((int)prop < 100, 값 != 0) — enum 순서로 정렬.
    let mut props: Vec<GearPropType> = gear
        .props
        .iter()
        .filter(|(prop, value)| prop.code() < 100 && **value != 0)
        .map(|(prop, _)| *prop)
        .collect();
    props.sort();
    let mut any = false;
    for prop in props {
        if let Some(text) =
            text::gear_prop_string(prop, i64::from(gear.value(prop)), Default::default())
        {
            card.line(text, TEXT_COLOR);
            any = true;
        }
    }

    // 15. 착용 레벨 감소(초록).
    if gear.value(GearPropType::ReduceReq) > 0
        && let Some(text) = text::gear_prop_string(
            GearPropType::ReduceReq,
            i64::from(gear.value(GearPropType::ReduceReq)),
            Default::default(),
        )
    {
        card.line(text, GREEN);
        any = true;
    }

    // 16. 업그레이드 가능 횟수.
    if gear.flag(GearPropType::ExceptUpgrade) {
        card.line("강화불가", TEXT_COLOR);
        any = true;
    } else if gear.has_tuc {
        let mut spans = vec![(
            format!("업그레이드 가능 횟수 : {}", gear.value(GearPropType::Tuc)),
            ORANGE_BRIGHT,
        )];
        if !cash {
            spans.push((" (복구 가능 횟수 : 0)".to_owned(), ORANGE_BRIGHT));
        }
        card.blocks.push(CardBlock::Spans { spans });
        any = true;
    }

    // 17. 잠재 불가.
    if !gear.can_potential && !cash {
        card.line("잠재능력 설정 불가", TEXT_COLOR);
        any = true;
    }
    if gear.value(GearPropType::FixedPotential) > 0 {
        card.line("에디셔널 잠재능력 설정 불가", TEXT_COLOR);
        any = true;
    }

    // 18. 가위 횟수.
    if gear.value(GearPropType::CuttableCount) > 0
        && let Some(text) = text::gear_prop_string(
            GearPropType::CuttableCount,
            i64::from(gear.value(GearPropType::CuttableCount)),
            Default::default(),
        )
    {
        card.line(text, ORANGE_BRIGHT);
        any = true;
    }

    // 19. 잠재 옵션(원본은 여기서 구분선을 한 번 더 긋는다).
    if !sources.potentials.is_empty() {
        card.blocks.push(CardBlock::Divider);
        card.blocks.push(CardBlock::Section {
            text: "잠재옵션".to_owned(),
            color: potential_color(gear.grade),
        });
        for potential in &sources.potentials {
            if let Some(summary) = potential.summary() {
                push_markup(&mut card, &summary, TEXT_COLOR);
            }
        }
        any = true;
    }

    // 20. 에디셔널 잠재 옵션.
    if !sources.additional_potentials.is_empty() {
        card.blocks.push(CardBlock::Divider);
        card.blocks.push(CardBlock::Section {
            text: "에디셔널 잠재옵션".to_owned(),
            color: potential_color(gear.addition_grade),
        });
        for potential in &sources.additional_potentials {
            if let Some(summary) = potential.summary() {
                push_markup(&mut card, &format!("+ {summary}"), TEXT_COLOR);
            }
        }
        any = true;
    }

    // 21. 추가 속성(플레임). 원본은 오른쪽 별도 카드로 그린다 — 여기서는 이어 붙인다.
    if !gear.addition_hide_desc && !gear.additions.is_empty() {
        let lines = addition_lines(&gear.additions);
        if !lines.is_empty() {
            card.blocks.push(CardBlock::Divider);
            card.blocks.push(CardBlock::Section {
                text: "추가 옵션".to_owned(),
                color: ORANGE,
            });
            for line in lines {
                card.line(line, TEXT_COLOR);
            }
            any = true;
        }
    }

    if !any {
        card.blocks.push(CardBlock::Spacer { height: 4 });
    }

    card
}

/// 원본 `GetGearAttributeString`의 줄 나누기(261-13px, 콤마 구분).
fn wrap_attribute_lines(tags: &[String], max_width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for tag in tags {
        let candidate = if current.is_empty() {
            tag.clone()
        } else {
            format!("{current}, {tag}")
        };
        // 글자 폭을 모르는 곳이라 글자 수로 근사한다(한글 1자 ≈ 11px, ASCII ≈ 6px).
        if !current.is_empty() && estimate_width(&candidate) > max_width {
            lines.push(std::mem::take(&mut current));
            current = tag.clone();
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn estimate_width(text: &str) -> usize {
    text.chars()
        .map(|ch| if ch.is_ascii() { 6 } else { 11 })
        .sum()
}

/// 라벨 한 줄(원본 273~300).
fn label_line(gear: &Gear) -> Option<(String, Color)> {
    if gear.value(GearPropType::RoyalSpecial) > 0 {
        return match gear.value(GearPropType::RoyalSpecial) {
            1 => Some(("스페셜라벨".to_owned(), SPECIAL_LABEL_COLOR)),
            2 => Some(("레드라벨".to_owned(), RED_LABEL_COLOR)),
            3 => Some(("블랙라벨".to_owned(), BLACK_LABEL_COLOR)),
            _ => None,
        };
    }
    if gear.value(GearPropType::MasterSpecial) > 0 {
        return Some(("마스터라벨".to_owned(), MASTER_LABEL_COLOR));
    }
    if gear.value(GearPropType::BtsLabel) > 0 {
        return Some(("BTS 라벨".to_owned(), BTS_COLOR));
    }
    if gear.value(GearPropType::BlackpinkLabel) > 0 {
        return Some(("BLACKPINK 라벨".to_owned(), BLACKPINK_COLOR));
    }
    if gear.value(GearPropType::LimitedLabel) > 0 {
        let argb = gear.limited_label.tooltip_name_color;
        let color = Color::rgb(
            ((argb >> 16) & 0xFF) as u8,
            ((argb >> 8) & 0xFF) as u8,
            (argb & 0xFF) as u8,
        );
        return Some((gear.limited_label.tooltip_name.clone(), color));
    }
    if gear.value(GearPropType::MagicLayerWz2) > 0 {
        return Some(("衬料".to_owned(), Color::rgb(84, 185, 194)));
    }
    None
}

/// 아이템(비장비) 툴팁 카드 — Slice 1 최소 구성.
///
/// 원본 `ItemTooltipRender2.cs`는 설명 마크업·기간·펫 문구까지 그리지만, Slice 1은 이름·분류·
/// 설명 첫 줄·교환 제한·가격만 보여 준다(나머지는 Slice 2).
#[must_use]
pub fn item_card(item: &Item, linker: &StringLinker) -> TooltipCard {
    item_card_with_icon(item, linker, None)
}

/// 아이콘을 붙인 아이템 툴팁 카드.
#[must_use]
pub fn item_card_with_icon(
    item: &Item,
    linker: &StringLinker,
    icon: Option<IconImage>,
) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = linker
        .item(item.id)
        .map_or_else(|| "(null)".to_owned(), |entry| entry.name.clone());
    card.blocks.push(CardBlock::Title {
        text: name,
        color: TEXT_COLOR,
    });

    match item.grade {
        1 => card.centered("(레어 아이템)", TEXT_COLOR),
        2 => card.centered("(에픽 아이템)", TEXT_COLOR),
        3 => card.centered("(유니크 아이템)", TEXT_COLOR),
        4 => card.centered("(레전드리 아이템)", TEXT_COLOR),
        _ => {}
    }

    if icon.is_some() {
        card.blocks.push(CardBlock::Portrait {
            image: icon,
            max_width: 64,
            max_height: 64,
        });
    }

    card.blocks.push(CardBlock::Divider);

    card.line(format!("분류 : {}", item.kind.label()), TEXT_COLOR);
    let req_level = i32::try_from(item.value(ItemPropType::ReqLevel)).unwrap_or(0);
    if req_level > 0 {
        card.line(format!("착용 레벨 : {req_level}"), TEXT_COLOR);
    }
    if item.level > 0 {
        card.line(format!("레벨 : {}", item.level), TEXT_COLOR);
    }
    if item.value(ItemPropType::Price) > 0 {
        card.line(
            format!("가격 : {} 메소", item.value(ItemPropType::Price)),
            CYAN,
        );
    }

    for (prop, text) in [
        (ItemPropType::TradeBlock, "교환 불가"),
        (ItemPropType::Only, "중복 소지 불가"),
        (ItemPropType::Quest, "퀘스트 아이템"),
        (
            ItemPropType::AccountSharable,
            "월드 내 나의 캐릭터 간 이동만 가능",
        ),
        (
            ItemPropType::SharableOnce,
            "월드 내 나의 캐릭터 간 1회 이동 가능",
        ),
    ] {
        if item.flag(prop) {
            card.line(text, TEXT_COLOR);
        }
    }
    if item.value(ItemPropType::UseTradeBlock) != 0 {
        card.line("사용시 교환 불가", TEXT_COLOR);
    }

    if let Some(desc) = linker.item(item.id).and_then(|entry| entry.desc.clone()) {
        // 설명의 `#c`·`#t<id>#`·`\n`을 해석한다(원본 `ItemTooltipRender2.ReplaceDescTags`).
        let names = models::LinkerNames(linker);
        let rich = crate::text::markup::parse_with(&desc, MUTED_COLOR, &names);
        for line in rich.lines.iter().take(6) {
            if !line.is_empty() {
                card.push_spans(
                    line.iter()
                        .map(|span| (span.text.clone(), span.color))
                        .collect(),
                );
            }
        }
    }

    card
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{CARD_WIDTH, CardBlock, ReqStats, gear_card, gear_card_with_icon, item_card};
    use crate::chara::gear::Gear;
    use crate::chara::item::Item;
    use crate::string_linker::{SourceArea, StringLinker};

    fn linker_with_eqp() -> StringLinker {
        let mut linker = StringLinker::new();
        let mut image = WzNode::directory("Eqp.img");
        let mut group = WzNode::directory("Eqp");
        let mut cap = WzNode::directory("Cap");
        let mut entry = WzNode::directory("1002000");
        entry.push(WzNode::string("name", "빨간 모자"));
        cap.push(entry);
        group.push(cap);
        image.push(group);
        linker.load_image(SourceArea::String, "Eqp.img", &image, false);
        linker
    }

    fn gear() -> Gear {
        let mut node = WzNode::directory("01002000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("reqLevel", 10));
        info.push(WzNode::int("reqSTR", 20));
        info.push(WzNode::int("incSTR", 3));
        info.push(WzNode::int("incPAD", 7));
        info.push(WzNode::int("tuc", 7));
        node.push(info);
        Gear::from_node(1_002_000, &node).expect("gear")
    }

    #[test]
    fn card_follows_upstream_block_order() {
        let card = gear_card(&gear(), &linker_with_eqp());
        assert_eq!(card.width, CARD_WIDTH);
        let text = card.plain_text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "[별 0/5]", "10레벨 장비는 최대 5성 슬롯");
        assert_eq!(lines[1], "빨간 모자");
        assert!(text.contains("장비분류 : 모자"));
        assert!(text.contains("STR : +3"));
        assert!(text.contains("공격력 : +7"));
        assert!(text.contains("업그레이드 가능 횟수 : 7 (복구 가능 횟수 : 0)"));
        assert!(text.contains("---"));
    }

    #[test]
    fn hero_block_holds_requested_stats() {
        let card = gear_card(&gear(), &linker_with_eqp());
        let hero = card
            .blocks
            .iter()
            .find_map(|block| match block {
                CardBlock::Hero { req, .. } => Some(*req),
                _ => None,
            })
            .expect("hero");
        assert_eq!(hero.level, 10);
        assert_eq!(hero.str_, 20);
        assert!(hero.any());
    }

    #[test]
    fn icon_is_carried_into_hero() {
        let icon = super::IconImage {
            width: 1,
            height: 1,
            scale: 1,
            rgba: vec![255, 0, 0, 255],
            alt: "빨간 모자 아이콘".to_owned(),
        };
        let card = gear_card_with_icon(&gear(), &linker_with_eqp(), Some(icon));
        assert!(card.plain_text().contains("[아이콘: 빨간 모자 아이콘]"));
        assert_eq!(
            card.blocks
                .iter()
                .find_map(|block| match block {
                    CardBlock::Hero { icon, .. } => icon.as_ref(),
                    _ => None,
                })
                .map(|icon| icon.width),
            Some(1)
        );
    }

    #[test]
    fn cash_items_skip_grade_and_tuc_restore_text() {
        let mut node = WzNode::directory("01002000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("cash", 1));
        info.push(WzNode::int("tuc", 0));
        node.push(info);
        let cash_gear = Gear::from_node(1_002_000, &node).expect("gear");
        let card = gear_card(&cash_gear, &linker_with_eqp());
        assert!(!card.plain_text().contains("(복구 가능 횟수"));
        assert!(!card.plain_text().contains("잠재능력 설정 불가"));
    }

    #[test]
    fn item_card_shows_name_category_price() {
        let mut linker = StringLinker::new();
        let mut image = WzNode::directory("Consume.img");
        let mut entry = WzNode::directory("2000000");
        entry.push(WzNode::string("name", "빨간 포션"));
        entry.push(WzNode::string("desc", "HP를 회복한다."));
        image.push(entry);
        linker.load_image(SourceArea::String, "Consume.img", &image, false);

        let mut node = WzNode::directory("02000000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("price", 100));
        node.push(info);
        let item = Item::from_node(2_000_000, &node).expect("item");
        let card = item_card(&item, &linker);
        let text = card.plain_text();
        assert!(text.contains("빨간 포션"));
        assert!(text.contains("분류 : 소비"));
        assert!(text.contains("가격 : 100 메소"));
        assert!(text.contains("HP를 회복한다."));
    }

    #[test]
    fn empty_req_stats_are_reported() {
        assert!(!ReqStats::default().any());
    }

    #[test]
    fn icon_image_is_empty_guards_against_dimension_overflow() {
        let icon = super::IconImage {
            width: u32::MAX,
            height: u32::MAX,
            scale: 1,
            rgba: Vec::new(),
            alt: "overflow".to_owned(),
        };
        assert!(icon.is_empty());
    }

    #[test]
    fn katara_defaults_to_attack_speed_six() {
        let mut node = WzNode::directory("01342000.img");
        node.push(WzNode::directory("info"));
        let katara = Gear::from_node(1_342_000, &node).expect("katara");
        let card = gear_card(&katara, &StringLinker::new());
        let plain = card.plain_text();
        assert!(plain.contains("공격속도 : 보통 (4단계)"), "{plain}");
    }
}
