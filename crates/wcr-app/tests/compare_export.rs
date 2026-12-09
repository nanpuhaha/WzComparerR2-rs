//! 비교·내보내기 통합 테스트 (CMP-01~03 · EXP-01 · EXP-03).
//!
//! 합성 WZ 두 벌을 **파일로 써서** 사용자가 하는 순서대로 구동한다:
//! 문서 열기 → 구버전 경로에 A 넣고 `A 열기` → `비교 실행` → 차이 확인 → `HTML 리포트 내보내기`.
//! XML 덤프·GIF/APNG 저장도 뷰어 버튼으로 누른다.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::{AppState, NodePath};
use wcr_core::compare::tree::PngComparison;
use wcr_wz::testkit;

/// 임시 폴더(테스트가 끝나면 지운다).
struct TempDir {
    dir: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "wcr-compare-{name}-{}-{sequence}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        Self { dir }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.join(name);
        std::fs::write(&path, bytes).expect("픽스처 쓰기");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn pair() -> (TempDir, PathBuf, PathBuf) {
    let dir = TempDir::new("pair");
    let (new_bytes, old_bytes) = testkit::sample_compare_pair_bytes();
    let new_path = dir.write("Cap.wz", &new_bytes);
    let old_path = dir.write("Cap_old.wz", &old_bytes);
    (dir, new_path, old_path)
}

fn harness(state: AppState) -> Harness<'static, AppState> {
    Harness::builder()
        .with_size(egui::vec2(1000.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::compare::show(ui, state),
            state,
        )
}

fn state_with_pair(new_path: &std::path::Path, old_path: &std::path::Path) -> AppState {
    let mut state = AppState::empty();
    state.open_path(new_path).expect("신버전 열기");
    state.compare.old_path_input = old_path.display().to_string();
    state
}

#[test]
fn comparing_two_real_documents_lists_the_expected_differences() {
    let (_dir, new_path, old_path) = pair();
    let mut app = harness(state_with_pair(&new_path, &old_path));

    app.run();
    app.get_by_label("A 열기").click();
    app.run();
    assert!(
        app.state().compare.old.is_some(),
        "구버전 문서가 열려야 한다: {:?}",
        app.state().compare.old_error
    );

    app.get_by_label("차이 계산").click();
    app.run();

    let state = app.state();
    let result = state.compare.result.as_ref().expect("비교 결과");
    let paths: Vec<(&str, &str)> = result
        .differences
        .iter()
        .map(|difference| (difference.path.as_str(), difference.kind.label()))
        .collect();

    // 값 변경 — 이미지 노드 자체가 바뀐다(크기·체크섬).
    assert!(
        paths.contains(&("Mob.img", "changed")),
        "Mob.img 변경: {paths:?}"
    );
    // 추가·제거된 이미지.
    assert!(
        paths.contains(&("Added.img", "added")),
        "Added.img 추가: {paths:?}"
    );
    assert!(
        paths.contains(&("Removed.img", "removed")),
        "Removed.img 제거: {paths:?}"
    );
    // 이미지 노드는 크기·체크섬으로 비교하므로 픽셀이 다르면 컨테이너 수준에서 잡힌다.
    assert!(
        paths.contains(&("Icon.img", "changed")),
        "Icon.img 변경: {paths:?}"
    );
    assert!(
        state.compare.status.contains("비교 완료"),
        "{}",
        state.compare.status
    );
}

#[test]
fn pixel_mode_detects_a_canvas_with_equal_length_but_different_pixels() {
    let (_dir, new_path, old_path) = pair();
    let mut state = state_with_pair(&new_path, &old_path);
    state.open_compare_old().expect("구버전 열기");

    // 이미지 **안쪽** 비교 — 같은 크기·같은 압축 길이, 픽셀만 다르다.
    let mut settings = wcr_app::CompareSettings {
        png: PngComparison::SizeAndDataLength,
        ..wcr_app::CompareSettings::default()
    };
    let by_length = wcr_app::compare::compare_image_contents(
        state.document.as_ref().expect("신버전"),
        state.compare.old.as_ref().expect("구버전"),
        "Icon.img",
        &settings,
    )
    .expect("이미지 비교");
    assert!(
        by_length.differences.is_empty(),
        "데이터 길이 모드에서는 픽셀 차이를 보지 않는다: {:?}",
        by_length.differences
    );

    settings.png = PngComparison::Pixel;
    let by_pixel = wcr_app::compare::compare_image_contents(
        state.document.as_ref().expect("신버전"),
        state.compare.old.as_ref().expect("구버전"),
        "Icon.img",
        &settings,
    )
    .expect("이미지 비교");
    assert!(
        by_pixel
            .differences
            .iter()
            .any(|difference| difference.path == "icon"),
        "픽셀 모드에서 icon이 잡혀야 한다: {:?}",
        by_pixel.differences
    );
}

/// 픽셀 모드에서 `_outlink`가 **그림으로 바뀐** 경우: 그림이 같으면 차이가 아니다(원본
/// `WzFileComparer.CompareSortedNodes`의 "图片转化为link"/"link恢复为图片" 분기).
#[test]
fn pixel_mode_follows_outlinks_instead_of_reporting_a_false_change() {
    use wcr_app::compare::{CompareSettings, compare_image_contents};

    let dir = TempDir::new("outlink");
    let (new_bytes, old_bytes) = testkit::sample_outlink_vs_canvas_pair_bytes();
    let new_path = dir.write("Character.wz", &new_bytes);
    let old_path = dir.write("Character_old.wz", &old_bytes);
    let new_document = wcr_app::Document::open(&new_path).expect("신버전");
    let old_document = wcr_app::Document::open(&old_path).expect("구버전");

    for mode in [PngComparison::Pixel, PngComparison::SizeAndDataLength] {
        let settings = CompareSettings {
            png: mode,
            ..CompareSettings::default()
        };
        let result = compare_image_contents(&new_document, &old_document, "0100.img", &settings)
            .expect("이미지 비교");
        assert!(
            result.errors.is_empty(),
            "{mode:?}에서 링크 그림을 읽지 못했다: {:?}",
            result.errors
        );
        assert!(
            !result
                .differences
                .iter()
                .any(|difference| difference.path == "info/icon"),
            "{mode:?}에서 같은 그림이 차이로 나왔다: {:?}",
            result.differences
        );
    }
}

/// 실제 배포본처럼 아이콘이 옆 `_Canvas` 세트로 떨어진 경우, 리포트가 **실제 아이콘**을 `(link)`로
/// 보여 줘야 한다(원본 `PluginManager.FindWz` — `_outlink`는 DATA 루트 기준이다).
#[test]
fn report_resolves_outlinks_from_the_sibling_canvas_set() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    use wcr_app::compare::{DocumentReport, ImageCache};
    use wcr_core::compare::report::{NodeAddress, ReportContent};
    use wcr_core::compare::tree::{NodeValue, Side};

