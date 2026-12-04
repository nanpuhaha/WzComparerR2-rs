//! CharaSim Slice 2 — 스킬·몹·NPC·세트 카드의 사용자 경로(선택 → 카드 → 평문/픽셀) 검증.
//!
//! 합성 픽스처는 `wcr_wz::testkit`이 만든 **실제 배포 모양**이다(`Mob/`, `Npc/`, `Skill/`,
//! `Etc.wz/SetItemInfo.img`). 게임 자산은 쓰지 않는다.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use wcr_app::{AppState, CharaSimKind, NodePath};
use wcr_wz::testkit;

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str, bytes: &[u8]) -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("wcr-charsim2-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("픽스처 쓰기");
        (Self { dir }, path)
    }

    fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("상위 폴더");
        }
        std::fs::write(&path, bytes).expect("추가 픽스처 쓰기");
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn expand_everything(state: &mut AppState) {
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
        })
        .map(|row| row.path.clone())
        .collect();
    for path in images {
        state.toggle(&path);
    }
    while state.ensure_expanded_images() {}
    // 이미지가 열리면 그 안의 디렉터리(`skill/` 등)가 새 행으로 나온다 — 한 번 더 펼친다.
    state.expand_all();
    state.ensure_tree_rows();
}

fn find_row(state: &AppState, name: &str) -> NodePath {
    state
        .tree
        .rows()
        .iter()
        .map(|row| row.path.clone())
        .find(|candidate| {
            state
                .document()
                .and_then(|document| document.node(candidate))
                .is_some_and(|node| node.name == name)
        })
        .unwrap_or_else(|| panic!("{name} 행이 없다"))
}

/// 미리보기가 나올 때까지 프레임을 돌린다(사전 로드가 백그라운드라서).
fn preview(state: &mut AppState) -> (CharaSimKind, String, String) {
    let context = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        state.refresh_charsim(&context);
        if let Some(preview) = state.charsim.preview.as_ref() {
            return (preview.kind, preview.title.clone(), preview.plain.clone());
        }
        assert!(
            Instant::now() < deadline,
            "미리보기가 나오지 않았다: {:?} / {:?}",
            state.charsim.error,
            state.charsim.linker_error
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open_state(path: &Path) -> AppState {
    let mut state = AppState::empty();
    state.open_path(path).expect("픽스처 열기");
    expand_everything(&mut state);
    state
}

#[test]
fn mob_card_shows_name_stats_and_flags() {
    let (fixture, path) = Fixture::new("Mob.wz", &testkit::sample_mob_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_chara_wz_bytes());
    let mut state = open_state(&path);
    let mob = find_row(&state, "0100100.img");
    state.select(&mob);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Mob);
    assert_eq!(title, "달팽이");
    assert!(plain.contains("레벨: 10"), "카드: {plain}");
    assert!(plain.contains("HP: 1,250"), "카드: {plain}");
    assert!(plain.contains("[보스]"), "카드: {plain}");
    assert!(plain.contains("물리방어율: 10%"), "카드: {plain}");
    assert!(plain.contains("[그림: 0]"), "몹 그림: {plain}");
}

#[test]
fn mob_ms_pack_is_previewed_as_a_mob() {
    let (fixture, path) = Fixture::new("Mob_00001.ms", &testkit::sample_mob_ms_bytes());
    fixture.write("String.wz", &testkit::sample_string_chara_wz_bytes());
    let mut state = open_state(&path);
    let mob = find_row(&state, "0100100.img");
    state.select(&mob);
    let (kind, _title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Mob);
    assert!(plain.contains("레벨: 10"), "카드: {plain}");
    assert!(plain.contains("HP: 1,250"), "카드: {plain}");
}

#[test]
fn npc_card_shows_shop_and_location_placeholder() {
    let (fixture, path) = Fixture::new("Npc.wz", &testkit::sample_npc_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_chara_wz_bytes());
    let mut state = open_state(&path);
    let npc = find_row(&state, "0200000.img");
    state.select(&npc);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Npc);
    assert_eq!(title, "로저");
    assert!(plain.contains("등장위치 :"), "카드: {plain}");
    assert!(plain.contains("상점 운영"), "카드: {plain}");
}

