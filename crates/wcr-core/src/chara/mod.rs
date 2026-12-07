//! CharaSim 모델 (CHR-01~CHR-12).
//!
//! 원본은 `Common/CharaSim/*.cs` + 메인 앱의 `CharaSim/*.cs`에 걸쳐 40여 개 모델이 있다.
//! 모델은 `Wz_Node`를 받아 `CreateFromNode`로 만들어지고, [`crate::StringLinker`]가 이름·설명을 붙인다.
//!
//! # 지금 있는 것
//!
//! * Slice 1: [`gear`]·[`item`]·[`text`]·[`tooltip`].
//! * Slice 2: [`skill`]·[`mob`]·[`npc`]·[`setitem`] 모델, `potential`(잠재)·`addition`(플레임),
//!   그리고 그 네 종류의 툴팁 카드(같은 [`tooltip`] 모듈).
//! * CHR-06(이슈 #31): [`achievement`]·[`quest`]·[`map`]·[`reactor`]·[`morph`]·[`recipe`]·
//!   [`familiar`]·[`cashpackage`]·[`damageskin`]·[`equip`](전용 장비·에일리언 스톤·아스트라)·
//!   [`gear_level`](성장·봉인)·[`npc_quote`]·[`world_archive`]·[`tooltip_help`]·[`string_tag`],
//!   그리고 [`gear::Gear`]의 성장/봉인/한시 속성/`Upgrade`/데스티니·아스트라 최대 별.
//!
//! # 다른 이미지 조회
//!
//! 원본 `CreateFromNode(node, findNode, wzf)`의 `findNode`는 [`link::NodeLookup`]이다. 맵의
//! 등장 몹·NPC, 퀘스트의 Check/Act, 리액터의 link처럼 다른 이미지가 필요한 모델은
//! `from_node_with(node, &lookup)`을 쓴다. `wcr-core`는 문서를 소유하지 않는다.
//!
//! # 다음
//!
//! 장비 시뮬레이션(CHR-12).

pub mod achievement;
pub mod addition;
pub mod cashpackage;
pub mod damageskin;
pub mod equip;
pub mod familiar;
pub mod gear;
pub mod gear_level;
pub mod gear_prop;
pub mod gear_type;
pub mod item;
pub mod item_prop;
pub mod link;
pub mod map;
pub mod mob;
pub mod morph;
pub mod npc;
pub mod npc_quote;
pub mod potential;
pub mod quest;
pub mod recipe;
pub mod reactor;
pub mod setitem;
pub mod skill;
pub mod string_tag;
pub mod text;
pub mod tooltip;
pub mod tooltip_help;
pub mod value;
pub mod world_archive;

pub use achievement::{Achievement, AchievementReward};
pub use addition::{Addition, AdditionType};
pub use cashpackage::{CashPackage, Commodity, CommodityPriceInfo};
pub use damageskin::{DamageSkin, DamageSkinSet};
pub use equip::{AlienStone, AlienStoneGrade, AstraSubWeaponInfo, ExclusiveEquip};
pub use familiar::Familiar;
pub use gear::{AstraSubWeapons, DestinyWeapons, Gear, GearGrade};
pub use gear_level::{BonusRange, GearLevelInfo, GearSealedInfo};
pub use gear_prop::GearPropType;
pub use gear_type::GearType;
pub use item::{Item, ItemType};
pub use item_prop::{ItemCoreSpecType, ItemPropType, ItemSpecType};
pub use link::{NodeBag, NodeLookup, NoLookup};
pub use map::{Map, MiniMapIcon};
pub use mob::{ElemResistance, Mob, MobElemAttr};
pub use morph::Morph;
pub use npc::Npc;
pub use npc_quote::NpcQuote;
pub use potential::{Potential, PotentialValue};
pub use quest::{Check1Item, Quest, QuestItem, QuestReward, SpJob};
pub use recipe::{Recipe, RecipeItemInfo, RecipePropType};
pub use reactor::Reactor;
pub use setitem::{SetItem, SetItemEffect};
pub use skill::{HyperSkillType, Skill};
pub use string_tag::convert_date_wz2;
pub use tooltip_help::{FormulaVersion, TooltipHelp};
pub use world_archive::WorldArchiveImageType;