    let dir = TempDir::new("canvas-set");
    // DATA 모양: `String/String.wz`(루트 표식) + `Character/Cap/Cap.wz` + `Character/Cap/_Canvas/_Canvas.wz`
    let data = dir.dir.join("DATA");
    std::fs::create_dir_all(data.join("String")).expect("String");
    std::fs::create_dir_all(data.join("Character/Cap/_Canvas")).expect("Cap");
    std::fs::write(data.join("String/String.wz"), b"x").expect("String.wz");
    std::fs::write(
        data.join("Character/Cap/Cap.wz"),
        testkit::sample_gear_wz_bytes(),
    )
    .expect("Cap.wz");
    std::fs::write(
        data.join("Character/Cap/_Canvas/_Canvas.wz"),
        testkit::sample_canvas_wz_bytes(),
    )
    .expect("_Canvas.wz");

    let document = wcr_app::Document::open(&data.join("Character/Cap/Cap.wz")).expect("문서 열기");
    let mut content = DocumentReport {
        new_document: &document,
        old_document: &document,
        settings: wcr_app::CompareSettings::default(),
        cache: ImageCache::default(),
        cancel: Arc::new(AtomicBool::new(false)),
        progress: Arc::new(AtomicUsize::new(0)),
    };
    let at = NodeAddress {
        path: "info/iconRaw".to_owned(),
        indices: vec![0, 0],
    };
    let linked = content.linked_value(Some("01002002.img"), Side::New, &at);
    let (url, value, png) = linked.expect("_outlink를 옆 _Canvas 세트에서 해석해야 한다");
    assert_eq!(url, "Character/Cap/_Canvas/01002002.img/info/iconRaw");
    let NodeValue::Canvas(canvas) = value else {
        panic!("캔버스가 아니다: {value:?}");
    };
    assert_eq!(
        (canvas.width, canvas.height),
        (2, 2),
        "1×1 자리표시자가 아니라 실제 아이콘"
    );
    let png = png.expect("리포트용 아이콘 PNG");
    assert_eq!(&png[..8], &wcr_core::export::PNG_SIGNATURE);

