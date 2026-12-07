//! 모프 모델 (CHR-06) — 원본 `WzComparerR2.Common/CharaSim/Morph.cs`.
//!
//! `Morph/<4자리>.img`의 `info`(speed·jump·swim·fs·morphEffect·플래그)와 기본 그림
//! (`stand/0` → `walk/0` → `fly/0`)을 읽는다.
//!
//! # 원본과 같은 점
//!
//! * `.img` 이름이 `^(\d+)\.img$`일 때만 모프다.
//! * 플래그(`noCancelDamage`·`noCancelMouse`·`kaiser`·`superman`)는 `0`이 아닐 때 참.
//! * 기본 그림은 `stand/0`·`walk/0`·`fly/0` 순서로 **1×1이 아닌 첫 캔버스**를 쓴다.
//!
//! # 원본과 다른 점(의도)
//!
//! * 픽셀은 디코드하지 않는다 — 어느 동작(`stand`/`walk`/`fly`)의 그림을 쓸지와 크기만
//!   기록하고, 디코드는 앱이 한다(원본은 `BitmapOrigin`을 들고 있다).

use wcr_wz::{WzNode, WzValue};

use crate::chara::value::read_int_ex as read_int;

/// 모프 하나(원본 `Morph`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Morph {
    /// 모프 ID.
    pub id: i32,
    /// 이동 속도(`info/speed`).
    pub speed: i32,
    /// 점프(`info/jump`).
    pub jump: i32,
    /// 수영 속도(`info/swim`).
    pub swim: i32,
    /// `info/fs`.
    pub fs: i32,
    /// 변신 효과(`info/morphEffect`).
    pub morph_effect: i32,
    /// 피격 시 해제되지 않음.
    pub no_cancel_damage: bool,
    /// 마우스 조작 시 해제되지 않음.
    pub no_cancel_mouse: bool,
    /// 슈퍼맨 상태.
    pub superman: bool,
    /// 카이저 변신.
    pub kaiser: bool,
    /// 기본 그림을 가진 동작(`stand`/`walk`/`fly`).
    pub default_action: Option<String>,
    /// 기본 그림 크기(원본은 `BitmapOrigin`).
    pub default_size: Option<(i32, i32)>,
}

impl Morph {
    /// `.img` 이름에서 모프 ID를 꺼낸다(원본 `^(\d+)\.img$`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img")?;
        if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// 노드에서 모프를 만든다(원본 `Morph.CreateFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        let id = Self::id_from_name(&node.name)?;
        let mut morph = Self {
            id,
            ..Self::default()
        };
        if let Some(info) = node.find("info") {
            for prop in &info.children {
                match prop.name.as_str() {
                    "speed" => morph.speed = read_int(prop).unwrap_or(0),
                    "jump" => morph.jump = read_int(prop).unwrap_or(0),
                    "swim" => morph.swim = read_int(prop).unwrap_or(0),
                    "fs" => morph.fs = read_int(prop).unwrap_or(0),
                    "morphEffect" => morph.morph_effect = read_int(prop).unwrap_or(0),
                    "noCancelDamage" => {
                        morph.no_cancel_damage = read_int(prop).unwrap_or(0) != 0;
                    }
                    "noCancelMouse" => {
                        morph.no_cancel_mouse = read_int(prop).unwrap_or(0) != 0;
                    }
                    "kaiser" => morph.kaiser = read_int(prop).unwrap_or(0) != 0,
                    "superman" => morph.superman = read_int(prop).unwrap_or(0) != 0,
                    _ => {}
                }
            }
        }

        // 원본: `stand\0`, `walk\0`, `fly\0` 중 1×1이 아닌 첫 그림.
        for action in ["stand", "walk", "fly"] {
            let Some(canvas) = node.find(action).and_then(|action| action.find("0")) else {
                continue;
            };
            let canvas_node = canvas;
            let WzValue::Canvas(canvas) = &canvas_node.value else {
                continue;
            };
            // 배포본은 큰 그림을 `_Canvas`로 빼고 여기에는 1×1 자리표시자 + `_outlink`를 둔다.
            // 원본은 `BitmapOrigin.CreateFromNode`가 `_outlink`를 풀어 실제 크기를 본다 —
            // 코어는 픽셀을 모르므로 `_outlink`가 있으면 그림이 있는 것으로 본다(크기는 앱이 안다).
            let outlinked = canvas_node.find("_outlink").is_some();
            if canvas.width <= 1 && canvas.height <= 1 && !outlinked {
                continue;
            }
            morph.default_action = Some(action.to_owned());
            morph.default_size = (!outlinked).then_some((canvas.width, canvas.height));
            break;
        }
        Some(morph)
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::{WzCanvas, WzNode, WzValue};

    use super::Morph;

    fn canvas_node(name: &str, width: i32, height: i32) -> WzNode {
        WzNode::new(
            name,
            WzValue::Canvas(WzCanvas {
                width,
                height,
                format: 1,
                scale: 0,
                pages: 0,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            }),
        )
    }

    #[test]
    fn parses_info_flags_and_picks_first_real_frame() {
        let mut node = WzNode::directory("0001.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("speed", 120));
        info.push(WzNode::int("jump", 10));
        info.push(WzNode::int("noCancelDamage", 1));
        info.push(WzNode::int("superman", 0));
        node.push(info);
        let mut stand = WzNode::directory("stand");
        stand.push(canvas_node("0", 1, 1));
        node.push(stand);
        let mut walk = WzNode::directory("walk");
        walk.push(canvas_node("0", 40, 60));
        node.push(walk);

        let morph = Morph::from_node(&node).expect("morph");
        assert_eq!(morph.id, 1);
        assert_eq!(morph.speed, 120);
        assert_eq!(morph.jump, 10);
        assert!(morph.no_cancel_damage);
        assert!(!morph.superman);
        assert_eq!(morph.default_action.as_deref(), Some("walk"));
        assert_eq!(morph.default_size, Some((40, 60)));
    }

    #[test]
    fn non_numeric_names_are_not_morphs() {
        assert!(Morph::from_node(&WzNode::directory("info")).is_none());
        assert_eq!(Morph::id_from_name("0001.img"), Some(1));
        assert!(Morph::from_node(&WzNode::directory("0001.img")).is_some());
    }

    #[test]
    fn placeholder_only_images_have_no_default() {
        let mut node = WzNode::directory("0002.img");
        let mut stand = WzNode::directory("stand");
        stand.push(canvas_node("0", 1, 1));
        node.push(stand);
        let morph = Morph::from_node(&node).expect("morph");
        assert_eq!(morph.default_action, None);
    }
}
