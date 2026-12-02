//! AccessKit 라벨 강제 헬퍼.
//!
//! egui는 `ui.button("텍스트")`처럼 글자가 보이면 그 글자를 접근성 이름으로 쓴다.
//! 문제는 **아이콘 전용 버튼**(`ui.button("📂")`)과 **직접 그린 위젯**이다. 스크린 리더와
//! `egui_kittest`의 `get_by_label`은 둘 다 "이름"으로만 위젯을 찾으므로, 이름이 없으면
//! 그 위젯은 사실상 없는 것과 같다.
//!
//! 이 모듈의 규칙:
//!
//! 1. 글자 없는 버튼은 만들지 않는다. 필요하면 [`icon_button`]을 쓴다.
//! 2. 직접 그린 상호작용 영역은 [`label_a11y`]로 역할과 이름을 붙인다.
//! 3. `egui_kittest`의 접근성 검사(기본 켜짐)를 끄지 않는다. 끄는 코드는 리뷰에서 거절한다.

use egui::{Response, Role, Ui, WidgetInfo};

/// 응답에 접근성 역할·이름을 붙인다.
///
/// 위젯이 이미 이름을 갖고 있어도 **덮어쓴다**(아이콘 버튼의 이모지 대신 뜻이 담긴 한국어 라벨).
#[must_use]
pub fn label_a11y(resp: Response, role: Role, label: impl Into<String>) -> Response {
    let label = label.into();
    resp.widget_info(|| WidgetInfo::labeled(role, true, label.clone()));
    resp
}

/// 아이콘 전용 버튼. 화면에는 `icon`만 보이지만 접근성 이름은 `label`이다.
pub fn icon_button(ui: &mut Ui, icon: &str, label: &str) -> Response {
    let resp = ui.button(icon);
    label_a11y(resp, Role::Button, label)
}

/// 체크박스 등 기본 위젯의 이름을 보강할 때 쓴다(이미 이름이 있으면 그대로 두는 편이 낫다).
#[must_use]
pub fn ensure_label(resp: Response, label: impl Into<String>) -> Response {
    label_a11y(resp, Role::Button, label)
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use kittest::Queryable as _;

    use super::icon_button;

    #[test]
    fn icon_button_is_findable_by_its_korean_label() {
        // 테스트 환경에는 이모지 글리프가 없다(렌더는 검사 대상이 아니고 라벨만 본다).
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui(|ui| {
            let _ = icon_button(ui, "\u{1F4C2}", "폴더 열기");
        });
        harness.run();

        // 이모지가 아니라 한국어 라벨로 찾힌다.
        harness.get_by_label("폴더 열기");
        assert!(harness.query_by_label("\u{1F4C2}").is_none());
    }
}