#[test]
fn skill_card_follows_the_selected_level() {
    let (fixture, path) = Fixture::new("Skill.wz", &testkit::sample_skill_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_chara_wz_bytes());
    let mut state = open_state(&path);
    let skill = find_row(&state, "1001002");
    state.select(&skill);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Skill);
    assert_eq!(title, "슬래시 블러스트");
    // 이 픽스처는 `level` 노드가 있어 PreBBSkill이다 — 원본도 마스터 레벨 줄을 그리지 않는다.
    assert!(!plain.contains("[마스터 레벨"), "카드: {plain}");
    assert!(plain.contains("[현재레벨 1]"), "카드: {plain}");
    assert!(plain.contains("공격력 2 증가"), "카드: {plain}");
    assert!(plain.contains("[다음레벨 2]"), "카드: {plain}");

    // 레벨을 바꾸면 카드가 다시 그려진다.
    state.charsim.skill_level = 2;
    state.charsim.invalidate();
    let (_kind, _title, plain) = preview(&mut state);
    assert!(plain.contains("[현재레벨 2]"), "카드: {plain}");
    assert!(plain.contains("공격력 4 증가"), "카드: {plain}");
    assert!(
        !plain.contains("[다음레벨 3]"),
        "최대 레벨에서는 다음 레벨이 없다: {plain}"
    );
}

#[test]
fn setitem_card_lists_parts_effects_and_potential() {
    let (fixture, _path) = Fixture::new("Etc.wz", &testkit::sample_setitem_wz_bytes());
    fixture.write("String/String.wz", &testkit::sample_string_chara_wz_bytes());
    fixture.write("Etc/Etc.wz", &testkit::sample_setitem_wz_bytes());
    fixture.write("Item/Item.wz", &testkit::sample_item_option_wz_bytes());
    let path = fixture.dir.join("Etc").join("Etc.wz");
    let mut state = open_state(&path);
    let set = find_row(&state, "1000");
    state.select(&set);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::SetItem);
    assert_eq!(title, "빨간 세트");
    assert!(plain.contains("빨간 모자"), "카드: {plain}");
    assert!(plain.contains("(모자)"), "카드: {plain}");
    assert!(plain.contains("3세트효과"), "카드: {plain}");
    assert!(plain.contains("STR : +5"), "카드: {plain}");
    assert!(plain.contains("STR : +12"), "잠재 옵션: {plain}");
}

#[test]
fn inlink_icon_resolves_inside_the_same_image() {
    let (fixture, path) = Fixture::new("Item.wz", &testkit::sample_gear_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_eqp_wz_bytes());
    let mut state = open_state(&path);
    let gear = find_row(&state, "01002003.img");
    state.select(&gear);
    let (kind, _title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Gear);
    // `info/iconRaw`의 `_inlink = "info/icon"`을 따라갔으므로 alt가 `icon`이어야 한다.
    assert!(plain.contains("[아이콘: icon]"), "카드: {plain}");
    // 1×1 자리표시자(보라)가 아니라 icon의 2×2 픽셀이 쓰여야 하고, fixedGrade=5(S) 금색 테두리가 적용된다.
    let preview = state.charsim.preview.as_ref().expect("미리보기");
    assert_eq!(
        preview.image.pixel(0, 0),
        Some([255, 205, 0, 255]),
        "GearGrade::S 테두리 색이 적용되지 않았다"
    );
    let mut placeholder = false;
    let mut pixel = false;
    for y in 0..preview.height {
        for x in 0..preview.width {
            if let Some([r, g, b, _]) = preview.image.pixel(x, y) {
                if (r, g, b) == (255, 0, 255) {
                    placeholder = true;
                }
                if (r, g, b) == (30, 20, 10) || (r, g, b) == (10, 20, 30) {
                    pixel = true;
                }
            }
        }
    }
    assert!(pixel, "_inlink 아이콘 픽셀이 없다");
    assert!(!placeholder, "_inlink 대신 자리표시자를 그렸다");
}

fn charsim_harness(state: AppState) -> egui_kittest::Harness<'static, AppState> {
    egui_kittest::Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::charasim::show(ui, state),
            state,
        )
}

fn run_until_preview(harness: &mut egui_kittest::Harness<'_, AppState>) {
    let deadline = Instant::now() + Duration::from_secs(60);
    harness.run();
    while harness.state().charsim.preview.is_none() {
        assert!(
            Instant::now() < deadline,
            "CharaSim UI 미리보기가 나오지 않았다: {:?} / {:?}",
            harness.state().charsim.error,
            harness.state().charsim.linker_error
        );
        std::thread::sleep(Duration::from_millis(5));
        harness.run();
    }
}

#[test]
fn charsim_tab_skill_ui_exposes_spin_button_and_preserves_level_zero() {
    use kittest::{NodeT as _, Queryable as _};

    let (fixture, path) = Fixture::new("Skill.wz", &testkit::sample_skill_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_chara_wz_bytes());
    let mut state = open_state(&path);
    let skill = find_row(&state, "1001002");
    state.select(&skill);

    let mut harness = charsim_harness(state);
    run_until_preview(&mut harness);

    // 접근성 검사가 켜진 상태에서 이름 없는 입력이 없고, DragValue 역할이 SpinButton이어야 한다.
    assert!(harness.unnamed_widgets().is_empty());
    let input = harness.get_by_label("스킬 레벨 입력");
    assert_eq!(input.accesskit_node().role(), egui::Role::SpinButton);

    // 0레벨로 바꾸면 1로 되돌아가지 않고 그대로 유지된다.
    harness.state_mut().charsim.skill_level = 0;
    harness.state_mut().charsim.invalidate();
    run_until_preview(&mut harness);
    assert_eq!(harness.state().charsim.skill_level, 0);
    let plain = harness
        .state()
        .charsim
        .preview
        .as_ref()
        .expect("미리보기")
        .plain
        .clone();
    assert!(
        !plain.contains("[현재레벨 1]"),
        "0레벨인데 1로 그려졌다: {plain}"
    );
}