    // M6b 회귀 — 사용자가 링크 해석을 끄면 리포트도 링크를 풀지 않는다.
    let mut content = DocumentReport {
        new_document: &document,
        old_document: &document,
        settings: wcr_app::CompareSettings {
            resolve_links: false,
            ..wcr_app::CompareSettings::default()
        },
        cache: ImageCache::default(),
        cancel: Arc::new(AtomicBool::new(false)),
        progress: Arc::new(AtomicUsize::new(0)),
    };
    assert!(
        content
            .linked_value(Some("01002002.img"), Side::New, &at)
            .is_none(),
        "resolve_links=false인데 링크를 풀었다"
    );
}

/// B2 회귀 — 리포트 파일 경로가 출력 폴더 밖을 가리키면 쓰지 않는다(경로 탈출).
#[test]
fn write_report_refuses_paths_outside_the_output_folder() {
    use wcr_core::compare::report::ReportFile;

    let dir = TempDir::new("escape");
    let out = dir.dir.join("out");
    let escape = vec![ReportFile {
        path: "../escaped_page.html".to_owned(),
        bytes: b"<html></html>".to_vec(),
    }];
    let error = wcr_app::compare::write_report(&out, &escape).expect_err("폴더 밖 경로는 거절");
    assert!(error.contains("밖"), "{error}");
    assert!(!out.join("../escaped_page.html").exists());

    for path in ["/abs.html", "a\\b.html", "C:evil.html", "a/../b.html", ""] {
        let files = vec![ReportFile {
            path: path.to_owned(),
            bytes: b"x".to_vec(),
        }];
        assert!(
            wcr_app::compare::write_report(&out, &files).is_err(),
            "{path}가 통과했다"
        );
    }

    // 정상적인 하위 경로는 그대로 쓴다.
    let ok = vec![ReportFile {
        path: "Cap_files/_Canvas/a_new.png".to_owned(),
        bytes: vec![1, 2, 3],
    }];
    wcr_app::compare::write_report(&out, &ok).expect("정상 경로");
    assert!(out.join("Cap_files/_Canvas/a_new.png").is_file());
}

/// M6a 회귀 — 컨테이너 최상위 스킵 이름이 이미지 **안쪽** 비교로 새지 않는다.
#[test]
fn container_skip_names_do_not_leak_into_inner_image_diffs() {
    use std::collections::BTreeSet;

    let (_dir, new_path, old_path) = pair();
    let mut state = state_with_pair(&new_path, &old_path);
    state.open_compare_old().expect("구버전 열기");
    let settings = wcr_app::CompareSettings {
        skip: ["info".to_owned()].into_iter().collect::<BTreeSet<_>>(),
        ..wcr_app::CompareSettings::default()
    };
    let result = wcr_app::compare::compare_image_contents(
        state.document.as_ref().expect("신버전"),
        state.compare.old.as_ref().expect("구버전"),
        "Mob.img",
        &settings,
    )
    .expect("이미지 비교");
    assert!(
        result
            .differences
            .iter()
            .any(|difference| difference.path == "info/level"),
        "이미지 안 `info/level`이 스킵으로 빠졌다: {:?}",
        result.differences
    );
}

