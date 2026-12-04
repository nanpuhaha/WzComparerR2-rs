//! 내보내기(EXP): PNG·XML·GIF 등 원본 `MainForm`의 저장 기능.
//!
//! 지금은 PNG(EXP-02)와 검색 결과 TXT/JSON/XML(SRCH-02)이 있다. 파일 이름 규칙은
//! `wcr-app`이 정하고, 여기서는 **바이트·문자열**만 만든다(디스크를 모르는 계층 유지).

pub mod png;
pub mod search;

pub use png::{PNG_SIGNATURE, PngError, encode_rgba8};
pub use search::{
    SearchExport, to_json as search_to_json, to_txt as search_to_txt, to_xml as search_to_xml,
};
