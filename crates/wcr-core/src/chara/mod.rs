//! CharaSim 모델 (CHR-01~CHR-12).
//!
//! 원본은 `Common/CharaSim/*.cs` + 메인 앱의 `CharaSim/*.cs`에 걸쳐 40여 개 모델이 있다.
//! 모델은 `Wz_Node`를 받아 `CreateFromNode`로 만들어지고, [`crate::StringLinker`]가 이름·설명을 붙인다.
//!
//! # 지금 있는 것
//!
//! Slice 1: [`gear`]·[`item`]·[`text`]·[`tooltip`].
//! Slice 2: [`skill`]·[`mob`]·[`npc`]·[`setitem`] 모델, [`potential`](잠재)·[`addition`](플레임),
//! 그리고 그 네 종류의 툴팁 카드(같은 [`tooltip`] 모듈).
//!
//! # 다음(Slice 3+)
//!
//! 레시피·패밀리어·퀘스트·업적·리액터·모프·맵·월드아카이브, 장비 시뮬레이션(CHR-12).

pub mod addition;
pub mod gear;
pub mod gear_prop;
pub mod gear_type;
pub mod item;
pub mod item_prop;
pub mod mob;
pub mod npc;
pub mod potential;
pub mod setitem;
pub mod skill;
pub mod text;
pub mod tooltip;
pub mod value;

pub use addition::{Addition, AdditionType};
pub use gear::{Gear, GearGrade};
pub use gear_prop::GearPropType;
pub use gear_type::GearType;
pub use item::{Item, ItemType};
pub use item_prop::{ItemCoreSpecType, ItemPropType, ItemSpecType};
pub use mob::{ElemResistance, Mob, MobElemAttr};
pub use npc::Npc;
pub use potential::{Potential, PotentialValue};
pub use setitem::{SetItem, SetItemEffect};
pub use skill::{HyperSkillType, Skill};
