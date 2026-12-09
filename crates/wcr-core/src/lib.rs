//! 도메인 계층: CharaSim 모델, 툴팁 IR, 비교, 검색, 문자열 결합.
//!
//! # 경계 (불변식)
//!
//! 이 크레이트는 **GPU를 모른다**. 툴팁은 "레이아웃(IR)"과 "페인터 트레이트"로 나뉘고,
//! 실제 래스터화는 `wcr-render`가 맡는다. 덕분에 골든 이미지 테스트는 CPU로,
//! 앱은 GPU로 같은 문서를 그릴 수 있다.
//!
//! 의존성은 `wcr-wz` 하나뿐이다(`cargo xtask verify-arch`가 검사).
//!
//! # 문서
//!
//! * 기능 ID와 원본 C# 파일: `docs/feature-map.md` §5-B~C
//! * 진행 상태: `docs/progress.md`

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod anim;
pub mod chara;
pub mod compare;
pub mod error;
pub mod export;
pub mod map;
pub mod query;
pub mod string_linker;
pub mod summary;
pub mod text;
pub mod tooltip;

pub use compare::{Difference, DifferenceKind, diff};
pub use error::{CoreError, Result};
pub use export::{
    AnimationError, AnimationFrame, PngError, XmlDumpOptions, dump_as_xml, encode_apng, encode_gif,
    encode_rgba8,
};
pub use map::{MapData, MapRect};
pub use query::{CompiledQuery, NodeQuery, QuerySpec, SearchHit, TextPattern, ValueKind};
pub use string_linker::StringLinker;
pub use tooltip::{Block, Color, Document, Span};
