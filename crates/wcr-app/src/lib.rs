//! 데스크톱 셸: 도킹 레이아웃 + 접근성 라벨 강제 + `egui_kittest` UI 테스트.
//!
//! # 구조
//!
//! * [`WcrApp`] — `egui_dock` 레이아웃(좌: WZ 트리, 중앙: 뷰어, 우: 프로퍼티, 우하: 비교)과 상태.
//! * [`document::Document`] — WZ 패키지·폴더 레이아웃·`.ms`를 한 화면에서 다루는 문서 모델.
//! * [`path::NodePath`] — 중복 이름을 구분하는 경로. 선택·펼침 상태의 키다.
//! * [`state::AppState`] — 화면이 읽고 쓰는 데이터. UI와 분리되어 있어 테스트에서 직접 검사한다.
//! * [`fonts`] — 시스템 한글 폰트 폴백(없으면 기본 폰트로 계속 동작).
//! * [`access`] — **모든 인터랙티브 요소에 AccessKit 라벨을 강제**하는 헬퍼. 아이콘 전용 버튼은
//!   반드시 [`access::icon_button`]을 쓴다.
//!
//! # UI 테스트
//!
//! `tests/ui_smoke.rs`가 `egui_kittest`로 실제 위젯 트리를 만들고 라벨로 찾아 클릭한다.
//! `Harness`는 "입력 위젯에 접근성 이름이 없으면 패닉"이 기본값이므로, 라벨 없는 버튼은
//! 테스트에서 바로 실패한다.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod access;
pub mod animation;
pub mod app;
pub mod batch;
pub mod catalog;
pub mod charsim;
pub mod compare;
pub mod dialog;
pub mod document;
pub mod easycompare;
mod export_path;
pub mod fixture;
pub mod fonts;
pub mod maprender;
pub mod media_export;
pub mod path;
pub mod search;
pub mod settings;
pub mod state;
pub mod tabs;
pub mod tree;
pub mod worldmap;

pub use animation::{AnimationState, CaptureFormat};
pub use app::WcrApp;
pub use batch::{BatchFilter, BatchPanel, BatchRequest, BatchSession};
pub use catalog::{CatalogEntry, CatalogKind, CatalogState};
pub use charsim::{CharaSimKind, CharaSimPreview, CharaSimState, Snapshot, SnapshotModel};
pub use compare::{CompareSettings, ReportDone, ReportJob, ReportRequest};
pub use dialog::{DialogMode, FileDialog};
pub use document::{Document, DocumentKind, UolInfo};
pub use easycompare::{CompareSide, EasyCompareState};
pub use maprender::{MapPreview, MapRenderState};
pub use media_export::AnimationFormat;
pub use path::{NodePath, PathStep};
pub use search::{ExportFormat, SearchPanel, SearchSession};
pub use settings::{LayoutFractions, Settings};
pub use state::{AppState, CanvasPreview, SelectionInfo};
pub use tree::{NodeTree, TreeRow, TreeSource, VisibleTree};
