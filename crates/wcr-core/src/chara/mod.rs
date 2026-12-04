//! CharaSim 모델 (CHR-01~CHR-12).
//!
//! 원본은 `Common/CharaSim/*.cs` + 메인 앱의 `CharaSim/*.cs`에 걸쳐 40여 개 모델이 있다.
//! 모델은 `Wz_Node`를 받아 `CreateFromNode`로 만들어지고, [`crate::StringLinker`]가 이름·설명을 붙인다.
//!
//! # 지금 있는 것(Slice 1)
//!
//! * [`gear`] — 장비(`Gear`)·속성 enum·분류 enum·등급
//! * [`item`] — 아이템(`Item`)·속성 enum·분류
//! * [`text`] — `ItemStringHelper` 문구 이식
//! * [`tooltip`] — 장비/아이템 툴팁 카드 뷰모델
//!
//! # 다음(Slice 2+)
//!
//! `skill`·`mob`·`npc`·`setitem` 모델과 툴팁, `SummaryParser`, 잠재/플레임/스타포스.

pub mod gear;
pub mod gear_prop;
pub mod gear_type;
pub mod item;
pub mod item_prop;
pub mod text;
pub mod tooltip;

pub use gear::{Gear, GearGrade};
pub use gear_prop::GearPropType;
pub use gear_type::GearType;
pub use item::{Item, ItemType};
pub use item_prop::{ItemCoreSpecType, ItemPropType, ItemSpecType};
