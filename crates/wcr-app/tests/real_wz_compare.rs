//! 실제 WZ 세트 비교·리포트 검증 (저장소 밖 데이터, 있을 때만).
//!
//! `WCR_REAL_WZ_DIR`가 없으면 즉시 반환한다 — 통과를 "실데이터 확인"으로 읽지 않는다.
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_compare -- --ignored --nocapture
//! ```

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::PathBuf;
use std::time::Instant;

use wcr_app::Document;
use wcr_app::compare::{CompareSettings, ReportRequest, compare_documents, compare_image_contents};
use wcr_core::compare::tree::PngComparison;

fn real_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("WCR_REAL_WZ_DIR")?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

fn open(relative: &str) -> Option<(String, Document)> {
    let root = real_dir()?;
    let path = root.join(relative);
    if !path.exists() {
        println!("건너뜀: {} 없음", path.display());
        return None;
    }
    let started = Instant::now();
    let document = Document::open(&path).expect("실제 WZ 열기");
    println!(
        "열기: {relative} · {} 노드 · {}ms",
        document.root().node_count(),
        started.elapsed().as_millis()
    );
    Some((relative.to_owned(), document))
}

#[test]
#[ignore = "실제 WZ 세트가 필요하다(WCR_REAL_WZ_DIR)"]
fn real_wz_compares_with_itself_without_false_differences() {
    for relative in [
        "Character/Cap/Cap.wz",
        "Item/Etc/Etc.wz",
        "String/String.wz",
    ] {
        let Some((name, document)) = open(relative) else {
            continue;
        };
        let started = Instant::now();
        let result = compare_documents(&document, &document, &CompareSettings::default());
        println!(
            "자기 비교: {name} · 차이 {}건 · 오류 {}건 · {}ms",
            result.differences.len(),
            result.errors.len(),
            started.elapsed().as_millis()
        );
        assert!(
            result.differences.is_empty(),
            "{name} 자기 비교에서 차이가 나왔다: {:?}",
            &result.differences[..result.differences.len().min(5)]
        );
    }
}

#[test]
#[ignore = "실제 WZ 세트가 필요하다(WCR_REAL_WZ_DIR)"]
fn real_wz_pixel_mode_compares_an_image_with_itself() {
    let Some((_, document)) = open("Character/Cap/Cap.wz") else {
        return;
    };
    let image_name = document
        .root()
        .children
        .iter()
        .find(|child| {
            child.name.ends_with(".img") && child.name.starts_with(|c: char| c.is_ascii_digit())
        })
        .map(|child| child.name.clone())
        .expect("숫자 .img");
    let settings = CompareSettings {
        // 실제 캔버스는 BC7·DXT 등이라 픽셀 해제까지 돈다.
        png: PngComparison::Pixel,
        ..CompareSettings::default()
    };
    let started = Instant::now();
    let result = compare_image_contents(&document, &document, &image_name, &settings)
        .expect("이미지 내부 비교");
    println!(
        "이미지 자기 비교(픽셀): {image_name} · 차이 {}건 · 오류 {}건 · {}ms",
        result.differences.len(),
        result.errors.len(),
        started.elapsed().as_millis()
    );
    assert!(
        result.differences.is_empty(),
        "자기 비교에서 차이가 나왔다: {:?}",
        &result.differences[..result.differences.len().min(5)]
    );
}