#[test]
fn charsim_tab_mob_npc_setitem_ui_pass_accessibility_checks() {
    use kittest::Queryable as _;

    // Mob
    {
        let (fixture, path) = Fixture::new("Mob.wz", &testkit::sample_mob_wz_bytes());
        fixture.write("String.wz", &testkit::sample_string_chara_wz_bytes());
        let mut state = open_state(&path);
        let mob = find_row(&state, "0100100.img");
        state.select(&mob);
        let mut harness = charsim_harness(state);
        run_until_preview(&mut harness);
        assert!(harness.unnamed_widgets().is_empty());
        harness.get_by_label("PNG로 저장");
    }

    // NPC
    {
        let (fixture, path) = Fixture::new("Npc.wz", &testkit::sample_npc_wz_bytes());
        fixture.write("String.wz", &testkit::sample_string_chara_wz_bytes());
        let mut state = open_state(&path);
        let npc = find_row(&state, "0200000.img");
        state.select(&npc);
        let mut harness = charsim_harness(state);
        run_until_preview(&mut harness);
        assert!(harness.unnamed_widgets().is_empty());
        harness.get_by_label("PNG로 저장");
    }

    // SetItem
    {
        let (fixture, _path) = Fixture::new("Etc.wz", &testkit::sample_setitem_wz_bytes());
        fixture.write("String/String.wz", &testkit::sample_string_chara_wz_bytes());
        fixture.write("Etc/Etc.wz", &testkit::sample_setitem_wz_bytes());
        fixture.write("Item/Item.wz", &testkit::sample_item_option_wz_bytes());
        let path = fixture.dir.join("Etc").join("Etc.wz");
        let mut state = open_state(&path);
        let set = find_row(&state, "1000");
        state.select(&set);
        let mut harness = charsim_harness(state);
        run_until_preview(&mut harness);
        assert!(harness.unnamed_widgets().is_empty());
        harness.get_by_label("PNG로 저장");
    }
}

#[test]
fn open_path_clears_stale_preview_and_string_wz_never_errors() {
    let (fixture, item_path) = Fixture::new("Item.wz", &testkit::sample_gear_wz_bytes());
    let string_path = fixture.write("String.wz", &testkit::sample_string_chara_wz_bytes());
    let mut state = open_state(&item_path);
    // `Item.wz` 장비 픽스처의 하위 노드(`01002000.img/info`)를 선택해도 장비 카드가 나온다.
    let info = state
        .tree
        .rows()
        .iter()
        .find(|row| row.path.display().ends_with("01002000.img/info"))
        .map(|row| row.path.clone())
        .expect("01002000.img/info 행");
    state.select(&info);
    let (kind, _, _) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Gear);
    assert!(state.charsim.preview.is_some());

    // 다른 문서(`String.wz`)를 열면 이전 카드가 즉시 비워진다.
    state.open_path(&string_path).expect("String.wz 열기");
    assert!(state.charsim.preview.is_none());
    assert!(state.charsim.cache_key().is_none());

    // `String.wz/Mob.img`는 몹 카드 대상이 아니며 오류 배너 없이 캐시된다.
    expand_everything(&mut state);
    let mob_img = find_row(&state, "Mob.img");
    state.select(&mob_img);
    let context = egui::Context::default();
    state.refresh_charsim(&context);
    assert!(state.charsim.preview.is_none());
    assert!(state.charsim.error.is_none());
    assert!(state.charsim.cache_key().is_some());
}

#[test]
fn charsim_requests_repaint_while_string_linker_is_loading() {
    let (fixture, path) = Fixture::new("Mob.wz", &testkit::sample_mob_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_chara_wz_bytes());
    let mut state = open_state(&path);
    let mob = find_row(&state, "0100100.img");
    state.select(&mob);

    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        wcr_app::tabs::charasim::show(ui, &mut state);
    });
    if state.charsim.linker_loading() {
        let repaint_delay = output
            .viewport_output
            .values()
            .map(|viewport| viewport.repaint_delay)
            .min()
            .unwrap_or(Duration::MAX);
        assert!(
            repaint_delay < Duration::from_secs(1),
            "사전 로딩 중 재그리기가 예약되지 않았다: {repaint_delay:?}"
        );
    }
    output.textures_delta.clear();
}
