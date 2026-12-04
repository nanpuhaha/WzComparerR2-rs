//! 선택된 WZ 노드 → CharaSim 툴팁 카드 생성 디스패치.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use wcr_core::chara::tooltip::TooltipCard;
use wcr_wz::{WzImage, WzNode};

use crate::document::Document;
use crate::path::NodePath;

use super::CharaSimState;
use super::classify::{
    CharaSimArea, CharaSimKind, detect_area_for_path, find_model_root, matches_node,
};

/// 문자열 사전 워커 폴링 주기(UI 스레드 재그리기 요청).
const LINKER_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// 현재 선택에 맞춰 CharaSim 미리보기를 갱신한다.
///
/// 같은 선택이면 다시 그리지 않는다. CharaSim 대상이 아닌 노드나 컨테이너 노드에서는 오류 없이
/// 비우고 캐시 키를 기록해 매 프레임 재시도를 막는다.
pub(crate) fn refresh_for_selection(
    document: &mut Option<Document>,
    charsim: &mut CharaSimState,
    selected: Option<&NodePath>,
    ctx: &egui::Context,
) {
    let Some(path) = selected.cloned() else {
        charsim.clear();
        return;
    };
    let key = path.key();
    if charsim.cache_key() == Some(key.as_str()) {
        return;
    }
    charsim.clear_preview_and_error();
    charsim.poll_linker();

    let (document_title, document_path, root_name, image_name) = {
        let Some(doc) = document.as_ref() else {
            return;
        };
        if doc.node(&path).is_none() {
            return;
        }
        let root_name = path.steps().next().map(|step| step.name.clone());
        let image_name = doc
            .image_ancestor(&path)
            .and_then(|(image_path, _)| doc.node(&image_path))
            .map(|node| node.name.clone());
        (
            doc.title().to_owned(),
            doc.path().to_path_buf(),
            root_name,
            image_name,
        )
    };

    let Some(area) = detect_area_for_path(
        &document_path,
        &document_title,
        root_name.as_deref(),
        image_name.as_deref(),
    ) else {
        charsim.mark_empty(&key);
        return;
    };

    charsim.ensure_data_root(&document_path);
    charsim.ensure_linker(&document_path);
    charsim.ensure_font();
    if charsim.linker_loading() {
        ctx.request_repaint_after(LINKER_POLL_INTERVAL);
        return;
    }

    let Some(doc) = document.as_mut() else {
        return;
    };
    let Some((image_path, inner)) = doc.image_ancestor(&path) else {
        charsim.mark_empty(&key);
        return;
    };
    if let Err(error) = doc.ensure_open(&image_path) {
        charsim.mark_error(&key, error);
        return;
    }
    let image = match doc.open_image_for(&path) {
        Ok(image) => image,
        Err(error) => {
            charsim.mark_error(&key, error);
            return;
        }
    };
    let inner_path = inner.name_path();
    let image_name = image_path
        .last()
        .map_or(String::new(), |step| step.name.clone());

    let Some((kind, model_path, id)) = resolve_model(area, &image.root, &image_name, &inner_path)
    else {
        charsim.mark_empty(&key);
        return;
    };
    let Some(root) = (if model_path.is_empty() {
        Some(&image.root)
    } else {
        image.root.find_path(&model_path)
    }) else {
        charsim.mark_error(&key, format!("이미지 안에서 {model_path}를 찾지 못했다"));
        return;
    };

    match build_card(charsim, &document_path, kind, id, root, image) {
        Ok((card, title)) => {
            if let Err(error) = charsim.build_preview(ctx, &key, kind, card, title) {
                charsim.mark_error(&key, error);
            }
        }
        Err(error) => charsim.mark_error(&key, error),
    }
}

/// 세트와 이미지 안 경로로부터 `(최종 카드 종류, 모델 경로, ID)`를 확정한다.
///
/// `Item` 세트 안의 `1xxxxxx` 장비 픽스처는 하위 노드(`info/price` 등)를 선택해도
/// 루트 ID 대역으로 `Gear`를 판별한다.
fn resolve_model(
    area: CharaSimArea,
    image_root: &WzNode,
    image_name: &str,
    inner_path: &str,
) -> Option<(CharaSimKind, String, i32)> {
    let initial = area.kind();
    let (model_path, id) = find_model_root(initial, image_root, image_name, inner_path)?;
    let root = if model_path.is_empty() {
        image_root
    } else {
        image_root.find_path(&model_path)?
    };
    let kind = if area == CharaSimArea::Item
        && (1_000_000..=1_999_999).contains(&id)
        && matches_node(CharaSimKind::Gear, root, &model_path, image_name)
    {
        CharaSimKind::Gear
    } else {
        initial
    };
    Some((kind, model_path, id))
}

