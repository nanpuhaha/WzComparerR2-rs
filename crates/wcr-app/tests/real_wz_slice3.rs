//! Slice 3 실데이터 검증(로컬 전용) — 대량 내보내기·비교·카탈로그.
//!
//! 게임 자산은 저장소에 없다. `WCR_REAL_WZ_DIR`가 있을 때만 돈다.
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_slice3 -- --ignored --nocapture
//! ```

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wcr_app::batch::BatchRequest;
use wcr_app::{AppState, BatchFilter, BatchSession, CatalogKind, CharaSimKind, CompareSide};
use wcr_core::string_linker::StringTable;

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

fn temp_output(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wcr-real-slice3-{}-{name}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    dir
}

/// 배치를 끝까지 돌린다.
fn run_batch(
    document: &Path,
    filter: BatchFilter,
    max_items: usize,
    output: &Path,
) -> wcr_app::batch::BatchDone {
    let session = BatchSession::spawn(BatchRequest {
        document: document.to_path_buf(),
        folder: String::new(),
        filter,
        output: output.to_path_buf(),
        max_items,
    })
    .expect("배치 시작");
    let deadline = Instant::now() + Duration::from_secs(900);
    loop {
        if let Some(result) = session.poll() {
            return result.expect("배치 실패");
        }
        assert!(Instant::now() < deadline, "배치가 15분 안에 끝나지 않았다");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn count_pngs(dir: &Path) -> usize {
    let mut count = 0;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_pngs(&path);
        } else if path.extension().is_some_and(|ext| ext == "png") {
            count += 1;
        }
    }
    count
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_character_cap_batch_has_no_errors() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let document = root.join("Character").join("Cap").join("Cap.wz");
    if !document.is_file() {
        println!("{} 없음 — 건너뛴다", document.display());
        return;
    }
    let output = temp_output("cap");
    let done = run_batch(&document, BatchFilter::Gear, 120, &output);
    println!(
        "Cap: 저장 {}건 · 오류 {}건 · 건너뜀 {}건 · {}ms",
        done.written, done.error_count, done.skipped, done.elapsed_ms
    );
    for error in done.errors.iter().take(5) {
        println!("  오류: {error}");
    }
    assert!(done.written > 0, "카드가 하나도 저장되지 않았다");
    assert_eq!(done.error_count, 0, "오류: {:?}", done.errors);
    assert_eq!(count_pngs(&output), done.written);
    std::fs::remove_dir_all(&output).ok();
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_item_special_batch_has_no_errors() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let document = root.join("Item").join("Special").join("Special.wz");
    if !document.is_file() {
        println!("{} 없음 — 건너뛴다", document.display());
        return;
    }
    let output = temp_output("special");
    let done = run_batch(&document, BatchFilter::Item, 120, &output);
    println!(
        "Special: 저장 {}건 · 오류 {}건 · 건너뜀 {}건 · {}ms",
        done.written, done.error_count, done.skipped, done.elapsed_ms
    );
    for error in done.errors.iter().take(5) {
        println!("  오류: {error}");
    }
    assert!(done.written > 0, "카드가 하나도 저장되지 않았다");
    assert_eq!(done.error_count, 0, "오류: {:?}", done.errors);
    std::fs::remove_dir_all(&output).ok();
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_mob_ms_batch_has_no_errors() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let document = root.join("MobMs").join("Mob_00000.ms");
    if !document.is_file() {
        println!("{} 없음 — 건너뛴다", document.display());
        return;
    }
    let output = temp_output("mob");
    let done = run_batch(&document, BatchFilter::Mob, 120, &output);
    println!(
        "Mob_00000.ms: 저장 {}건 · 오류 {}건 · 건너뜀 {}건 · {}ms",
        done.written, done.error_count, done.skipped, done.elapsed_ms
    );
    for error in done.errors.iter().take(5) {
        println!("  오류: {error}");
    }
    assert!(done.written > 0, "카드가 하나도 저장되지 않았다");
    assert_eq!(done.error_count, 0, "오류: {:?}", done.errors);
    std::fs::remove_dir_all(&output).ok();
}

fn wait_for_linker(state: &mut AppState, path: &Path) {
    state.charsim.ensure_linker(path);
    let deadline = Instant::now() + Duration::from_secs(120);
    while state.charsim.linker_loading() && Instant::now() < deadline {
        state.charsim.poll_linker();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        !state.charsim.linker_loading(),
        "문자열 사전이 준비되지 않았다: {:?}",
        state.charsim.linker_error
    );
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_cap_gears_compare_and_catalog_work() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let document = root.join("Character").join("Cap").join("Cap.wz");
    if !document.is_file() {
        println!("{} 없음 — 건너뛴다", document.display());
        return;
    }
    let mut state = AppState::empty();
    state.open_path(&document).expect("Cap.wz 열기");
    wait_for_linker(&mut state, &document);
    state.set_catalog_kind(CatalogKind::Gear);
    state.refresh_catalog();
    println!("카탈로그: {}", state.catalog.status);
    assert!(!state.catalog.entries.is_empty(), "카탈로그가 비었다");

    // 문서에 실제로 있는 장비 두 개를 찾아 A/B로 고정한다.
    let candidates: Vec<i32> = state
        .charsim
        .linker
        .iter_table(StringTable::Eqp)
        .map(|(id, _)| id)
        .filter(|id| (1_000_000..1_100_000).contains(id))
        .take(200)
        .collect();
    let mut ids: Vec<i32> = Vec::new();
    for id in candidates {
        if state.catalog_jump(CharaSimKind::Gear, id).is_ok() {
            ids.push(id);
        }
        if ids.len() >= 20 {
            break;
        }
    }
    assert!(ids.len() >= 2, "Cap 두 개를 찾지 못했다");
    state.compare_capture(CompareSide::Left).expect("A 고정");
    let context = egui::Context::default();
    let mut shown = None;
    for id in ids.iter().skip(1) {
        state
            .catalog_jump(CharaSimKind::Gear, *id)
            .expect("다음 장비로 이동");
        state.compare_capture(CompareSide::Right).expect("B 고정");
        state.refresh_compare(&context);
        assert!(
            state.easycompare.error.is_none(),
            "비교 오류: {:?}",
            state.easycompare.error
        );
        let Some(diff) = state.easycompare.diff.clone() else {
            continue;
        };
        if !diff.is_empty() {
            println!("비교 {} vs {}: {}", ids[0], id, diff.summary_line());
            println!("{}", diff.plain_text());
            shown = Some(diff);
            break;
        }
    }
    let diff = shown.expect("통계가 다른 Cap 두 개를 찾지 못했다");
    assert!(!diff.is_empty());
    assert!(state.easycompare.preview.is_some(), "비교 패널이 없다");
    assert!(!diff.is_empty(), "다른 장비인데 차이가 없다");
}
