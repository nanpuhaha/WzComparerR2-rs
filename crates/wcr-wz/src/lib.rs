//! WZ / `.ms` / `.img` 컨테이너 파서 (순수 Rust).
//!
//! # 경계 (불변식)
//!
//! 이 크레이트는 **GUI·렌더러 의존성이 없어야 한다**. `egui`, `wgpu`, `eframe`을 쓰지 않고,
//! 텍스처는 "디코드된 픽셀 버퍼"까지만 다룬다. 이 규칙은 문서가 아니라
//! `cargo xtask verify-arch`가 매니페스트와 소스를 직접 스캔해 기계적으로 강제한다.
//!
//! # 이식 원본
//!
//! `WzComparerR2.WzLib`(C#). 기능 ID와 대응 파일은 `docs/feature-map.md` §5-A를 따른다.
//!
//! # 현재 상태
//!
//! 스타터 뼈대다. 헤더 파싱·노드 모델·텍스처 크기 계산만 실제로 동작하고,
//! 나머지는 명시적인 [`WzError::Unsupported`] 반환 지점(TODO)으로 남아 있다.
//! 조용히 틀린 값을 돌려주는 스텁은 두지 않는다.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod container;
pub mod crypto;
pub mod error;
pub mod image;
pub mod ms;
pub mod node;
pub mod texture;

pub use container::{PackageKind, WzHeader, WzPackage};
pub use error::{Result, WzError};
pub use node::{WzNode, WzValue};
