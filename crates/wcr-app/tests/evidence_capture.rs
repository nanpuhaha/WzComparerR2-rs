//! 검증 증거 캡처(수동 실행 — `#[ignore]`).
//!
//! `verify-wzcomparerr2-rs` 스킬의 **Evidence** 단계가 부르는 도우미다. 실제 위젯을 사용자처럼
//! 눌러(트리 펼치기 → 캔버스 선택 → PNG 저장 → 사운드 저장) 상태·산출물을 한 폴더에 남긴다.
//! 게이트(`cargo test --workspace`)에서는 `#[ignore]`라 돌지 않는다.
//!
//! ```text
//! WCR_EVIDENCE_DIR=.verify-evidence/2026-12-04T120000Z \
//!   cargo test -p wcr-app --test evidence_capture -- --ignored --nocapture
//! ```
//!
//! 남기는 것: `state.txt`(상태 줄·트리 행), `tree_rows.txt`, `export/*.png`, `export/*.wav`,
//! `checks.txt`(PNG 시그니처·IHDR, WAV RIFF, 바이트 수). 증거 폴더는 cleanup 뒤에도 남긴다.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::WcrApp;
use wcr_wz::testkit;

/// 증거 폴더. 상대 경로는 **저장소 루트** 기준으로 풀린다(`cargo test`의 작업 폴더는 크레이트다).
fn evidence_dir() -> PathBuf {
    let raw = std::env::var("WCR_EVIDENCE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(".verify-evidence/latest"));
    if raw.is_absolute() {
        raw
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(raw)
    }
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("증거 폴더");
    }
    std::fs::write(path, text).expect("증거 쓰기");
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
#[ignore = "증거 캡처: WCR_EVIDENCE_DIR에 로그·PNG·WAV를 남긴다"]
fn capture_tree_and_export_evidence() {
    let evidence = evidence_dir();
    std::fs::create_dir_all(&evidence).expect("증거 폴더");

    // 합성 픽스처(게임 자산 아님) — 임시 폴더에 쓰고 끝나면 지운다.
    let fixture_dir = std::env::temp_dir().join(format!(
        "wcr-evidence-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default()
    ));
    std::fs::create_dir_all(&fixture_dir).expect("임시 폴더");
    let wz = fixture_dir.join(testkit::WZ_FILE_NAME);
    std::fs::write(&wz, testkit::sample_wz_bytes()).expect("픽스처 쓰기");

    // 사용자 상태를 건드리지 않는다: demo는 설정 파일을 읽지도 쓰지도 않고,
    // 내보내기 폴더는 증거 폴더 안으로 돌린다.
    let mut app = WcrApp::demo();
    app.open_path(&wz).expect("픽스처 열기");
    app.state_mut().export_dir = evidence.join("export");

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1400.0, 1200.0))
        .allow_missing_glyphs()
        .with_accessibility_check(false)
        .build_ui_state(|ui, app: &mut WcrApp| app.ui_all(ui), app);
    harness.run();

    let mut log = String::new();
    log.push_str(&format!("문서: {}\n", harness.state().status()));

    // 1) 트리: 이미지 행 펼치기 (사용자가 누르는 그 버튼)
    harness.get_by_label("Mob.img 펼치기").click();
    harness.run();
    let rows: Vec<String> = harness
        .state()
        .state()
        .tree
        .rows()
        .iter()
        .map(|row| format!("{}{} [{}]", "  ".repeat(row.depth), row.label, row.badge))
        .collect();
    write(&evidence.join("tree_rows.txt"), &rows.join("\n"));
    log.push_str(&format!(
        "트리 펼친 뒤: 상태=`{}` · 행 {}개\n",
        harness.state().status(),
        rows.len()
    ));
    log.push_str(&format!(
        "이미지 캐시: {:?}\n",
        harness.state().state().image_cache_stats()
    ));

    // 2) 캔버스 선택 → 미리보기 → PNG 저장
    harness.get_by_label("icon").click();
    harness.run();
    if let Some(preview) = harness.state().state().preview.as_ref() {
        log.push_str(&format!("미리보기: {}×{}\n", preview.width, preview.height));
    }
    harness.get_by_label("PNG로 저장").click();
    harness.run();
    log.push_str(&format!("PNG: {}\n", harness.state().status()));

    // 3) 사운드 선택 → WAV 저장 → 재생 상태
    harness.get_by_label("sfx").click();
    harness.run();
    log.push_str(&format!("사운드: {}\n", harness.state().status()));
    harness.get_by_label("사운드 내보내기").click();
    harness.run();
    log.push_str(&format!("WAV: {}\n", harness.state().status()));

    // 4) 산출물 지문(시그니처·헤더) — 파일 크기만 보지 않는다
    let mut checks = String::new();
    let exported = harness
        .state()
        .state()
        .export_dir
        .read_dir()
        .map(|entries| {
            let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
            paths.sort();
            paths
        })
        .unwrap_or_default();
    for path in exported {
        let bytes = std::fs::read(&path).expect("산출물 읽기");
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        checks.push_str(&format!("{name}: {}바이트\n", bytes.len()));
        checks.push_str(&format!(
            "  머리 16바이트: {}\n",
            hex(&bytes[..16.min(bytes.len())])
        ));
        if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            checks.push_str("  PNG 시그니처: OK\n");
            if bytes.len() >= 24 && &bytes[12..16] == b"IHDR" {
                let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
                let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
                checks.push_str(&format!("  IHDR: {width}×{height}\n"));
            }
        }
        if bytes.starts_with(b"RIFF") {
            checks.push_str("  WAV RIFF: OK\n");
        }
    }
    write(&evidence.join("checks.txt"), &checks);
    write(&evidence.join("state.txt"), &log);
    println!("증거: {}\n{log}\n{checks}", evidence.display());

    // 임시 픽스처만 지운다(증거 폴더는 남긴다).
    std::fs::remove_dir_all(&fixture_dir).ok();
}
