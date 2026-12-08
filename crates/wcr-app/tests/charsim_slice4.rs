//! CharaSim CHR-06(이슈 #31) — 새 모델 카드의 사용자 경로(선택 → 카드 → 평문) 검증.
//!
//! 합성 픽스처는 `wcr_wz::testkit`이 만든 **실제 배포 모양**이다(`Morph/`, `Reactor/`,
//! `AchievementData/`, `QuestData/`). 게임 자산은 쓰지 않는다.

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
            std::env::temp_dir().join(format!("wcr-charsim4-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("픽스처 쓰기");
        (Self { dir }, path)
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

fn preview(state: &mut AppState) -> (CharaSimKind, String, String) {
    let context = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        state.refresh_charsim(&context);
        if let Some(preview) = state.charsim.preview.as_ref() {
            return (preview.kind, preview.title.clone(), preview.plain.clone());
        }
        // 오류가 정해졌으면 30초를 기다리지 않고 바로 실패한다(스핀 방지).
        assert!(
            state.charsim.error.is_none(),
            "미리보기 오류: {:?}",
            state.charsim.error
        );
        assert!(
            Instant::now() < deadline,
            "미리보기가 나오지 않았다: {:?}",
            state.charsim.error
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
fn morph_card_reads_info_and_default_picture() {
    let (_fixture, path) = Fixture::new("Morph.wz", &testkit::sample_morph_wz_bytes());
    let mut state = open_state(&path);
    let morph = find_row(&state, "0001.img");
    state.select(&morph);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Morph);
    // 원본 `MorphTooltipRenderer`는 **그림 한 장과 ID**만 그린다(이슈 #32).
    assert_eq!(title, "모프 1");
    assert!(plain.contains("모프 0001"), "카드: {plain}");
    assert!(plain.contains("2×2"), "카드: {plain}");
}

#[test]
fn reactor_card_reads_name_and_clips() {
    let (_fixture, path) = Fixture::new("Reactor.wz", &testkit::sample_reactor_wz_bytes());
    let mut state = open_state(&path);
    let reactor = find_row(&state, "1000.img");
    state.select(&reactor);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Reactor);
    assert_eq!(title, "나무 상자");
    // 원본 `ReactorTooltipRenderer`: 이름·클립 수·액션(이슈 #32).
    assert!(plain.contains("이름: 나무 상자"), "카드: {plain}");
    assert!(plain.contains("클립: 1개"), "카드: {plain}");
    assert!(plain.contains("액션: hit"), "카드: {plain}");
}

/// 회귀(교차 리뷰 M13): 리액터 이미지 안 클립(`1000.img/0`)을 골라도 카드가 `리액터 0`이 아니라
/// 이미지 루트 모델(1000)을 보여 준다.
#[test]
fn reactor_subnode_selection_still_uses_the_image_root_model() {
    let (_fixture, path) = Fixture::new("Reactor.wz", &testkit::sample_reactor_wz_bytes());
    let mut state = open_state(&path);
    let clip = state
        .tree
        .rows()
        .iter()
        .map(|row| row.path.clone())
        .find(|path| path.name_path().ends_with("1000.img/0"))
        .expect("클립 행");
    state.select(&clip);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Reactor, "카드: {plain}");
    assert_eq!(title, "나무 상자", "카드: {plain}");
    assert!(plain.contains("클립: 1개"), "카드: {plain}");
    assert!(!plain.contains("리액터 0"), "카드: {plain}");
}

#[test]
fn achievement_card_reads_score_and_missions() {
    let (_fixture, path) = Fixture::new(
        "AchievementData.wz",
        &testkit::sample_achievement_wz_bytes(),
    );
    let mut state = open_state(&path);
    let achievement = find_row(&state, "1234.img");
    state.select(&achievement);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Achievement);
    assert_eq!(title, "업적 1234");
    assert!(plain.contains("[30점]"), "카드: {plain}");
    assert!(plain.contains("육성"), "카드: {plain}");
    assert!(plain.contains("레벨 200 달성"), "카드: {plain}");
}

#[test]
fn quest_card_reads_info_check_and_rewards() {
    let (_fixture, path) = Fixture::new("QuestData.wz", &testkit::sample_quest_data_wz_bytes());
    let mut state = open_state(&path);
    let quest = find_row(&state, "1000.img");
    state.select(&quest);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Quest);
    assert_eq!(title, "첫 퀘스트");
    // 원본 `QuestTooltipRenderer.RenderBase`: 권장 레벨·설명(0)·상태(이슈 #32).
    assert!(plain.contains("권장 레벨 : 10 ~ 14"), "카드: {plain}");
    assert!(plain.contains("세라를 만나자"), "카드: {plain}");
    assert!(plain.contains("상태: 시작 가능"), "카드: {plain}");
}

/// 링크 맵(`info/link`만 있는 껍데기) 카드가 연결 맵의 내용을 보여 줘야 한다.
///
/// 실제 배포본 링크 맵 4,198건 중 4,185건이 `info/link`만 가진 껍데기다. 앱이 연결 이미지를
/// 열어 주지 않으면 카드가 만들어지지 않거나(판별 실패) 미니맵·몹 목록이 비어 버린다.
#[test]
fn map_link_card_resolves_linked_map() {
    let (_fixture, path) = Fixture::new("Map.wz", &testkit::sample_link_map_wz_bytes());
    let mut state = open_state(&path);
    let map = find_row(&state, "100020501.img");
    state.select(&map);
    let (kind, title, plain) = preview(&mut state);
    assert_eq!(kind, CharaSimKind::Map);
    assert_eq!(title, "맵 100020501");
    // 연결 맵의 몹이 카드에 나온다(이슈 #32: 원본 `MapTooltipRenderer` 순서).
    // BGM은 껍데기 맵의 `info`에 없어 모델이 읽지 않는다(`Map::from_node`의 남은 것).
    assert!(plain.contains("ID:100020501"), "카드: {plain}");
    assert!(plain.contains("100100"), "몹이 없다: {plain}");
    // 미니맵 그림도 연결 맵에서 온다(껍데기 맵에는 `miniMap`이 없다). 가져오지 못하면
    // 그림 자리가 통째로 빠져 `[그림:`이 없다.
    assert!(plain.contains("[그림:"), "연결 맵의 미니맵이 없다: {plain}");
}