fn build_card(
    charsim: &mut CharaSimState,
    document_path: &Path,
    kind: CharaSimKind,
    id: i32,
    root: &WzNode,
    image: &WzImage,
) -> Result<(TooltipCard, String), String> {
    match kind {
        CharaSimKind::Gear => {
            let gear = wcr_core::chara::Gear::from_node(id, root)
                .map_err(|error| format!("장비를 읽지 못했다: {error}"))?;
            let icon = charsim.icon(document_path, root, image);
            let req_level = gear.value(wcr_core::chara::GearPropType::ReqLevel);
            let mut potentials = Vec::new();
            for slot in &gear.option_slots {
                if slot.option == 0 {
                    continue;
                }
                if let Some(potential) = charsim.potential(*slot, req_level)
                    && potential.applies_to(gear.gear_type)
                {
                    potentials.push(potential);
                }
            }
            let sources = wcr_core::chara::tooltip::GearCardSources {
                icon,
                potentials,
                additional_potentials: Vec::new(),
            };
            let title = charsim
                .linker
                .eqp(id)
                .map_or_else(|| format!("{id}"), |entry| entry.name.clone());
            Ok((
                wcr_core::chara::tooltip::gear_card_with_sources(&gear, &charsim.linker, &sources),
                title,
            ))
        }
        CharaSimKind::Item => {
            let item = wcr_core::chara::Item::from_node(id, root)
                .map_err(|error| format!("아이템을 읽지 못했다: {error}"))?;
            let icon = charsim.icon(document_path, root, image);
            let title = charsim
                .linker
                .item(id)
                .map_or_else(|| format!("{id}"), |entry| entry.name.clone());
            Ok((
                wcr_core::chara::tooltip::item_card_with_icon(&item, &charsim.linker, icon),
                title,
            ))
        }
        CharaSimKind::Skill => {
            let skill = wcr_core::chara::Skill::from_node(id, root);
            let max = skill.level_cap().max(skill.max_level()).max(0);
            charsim.sync_skill_selection(id, max);
            let level = charsim.skill_level;
            let text = charsim.linker.skill_text(id);
            let title = charsim
                .linker
                .skill_name(id)
                .map_or_else(|| format!("{id}"), str::to_owned);
            Ok((
                wcr_core::chara::tooltip::skill_card(&skill, text, level, &charsim.linker),
                title,
            ))
        }
        CharaSimKind::Mob => {
            let mob = wcr_core::chara::Mob::from_node(id, root);
            let portrait = charsim.mob_portrait(document_path, root, image);
            let locations = charsim.mob_locations(id);
            let title = charsim
                .linker
                .mob(id)
                .map_or_else(|| format!("{id}"), |entry| entry.name.clone());
            Ok((
                wcr_core::chara::tooltip::mob_card(&mob, &charsim.linker, portrait, &locations),
                title,
            ))
        }
        CharaSimKind::Npc => {
            let npc = wcr_core::chara::Npc::from_node(id, root);
            let portrait = charsim.npc_portrait(document_path, root, image);
            let locations = charsim.npc_locations(id);
            let title = charsim
                .linker
                .npc(id)
                .map_or_else(|| format!("{id}"), |entry| entry.name.clone());
            Ok((
                wcr_core::chara::tooltip::npc_card(&npc, &charsim.linker, portrait, &locations),
                title,
            ))
        }
        CharaSimKind::SetItem => {
            let set = wcr_core::chara::SetItem::from_node(id, root);
            // 세트 효과의 잠재 옵션 참조를 먼저 전부 해석한다(카드 빌더는 콜백만 쓴다).
            let mut resolved = BTreeMap::new();
            for effect in set.effects.values() {
                for prop in &effect.props {
                    let wcr_core::chara::setitem::SetItemEffectProp::Option(options) = prop else {
                        continue;
                    };
                    for option in options {
                        if let Some(potential) = charsim.potential(*option, 0) {
                            resolved.insert((option.option, option.level), potential);
                        }
                    }
                }
            }
            let lookup = |option: wcr_core::chara::setitem::OptionRef| {
                resolved.get(&(option.option, option.level)).cloned()
            };
            let title = set
                .name
                .clone()
                .or_else(|| {
                    charsim
                        .linker
                        .get(wcr_core::string_linker::StringTable::SetItem, id)
                        .map(|entry| entry.name.clone())
                })
                .unwrap_or_else(|| format!("세트 {id}"));
            Ok((
                wcr_core::chara::tooltip::setitem_card(&set, &charsim.linker, &lookup),
                title,
            ))
        }
    }
}
