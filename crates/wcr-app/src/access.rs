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
/// 이미 위젯 자체의 AccessKit 노드(`TextEdit` 값·`Slider` 범위 등)가 있으면 이름만 바꾸고
/// 기존 역할·값·활성 상태는 그대로 둔다. 직접 그린 영역(`allocate_exact_size` 등)처럼
/// 노드가 없을 때만 역할과 활성 상태(`resp.enabled()`)로 새 `WidgetInfo`를 등록한다.
#[must_use]
pub fn label_a11y(resp: Response, role: Role, label: impl Into<String>) -> Response {
    let label = label.into();
    if resp.ctx.has_accesskit_node(resp.id) {
        resp.accessible_name(label)
    } else {
        resp.widget_info(|| WidgetInfo::labeled(role, resp.enabled(), label.clone()));
        resp
    }
}

/// 아이콘 전용 버튼. 화면에는 `icon`만 보이지만 접근성 이름은 `label`이다.
pub fn icon_button(ui: &mut Ui, icon: &str, label: &str) -> Response {
    let resp = ui.button(icon);
    label_a11y(resp, Role::Button, label)
}

#[cfg(test)]
mod tests {
    use egui::{Role, Sense};
    use egui_kittest::Harness;
    use kittest::{NodeT as _, Queryable as _};

    use super::{icon_button, label_a11y};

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

    #[test]
    fn label_a11y_preserves_text_value_and_disabled_state() {
        let mut text = "초기 텍스트".to_owned();
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui(|ui| {
            ui.add_enabled_ui(false, |ui| {
                let edit = ui.add(egui::TextEdit::singleline(&mut text));
                let _ = label_a11y(edit, Role::TextInput, "검색 입력");
                let _ = icon_button(ui, "\u{1F4C2}", "비활성 버튼");
                let (_, custom) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
                let _ = label_a11y(custom, Role::Image, "비활성 그림");
            });
        });
        harness.run();

        let input = harness.get_by_label("검색 입력");
        assert_eq!(input.value().as_deref(), Some("초기 텍스트"));
        assert!(input.accesskit_node().is_disabled());
        assert!(
            harness
                .get_by_label("비활성 버튼")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            harness
                .get_by_label("비활성 그림")
                .accesskit_node()
                .is_disabled()
        );
    }
}
