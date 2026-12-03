//! 내보내기(EXP): PNG·XML·GIF 등 원본 `MainForm`의 저장 기능.
//!
//! 지금은 PNG(EXP-02)만 있다. 파일 이름 규칙은 `wcr-app`이 정하고, 여기서는 **바이트**만
//! 만든다(디스크를 모르는 계층 유지).

pub mod png;

pub use png::{PngError, encode_rgba8};