#[test]
#[ignore = "실제 WZ 세트가 필요하다(WCR_REAL_WZ_DIR)"]
fn real_wz_animation_export_writes_gif_and_apng() {
    let Some((_, mut document)) = open("MobMs/Mob_00000.ms") else {
        return;
    };
    // `.ms`는 `Mob/<ID>.img` 평면 목록이라 앞쪽 이미지부터 `stand`가 있는 것을 고른다.
    let candidates: Vec<(wcr_app::NodePath, String)> = document
        .root()
        .children
        .iter()
        .enumerate()
        .flat_map(|(dir_index, dir)| {
            dir.children
                .iter()
                .enumerate()
                .take(200)
                .map(move |(image_index, image_node)| {
                    (
                        wcr_app::NodePath::root()
                            .join(dir_index, dir.name.clone())
                            .join(image_index, image_node.name.clone()),
                        image_node.name.clone(),
                    )
                })
        })
        .collect();
    let mut found = None;
    'outer: for (path, image_name) in candidates {
        {
            let Ok(image) = document.open_image_for(&path) else {
                continue;
            };
            if let Some(stand_index) = image
                .root
                .children
                .iter()
                .position(|child| child.name == "stand" && child.children.len() >= 2)
            {
                found = Some((path, stand_index, image_name));
                break 'outer;
            }
        }
    }
    let Some((image_path, stand_index, image_name)) = found else {
        println!("건너뜀: stand 프레임이 있는 이미지가 없다");
        return;
    };
    let stand = image_path.join(stand_index, "stand".to_owned());
    let mut state = wcr_app::AppState::empty();
    state.document = Some(document);
    state.export_dir = std::env::temp_dir().join(format!("wcr-real-anim-{}", std::process::id()));
    state.selected = Some(stand);
    let started = Instant::now();
    let gif = state
        .export_selected_animation(wcr_app::AnimationFormat::Gif)
        .expect("GIF 저장");
    let apng = state
        .export_selected_animation(wcr_app::AnimationFormat::Apng)
        .expect("APNG 저장");
    println!(
        "애니메이션: {image_name}/stand · {} · 경과 {}ms",
        state.status,
        started.elapsed().as_millis()
    );
    let gif_bytes = std::fs::read(&gif).expect("GIF");
    assert_eq!(&gif_bytes[..6], b"GIF89a");
    let apng_bytes = std::fs::read(&apng).expect("APNG");
    let info = wcr_core::export::decode_apng(&apng_bytes).expect("APNG 해석");
    println!(
        "APNG 프레임 {} · 지연 {:?}",
        info.frames.len(),
        info.frames.iter().map(|f| f.1).collect::<Vec<_>>()
    );
    assert!(info.frames.len() >= 2);
    let _ = std::fs::remove_dir_all(&state.export_dir);
}

#[test]
#[ignore = "실제 WZ 세트가 필요하다(WCR_REAL_WZ_DIR)"]
fn real_wz_xml_dump_uses_original_tags() {
    let Some((_, document)) = open("Character/Cap/Cap.wz") else {
        return;
    };
    let image_index = document
        .root()
        .children
        .iter()
        .position(|child| {
            child.name.ends_with(".img") && child.name.starts_with(|c: char| c.is_ascii_digit())
        })
        .expect("숫자 .img");
    let image_name = document.root().children[image_index].name.clone();
    let path = wcr_app::NodePath::root().join(image_index, image_name.clone());
    let mut state = wcr_app::AppState::empty();
    state.document = Some(document);
    state.export_dir = std::env::temp_dir().join(format!("wcr-real-xml-{}", std::process::id()));
    state.selected = Some(path);
    let started = Instant::now();
    let written = state.export_selected_xml().expect("XML 저장");
    let xml = std::fs::read_to_string(&written).expect("XML 읽기");
    println!(
        "XML 덤프: {image_name} · {}바이트 · {}ms",
        xml.len(),
        started.elapsed().as_millis()
    );
    assert!(xml.starts_with("<?xml version=\"1.0\""), "{xml:.200}");
    assert!(
        xml.contains(&format!("<dir name=\"{image_name}\">")),
        "루트 태그"
    );
    assert!(xml.contains("<png name="), "png 태그");
    assert!(xml.contains(" value=\""), "base64 값");
    let _ = std::fs::remove_dir_all(&state.export_dir);
}

