//! 선택한 노드 → `TooltipCard` → 미리보기 텍스처 (CHR-10).
//!
//! `AppState`(1,500줄)에 섞여 있던 카드 조합 290줄을 여기로 옮겼다. 상태(`Document`)와
//! 캐시(`CharaSimState`)를 따로 받으므로 `AppState`를 빌리지 않고도 검사할 수 있다.

use std::path::Path;

use wcr_core::chara::potential::OptionRef;
use wcr_core::chara::tooltip::{GearCardSources, TooltipCard};

use super::{CharaSimKind, CharaSimState, classify_in_area, find_model_root, model_name};
use crate::Document;
use crate::path::NodePath;

/// 선택 노드의 카드를 만들어 미리보기로 올린다.
///
/// 실패하면 `charsim.error`에 이유를 남기고 `cache_key`를 기록한다(같은 선택에서 매 프레임
/// `ensure_open`·탐색을 되풀이하지 않는다).
pub(crate) fn build_card(
    document: &mut Document,
    charsim: &mut CharaSimState,
    path: &NodePath,
    area: CharaSimKind,
    document_path: &Path,
    ctx: &egui::Context,
    key: &str,
) {
    match build(document, charsim, path, area, document_path) {
        Ok((card, title, kind, grade)) => {
            if let Err(error) = charsim.build_preview(ctx, key, kind, grade, card, title) {
                charsim.set_error(key, error);
            }
        }
        Err(error) => charsim.set_error(key, error),
    }
}

fn build(
    document: &mut Document,
    charsim: &mut CharaSimState,
    path: &NodePath,
    area: CharaSimKind,
    document_path: &Path,
) -> Result<
    (
        TooltipCard,
        String,
        CharaSimKind,
        Option<wcr_core::chara::GearGrade>,
    ),
    String,
> {
    let (image_path, inner) = document
        .image_ancestor(path)
        .ok_or_else(|| "이미지 노드가 아니다".to_owned())?;
    document.ensure_open(&image_path)?;
    let image = document.open_image_for(path)?;
    let inner_path = inner.name_path();
    let image_name = image_path
        .last()
        .map_or(String::new(), |step| step.name.clone());

    // 선택이 `info/price`처럼 깊어도 모델 이름(`01002000.img`)으로 종류를 확정한다.
    // 이렇게 해야 `Item.wz` 안의 장비 픽스처가 빈 아이템 카드로 가지 않는다.
    let model = model_name(&image_name, &inner_path);
    let kind = classify_in_area(area, &model).map_or(area, |(kind, _)| kind);

    let Some((model_path, id)) = find_model_root(kind, &image.root, &image_name, &inner_path)
    else {
        return Err(format!(
            "{}에서 {} 모델을 찾지 못했다 (선택: {}, 이미지 루트 '{}({}자식)', 안쪽 '{}')",
            image_path.key(),
            kind.label(),
            path.display(),
            image.root.name,
            image.root.children.len(),
            inner_path
        ));
    };
    let root = if model_path.is_empty() {
        &image.root
    } else {
        image
            .root
            .find_path(&model_path)
            .ok_or_else(|| format!("이미지 안에서 {model_path}를 찾지 못했다"))?
    };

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
            let sources = GearCardSources {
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
                kind,
                Some(gear.grade),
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
                kind,
                None,
            ))
        }
        CharaSimKind::Skill => {
            let skill = wcr_core::chara::Skill::from_node(id, root);
            // `level_cap()`은 컴뱃오더스·V스킬의 100 상한을 반영한다(`max_level()`만 쓰면 100을 못 쓴다).
            let cap = skill.level_cap().max(0);
            charsim.skill_max = cap;
            if !charsim.skill_level_chosen && cap > 0 && charsim.skill_level == 0 {
                // 사용자가 아직 고르지 않았으면 1레벨 카드를 보여 준다(0은 고를 수 있다).
                charsim.skill_level = 1;
            }
            charsim.skill_level = charsim.skill_level.clamp(0, cap);
            let level = charsim.skill_level;
            let text = charsim.linker.skill_text(id);
            let title = text
                .map(|text| text.name.clone())
                .or_else(|| {
                    charsim
                        .linker
                        .get(wcr_core::string_linker::StringTable::Skill, id)
                        .map(|entry| entry.name.clone())
                })
                .unwrap_or_else(|| format!("{id}"));
            Ok((
                wcr_core::chara::tooltip::skill_card(&skill, text, level, &charsim.linker),
                title,
                kind,
                None,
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
                kind,
                None,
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
                kind,
                None,
            ))
        }
        CharaSimKind::SetItem => {
            let set = wcr_core::chara::SetItem::from_node(id, root);
            // 세트 효과의 잠재 옵션 참조를 먼저 전부 해석한다(카드 빌더는 콜백만 쓴다).
            let mut resolved = std::collections::BTreeMap::new();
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
            let lookup = |option: OptionRef| resolved.get(&(option.option, option.level)).cloned();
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
                kind,
                None,
            ))
        }
    }
}