#[test]
fn report_button_builds_index_and_image_tables_with_png_files() {
    let (dir, new_path, old_path) = pair();
    let export_dir = dir.dir.join("out");
    let mut app = harness(state_with_pair(&new_path, &old_path));
    app.state_mut().export_dir = export_dir.clone();
    app.state_mut().compare.settings.png = PngComparison::Pixel;
    app.state_mut().compare.settings.report_png = true;

    app.run();
    app.get_by_label("A 열기").click();
    app.run();
    app.get_by_label("HTML 리포트 내보내기").click();

    // 워커가 끝날 때까지 프레임을 돌린다(최대 ~20초). `run`은 정착하지 않는 UI에서
    // 단계 상한에 걸리므로 `step`으로 한 프레임씩 돌린다.
    for _ in 0..400 {
        app.step();
        if !app.state().compare.report_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(
        !app.state().compare.report_running(),
        "리포트가 끝나야 한다: {}",
        app.state().compare.report_status
    );

    let report = app
        .state()
        .compare
        .last_report
        .clone()
        .expect("리포트 폴더");
    assert_eq!(
        report,
        export_dir.join(report.file_name().expect("폴더 이름"))
    );
    let index = std::fs::read_to_string(report.join("index.html")).expect("index.html");
    assert!(index.contains("Cap.html"), "{index}");
    assert!(index.contains("style.css"), "{index}");

    let page = std::fs::read_to_string(report.join("Cap.html")).expect("Cap.html");
    assert!(page.contains("m_0") && page.contains("a_0_0"), "{page}");
    assert!(page.contains("<img src=\"Cap_files/"), "{page}");
    // 픽셀 모드에서 Icon.img는 바뀐 이미지 표에 들어 있다.
    assert!(page.contains("Icon.img"), "{page}");

    let files_dir = report.join("Cap_files");
    let png_count = std::fs::read_dir(&files_dir)
        .expect("Cap_files")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "png")
        })
        .count();
    assert!(png_count >= 2, "PNG 파일 {png_count}개 — {page}");

    // 대표 PNG 하나는 실제 PNG 시그니처다.
    let first_png = std::fs::read_dir(&files_dir)
        .expect("Cap_files")
        .filter_map(Result::ok)
        .find(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
        .map(|entry| entry.path())
        .expect("PNG 하나");
    let bytes = std::fs::read(&first_png).expect("PNG 읽기");
    assert_eq!(&bytes[..8], &wcr_core::export::PNG_SIGNATURE);
}

#[test]
fn xml_export_from_the_viewer_writes_the_selected_image() {
    let (_dir, new_path, _old_path) = pair();
    let mut state = AppState::empty();
    state.open_path(&new_path).expect("문서 열기");
    // `Mob.img` 이미지 노드로 점프해 연다.
    let image_path = find_image_path(&mut state, "Mob.img").expect("Mob.img");
    state.jump_to(&image_path);
    state
        .document
        .as_mut()
        .expect("문서")
        .ensure_open(&image_path)
        .expect("이미지 열기");
    state.selected = Some(image_path);

    let path = state.export_selected_xml().expect("XML 저장");
    let xml = std::fs::read_to_string(&path).expect("XML 읽기");
    assert!(xml.starts_with("<?xml version=\"1.0\""), "{xml}");
    assert!(xml.contains("<dir name=\"Mob.img\">"), "{xml}");
    assert!(xml.contains("<string name=\"name\""), "{xml}");
    assert!(xml.contains("<dir name=\"info\">"), "{xml}");
}