#[test]
#[ignore = "실제 WZ 세트가 필요하다(WCR_REAL_WZ_DIR)"]
fn real_wz_report_dumps_added_images_with_real_canvas_pngs() {
    let Some((_, new_document)) = open("Item/Etc/Etc.wz") else {
        return;
    };
    let Some((_, old_document)) = open("Item/Special/Special.wz") else {
        return;
    };
    let settings = CompareSettings {
        report_png: true,
        report_added: true,
        report_removed: true,
        ..CompareSettings::default()
    };
    let output = std::env::temp_dir().join(format!("wcr-real-dump-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&output);
    let request = ReportRequest {
        new_path: new_document.path().to_path_buf(),
        old_path: old_document.path().to_path_buf(),
        title: "Etc".to_owned(),
        settings,
        output: output.clone(),
        timestamp: "2025-01-02 03:04:05".to_owned(),
    };
    let mut job = wcr_app::ReportJob::spawn(request);
    let started = Instant::now();
    let done = loop {
        if let Some(result) = job.poll() {
            break result.expect("리포트");
        }
        if started.elapsed().as_secs() > 180 {
            job.request_cancel();
            panic!("리포트가 180초 안에 끝나지 않았다: {}", job.progress_text());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    println!(
        "추가/제거 덤프 리포트: 파일 {}개 · 경고 {}건 · {}ms",
        done.files.len(),
        done.warnings.len(),
        done.elapsed_ms
    );
    let page = std::fs::read_to_string(output.join("Etc.html")).expect("Etc.html");
    assert!(page.contains("돌아가기"), "노드 표가 없다");
    let pngs: Vec<_> = std::fs::read_dir(output.join("Etc_files"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| {
                    entry
                        .path()
                        .extension()
                        .is_some_and(|extension| extension == "png")
                })
                .collect()
        })
        .unwrap_or_default();
    println!("캔버스 PNG {}개", pngs.len());
    assert!(!pngs.is_empty(), "실제 캔버스 PNG가 하나도 없다");
    let bytes = std::fs::read(pngs[0].path()).expect("PNG");
    assert_eq!(&bytes[..8], &wcr_core::export::PNG_SIGNATURE);
    let _ = std::fs::remove_dir_all(&output);
}

#[test]
#[ignore = "실제 WZ 세트가 필요하다(WCR_REAL_WZ_DIR)"]
fn real_wz_pair_report_runs_end_to_end() {
    let Some((name, new_document)) = open("Character/Cap/Cap.wz") else {
        return;
    };
    let Some((_, old_document)) = open("Character/Coat/Coat.wz") else {
        return;
    };
    let settings = CompareSettings::default();
    let started = Instant::now();
    let result = compare_documents(&new_document, &old_document, &settings);
    println!(
        "서로 다른 세트 비교: {name} ↔ Coat.wz · 변경 {} · 추가 {} · 제거 {} · 오류 {} · {}ms",
        result
            .differences
            .iter()
            .filter(|d| matches!(d.kind, wcr_core::DifferenceKind::Changed))
            .count(),
        result
            .differences
            .iter()
            .filter(|d| matches!(d.kind, wcr_core::DifferenceKind::Added))
            .count(),
        result
            .differences
            .iter()
            .filter(|d| matches!(d.kind, wcr_core::DifferenceKind::Removed))
            .count(),
        result.errors.len(),
        started.elapsed().as_millis()
    );
    assert!(
        !result.differences.is_empty(),
        "서로 다른 세트인데 차이가 없다"
    );

    // 리포트 워커를 돌려 실제 폴더가 만들어지는지 본다(이미지 표는 바뀐 이미지 수만큼).
    let output = std::env::temp_dir().join(format!("wcr-real-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&output);
    let request = ReportRequest {
        new_path: new_document.path().to_path_buf(),
        old_path: old_document.path().to_path_buf(),
        title: "Cap".to_owned(),
        settings,
        output: output.clone(),
        timestamp: "2025-01-02 03:04:05".to_owned(),
    };
    let mut job = wcr_app::ReportJob::spawn(request);
    let started = Instant::now();
    let done = loop {
        if let Some(result) = job.poll() {
            break result.expect("리포트");
        }
        if started.elapsed().as_secs() > 120 {
            job.request_cancel();
            panic!("리포트가 120초 안에 끝나지 않았다: {}", job.progress_text());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    println!(
        "리포트: 변경 {} · 추가 {} · 제거 {} · 파일 {}개 · 경고 {}건 · {}ms",
        done.changed,
        done.added,
        done.removed,
        done.files.len(),
        done.warnings.len(),
        done.elapsed_ms
    );
    let index = std::fs::read_to_string(output.join("index.html")).expect("index.html");
    assert!(index.contains("Cap.html"), "{index}");
    assert!(output.join("Cap.html").exists());
    let _ = std::fs::remove_dir_all(&output);
}
