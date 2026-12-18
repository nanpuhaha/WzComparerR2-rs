//! 도킹 탭.

pub mod animation;
pub mod batch;
pub mod catalog;
pub mod charasim;
pub mod compare;
pub mod easycompare;
pub mod maprender;
pub mod properties;
pub mod search;
pub mod viewer;
pub mod worldmap;
pub mod wz_tree;

use egui::{Id, Ui, WidgetText};
use egui_dock::TabViewer;

use crate::state::AppState;

/// 도킹 가능한 탭.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    /// 좌측: WZ 트리.
    WzTree,
    /// 중앙: 뷰어/프리뷰.
    Viewer,
    /// 중앙: CharaSim 툴팁 카드(CHR-10).
    CharaSim,
    /// 중앙: 맵 미리보기(MAP-01~04).
    MapRender,
    /// 중앙: 월드맵 뷰어/텔레포트(MAP-08).
    WorldMap,
    /// 중앙: EasyComparer 차이 비교(CHR-11).
    EasyCompare,
    /// 우측 하단: 문자열 사전 카탈로그(Slice 3).
    Catalog,
    /// 우측 하단: 툴팁 PNG 일괄 내보내기(EXP-04/05).
    Batch,
    /// 우측: 프로퍼티.
    Properties,
    /// 우측 하단: 비교.
    Compare,
    /// 우측 하단: 이미지 내부 검색(SRCH-02).
    Search,
}

impl Tab {
    /// 탭 제목(접근성 이름도 이 값을 쓴다).
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::WzTree => "WZ 트리",
            Self::Viewer => "뷰어",
            Self::CharaSim => "CharaSim",
            Self::MapRender => "MapRender",
            Self::WorldMap => "월드맵",
            Self::EasyCompare => "EasyComparer",
            Self::Catalog => "카탈로그",
            Self::Batch => "일괄 내보내기",
            Self::Properties => "프로퍼티",
            Self::Compare => "비교",
            Self::Search => "검색",
        }
    }
}

/// 탭 내용을 그리는 뷰어. 상태만 빌려 쓰므로 `WcrApp`의 다른 필드와 충돌하지 않는다.
#[derive(Debug)]
pub struct WcrTabViewer<'a> {
    /// 화면 상태.
    pub state: &'a mut AppState,
}

impl TabViewer for WcrTabViewer<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Self::Tab) -> Id {
        Id::unique(*tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        match tab {
            Tab::WzTree => wz_tree::show(ui, self.state),
            Tab::Viewer => viewer::show(ui, self.state),
            Tab::CharaSim => charasim::show(ui, self.state),
            Tab::MapRender => maprender::show(ui, self.state),
            Tab::WorldMap => worldmap::show(ui, self.state),
            Tab::EasyCompare => easycompare::show(ui, self.state),
            Tab::Catalog => catalog::show(ui, self.state),
            Tab::Batch => batch::show(ui, self.state),
            Tab::Properties => properties::show(ui, self.state),
            Tab::Compare => compare::show(ui, self.state),
            Tab::Search => search::show(ui, self.state),
        }
    }

    fn is_closeable(&self, _tab: &Self::Tab) -> bool {
        // 스타터에서는 탭을 닫아 레이아웃을 잃는 실수를 막는다.
        false
    }
}
