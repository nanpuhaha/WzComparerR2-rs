//! 검색 결과 내보내기 골든(`golden/search/`).
//!
//! 원본 `WzQueryControl`의 txt/json/xml 저장과 같은 모양인지 **바이트로** 고정한다.
//! 골든을 다시 만들려면:
//!
//! ```text
//! WCR_UPDATE_GOLDEN=1 cargo test -p wcr-core --test golden_search
//! cargo xtask verify-golden --update
//! ```

// 테스트 코드다: 실패는 panic으로, 다시 만들기는 표준출력으로 알린다.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::PathBuf;

use wcr_core::export::search::{SearchExport, to_json, to_txt, to_xml};
use wcr_core::query::SearchHit;

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/search")
}

fn fixture() -> SearchExport {
    SearchExport::new(
        "String.wz",
        "이름 포함 \"달팽\" · 값 종류 전체 · 이미지 내부 포함",
        vec![
            SearchHit {
                name_path: "Mob.img/100100".to_owned(),
                indices: vec![0, 0],
                type_name: "string".to_owned(),
                value: "달팽이".to_owned(),
            },
            SearchHit {
                name_path: "Mob.img/100101".to_owned(),
                indices: vec![0, 1],
                type_name: "string".to_owned(),
                value: "파란 달팽이".to_owned(),
            },
        ],
    )
}

fn check(name: &str, actual: String) {
    let dir = golden_dir();
    let path = dir.join(name);
    if std::env::var("WCR_UPDATE_GOLDEN").is_ok() {
        std::fs::create_dir_all(&dir).expect("golden dir");
        std::fs::write(&path, &actual).expect("golden write");
        println!("골든 갱신: {}", path.display());
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}를 읽지 못했다: {error}", path.display()));
    assert_eq!(actual, expected, "{name}이 골든과 다르다");
}

#[test]
fn search_export_matches_golden() {
    let export = fixture();
    check("hits.txt", to_txt(&export));
    check("hits.json", to_json(&export));
    check("hits.xml", to_xml(&export));
}