#[test]
fn animation_export_writes_gif_and_apng_with_two_frames() {
    let dir = TempDir::new("animation");
    let path = dir.write("Mob.wz", &testkit::sample_animation_wz_bytes());
    let mut state = AppState::empty();
    state.open_path(&path).expect("문서 열기");
    state.export_dir = dir.dir.join("out");
    let image_path = find_image_path(&mut state, "0100100.img").expect("이미지");
    state.jump_to(&image_path);
    state
        .document
        .as_mut()
        .expect("문서")
        .ensure_open(&image_path)
        .expect("이미지 열기");

    // `stand` 디렉터리를 고른다(이미지 안 첫 자식).
    let stand_index = {
        let image = state
            .document
            .as_mut()
            .expect("문서")
            .open_image_for(&image_path)
            .expect("이미지 열기");
        image
            .root
            .children
            .iter()
            .position(|child| child.name == "stand")
            .expect("stand 노드")
    };
    let stand = image_path.join(stand_index, "stand".to_owned());
    state.selected = Some(stand);

    let gif = state
        .export_selected_animation(wcr_app::AnimationFormat::Gif)
        .expect("GIF 저장");
    let bytes = std::fs::read(&gif).expect("GIF 읽기");
    assert_eq!(&bytes[..6], b"GIF89a");
    assert_eq!(*bytes.last().expect("꼬리"), 0x3B);

    let apng = state
        .export_selected_animation(wcr_app::AnimationFormat::Apng)
        .expect("APNG 저장");
    let bytes = std::fs::read(&apng).expect("APNG 읽기");
    let info = wcr_core::export::decode_apng(&bytes).expect("APNG 해석");
    assert_eq!(info.frames.len(), 2);
    assert_eq!(info.frames[0].1, 100);
    assert_eq!(info.frames[1].1, 250);
}

/// Minor 4 회귀 — `Uol` 프레임과 `_inlink` 자리표시자 프레임도 실제 그림으로 합성한다.
#[test]
fn animation_export_follows_uol_and_inlink_frames() {
    let dir = TempDir::new("uol-animation");
    let path = dir.write("Mob.wz", &testkit::sample_uol_animation_wz_bytes());
    let mut state = AppState::empty();
    state.open_path(&path).expect("문서 열기");
    state.export_dir = dir.dir.join("out");
    let image_path = find_image_path(&mut state, "0100100.img").expect("이미지");
    state.jump_to(&image_path);
    state
        .document
        .as_mut()
        .expect("문서")
        .ensure_open(&image_path)
        .expect("이미지 열기");
    let stand_index = {
        let image = state
            .document
            .as_mut()
            .expect("문서")
            .open_image_for(&image_path)
            .expect("이미지 열기");
        image
            .root
            .children
            .iter()
            .position(|child| child.name == "stand")
            .expect("stand 노드")
    };
    state.selected = Some(image_path.join(stand_index, "stand".to_owned()));

    let apng = state
        .export_selected_animation(wcr_app::AnimationFormat::Apng)
        .expect("APNG 저장");
    let bytes = std::fs::read(&apng).expect("APNG 읽기");
    let info = wcr_core::export::decode_apng(&bytes).expect("APNG 해석");
    assert_eq!(info.frames.len(), 3, "Uol·_inlink 프레임이 빠졌다");
    // `stand/1`은 `../stand/0`의 Uol, `stand/2`는 `stand/0/canvas`의 _inlink다.
    assert_eq!(info.frames[1].0, info.frames[0].0, "Uol 프레임 픽셀");
    assert_eq!(info.frames[2].0, info.frames[0].0, "_inlink 프레임 픽셀");
    assert_eq!(info.frames[2].1, 120, "프레임 노드의 delay");
}

/// 문서 트리에서 이미지 노드 경로를 찾는다(이미지 열기 전이므로 컨테이너 수준에서).
fn find_image_path(state: &mut AppState, name: &str) -> Option<NodePath> {
    state.ensure_tree_rows();
    state
        .tree
        .rows()
        .iter()
        .find(|row| {
            row.path.last().is_some_and(|step| step.name == name)
                && state
                    .document
                    .as_ref()
                    .is_some_and(|document| document.is_image_node(&row.path))
        })
        .map(|row| row.path.clone())
}
