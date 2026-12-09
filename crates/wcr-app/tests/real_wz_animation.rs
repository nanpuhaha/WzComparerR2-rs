//! ANI-01/02/04 실데이터 검증(로컬 전용).
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_animation -- --ignored --nocapture
//! ```
//!
//! 실제 `Character/Cape/Cape.wz`의 망토 이미지에서 프레임 애니메이션(`stand1/0…`, `walk1/0…`)을
//! 찾아 원본 `FrameAnimator` 규칙대로 읽고, 미리보기 합성과 APNG 녹화까지 확인한다.
//! `_outlink`·`UOL` 프레임이 몇 개인지도 센다(링크가 실제로 풀렸는지 보이게).
//!
//! 게임 자산은 저장소에 없다. `WCR_REAL_WZ_DIR`가 있을 때만 돈다.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::PathBuf;

use wcr_app::{AppState, CaptureFormat, NodePath};
use wcr_core::export::decode_apng;

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

fn child_path(state: &AppState, parent: &NodePath, name: &str) -> Option<NodePath> {
    let document = state.document()?;
    let children = document.children(parent)?;
    let index = children.iter().position(|child| child.name == name)?;
    Some(parent.join(index, name.to_owned()))
}

#[test]
#[ignore = "실데이터 필요(WCR_REAL_WZ_DIR)"]
fn real_cape_animations_play_and_record() {
    let Some(root) = real_root() else {
        return;
    };
    // `_Canvas`(아이콘·공용 그림)를 함께 보려면 **폴더 레이아웃**으로 연다.
    let cape = root.join("Character/Cape");
    let cape = if cape.is_dir() {
        cape
    } else {
        root.join("Character/Cape/Cape.wz")
    };
    if !cape.exists() {
        println!("Cape 세트가 없다: {}", cape.display());
        return;
    }
    let mut state = AppState::empty();
    state.open_path(&cape).expect("Cape.wz 열기");
    // 망토 이미지들을 펼친다(이미지 목록).
    state.expand_all();
    state.ensure_tree_rows();
    let images: Vec<NodePath> = state
        .tree
        .rows()
        .iter()
        .filter(|row| {
            state
                .document()
                .is_some_and(|document| document.is_image_node(&row.path))
                && !row.path.display().starts_with("_Canvas/")
        })
        .map(|row| row.path.clone())
        .take(120)
        .collect();
    for image in images {
        state.toggle(&image);
    }
    while state.ensure_expanded_images() {}
    state.expand_all();
    state.ensure_tree_rows();

    // `stand1`/`walk1` 아래 숫자 프레임을 가진 이미지를 고른다.
    let mut checked = 0_usize;
    let mut frames_total = 0_usize;
    let mut outlink_frames = 0_usize;
    let mut recorded = 0_usize;
    let mut candidates: Vec<(NodePath, NodePath)> = Vec::new();
    for row in state.tree.rows().to_vec() {
        if !matches!(row.label.as_str(), "stand1" | "walk1" | "stand2") {
            continue;
        }
        // 프레임은 캔버스이거나, 부위 노드(`0/cape` + `_outlink`)를 한 겹 가진다.
        let Some(first) = child_path(&state, &row.path, "0") else {
            continue;
        };
        let usable = state.document().is_some_and(|document| {
            document.canvas_at(&first).is_some()
                || document
                    .children(&first)
                    .is_some_and(|children| !children.is_empty())
        });
        // `_Canvas`는 공용 그림이라 링크가 없다 — 몸체 이미지(링크 프레임)를 우선 본다.
        if usable && !row.path.display().starts_with("_Canvas/") {
            candidates.push((row.path.clone(), first));
        }
    }
    let total = candidates.len();
    candidates.sort_by_key(|(node, _)| !node.display().starts_with("01102034"));
    for (node, _) in candidates.into_iter().take(20) {
        state.selected = Some(node.clone());
        let revision = state.document().expect("문서").revision();
        let document = state.document.as_ref().expect("문서");
        state.animation.sync(document, &node, revision);
        let Some(data) = state.animation.frames.clone() else {
            println!(
                "{} — 프레임 없음({:?})",
                node.display(),
                state.animation.error
            );
            continue;
        };
        checked += 1;
        frames_total += data.len();
        outlink_frames += data
            .frames()
            .iter()
            .filter(|frame| frame.image.is_some())
            .count();
        // 미리보기 합성(첫 프레임).
        let document = state.document.as_ref().expect("문서");
        let preview = state.animation.compose_preview(document);
        assert!(
            preview.is_some_and(|image| image.width > 0 && image.height > 0),
            "{} — 미리보기 합성 실패",
            node.display()
        );
        if recorded < 3 {
            state.animation.format = CaptureFormat::Apng;
            let document = state.document.as_ref().expect("문서");
            let out = std::env::temp_dir()
                .join(format!("wcr-real-ani-{}-{recorded}", std::process::id()));
            let exported = state
                .animation
                .export(document, &out, "cape")
                .expect("APNG 녹화");
            let info = decode_apng(&std::fs::read(&exported).expect("파일")).expect("APNG 되읽기");
            assert!(
                !info.frames.is_empty(),
                "{} — 녹화 프레임 0",
                node.display()
            );
            recorded += 1;
        }
    }
    println!(
        "후보 {total} · 확인 {checked} · 프레임 합계 {frames_total} · 다른 이미지 링크 프레임 {outlink_frames} · 녹화 {recorded}"
    );
    assert!(checked > 0, "실제 망토 애니메이션을 하나도 읽지 못했다");
    assert!(frames_total > 0);
    assert!(
        outlink_frames > 0,
        "`_outlink` 프레임을 하나도 풀지 못했다 — 링크 해석 경로를 확인하라"
    );
}
