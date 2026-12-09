//! 내보내기(EXP): PNG·XML·GIF/APNG 등 원본 `MainForm`의 저장 기능.
//!
//! * PNG(EXP-02) — [`png::encode_rgba8`]
//! * XML 덤프(EXP-01) — [`xml::dump_as_xml`]
//! * GIF/APNG(EXP-03) — [`gif::encode_gif`]·[`apng::encode_apng`]
//! * 검색 결과 TXT/JSON/XML(SRCH-02) — [`search`]
//! * MD5(리포트 파일 이름) — [`md5`]
//!
//! 파일 이름 규칙은 `wcr-app`이 정하고, 여기서는 **바이트·문자열**만 만든다(디스크를 모르는 계층 유지).

pub mod apng;
pub mod frame;
pub mod gif;
pub mod md5;
pub mod png;
pub mod search;
pub mod xml;

pub use apng::{ApngInfo, decode_apng, encode_apng, encode_apng_with_loops};
pub use frame::{AnimationError, AnimationFrame};
pub use gif::{GIF_SIGNATURE, encode_gif, encode_gif_with_loops, lzw_encode};
pub use md5 as md5_hash;
pub use png::{PNG_SIGNATURE, PngError, encode_rgba8};
pub use search::{
    SearchExport, to_json as search_to_json, to_txt as search_to_txt, to_xml as search_to_xml,
};
pub use xml::{NoBinary, XmlBinarySource, XmlDumpOptions, base64_encode, dump_as_xml};
