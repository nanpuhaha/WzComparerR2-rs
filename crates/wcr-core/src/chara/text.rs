//! 한국어 문구 — 원본 `ItemStringHelper.cs` 이식 (CHR-01/CHR-10 지원).
//!
//! 툴팁의 **글자**는 [`crate::chara::item_string`]에서만 만든다. 이 모듈은 Slice 1부터 쓰던 경로
//! (`crate::chara::text::gear_prop_string` 등)를 그대로 두기 위한 재수출이다 — 원본 26개 static을
//! 모두 옮긴 본문은 [`crate::chara::item_string`]에 있다.

pub use crate::chara::item_string::{
    SignFlag, attack_speed_string, gear_prop_string, gear_type_text, job_name, job_requirement_text,
};
