//! 선택한 노드 → `TooltipCard` → 미리보기 텍스처 (CHR-10).
//!
//! `AppState`(1,500줄)에 섞여 있던 카드 조합 290줄을 여기로 옮겼다. 상태(`Document`)와
//! 캐시(`CharaSimState`)를 따로 받으므로 `AppState`를 빌리지 않고도 검사할 수 있다.
//!
//! Slice 3에서 문서를 **다시 보는** 두 가지가 붙었다(원본 `SkillPropertyResolver`·
//! `Mob.CreateFromNode`의 `linkNode`):
//!
//! * `#[스킬ID]속성` 참조 — 참조 스킬 노드를 열어 속성 식을 모은다([`cross_skills`]).
//! * `info/link` 그림 — 연결된 몹/NPC 이미지의 그림을 쓴다([`linked_portrait`]).
//!
//! 둘 다 `Document`를 빌려야 하므로, 이미지 대여(`&WzImage`)는 **짧은 블록 안에서만** 유지한다.

use std::collections::BTreeMap;
use std::path::Path;

use wcr_core::chara::potential::OptionRef;
use wcr_core::chara::skill::Skill;
use wcr_core::chara::tooltip::{GearCardSources, TooltipCard};
use wcr_core::string_linker::SkillText;
use wcr_core::summary::{ResolvedProperty, SkillPropertySource, referenced_skills};
use wcr_wz::{WzImage, WzNode, WzValue};

use super::{CharaSimKind, CharaSimState, resolve_model_root};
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

pub(crate) fn build(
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
    let inner_path = inner.name_path();
    let image_name = image_path
        .last()
        .map_or(String::new(), |step| step.name.clone());

    // 선택이 `info/price`처럼 깊어도 모델 이름(`01002000.img`)으로 종류를 확정한다.
    // 이렇게 해야 `Item.wz` 안의 장비 픽스처가 빈 아이템 카드로 가지 않는다.
    // (분류→모델 루트→재분류 순서는 [`resolve_model_root`]가 맡는다.)
    let (kind, model_path, id) = {
        let image = document.open_image_for(path)?;
        resolve_model_root(area, &image.root, &image_name, &inner_path).ok_or_else(|| {
            format!(
                "{}에서 {} 모델을 찾지 못했다 (선택: {}, 이미지 루트 '{}({}자식)', 안쪽 '{}')",
                image_path.key(),
                area.label(),
                path.display(),
                image.root.name,
                image.root.children.len(),
                inner_path
            )
        })?
    };

    match kind {
        CharaSimKind::Gear => {
            let (gear, icon) = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                let gear = wcr_core::chara::Gear::from_node(id, root)
                    .map_err(|error| format!("장비를 읽지 못했다: {error}"))?;
                let icon = charsim.icon(document_path, root, image);
                (gear, icon)
            };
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
            let (item, icon) = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                let item = wcr_core::chara::Item::from_node(id, root)
                    .map_err(|error| format!("아이템을 읽지 못했다: {error}"))?;
                let icon = charsim.icon(document_path, root, image);
                (item, icon)
            };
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
            if charsim.last_skill_id != Some(id) {
                if charsim.last_skill_id.is_some() {
                    charsim.skill_level = 0;
                    charsim.skill_level_chosen = false;
                }
                charsim.last_skill_id = Some(id);
            }
            let (skill, level) = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                let skill = Skill::from_node(id, root);
                // `level_cap()`은 컴뱃오더스·V스킬의 100 상한을 반영한다(`max_level()`만 쓰면 100을 못 쓴다).
                let cap = skill.level_cap().max(0);
                charsim.skill_max = cap;
                if !charsim.skill_level_chosen && cap > 0 && charsim.skill_level == 0 {
                    // 사용자가 아직 고르지 않았으면 1레벨 카드를 보여 준다(0은 고를 수 있다).
                    charsim.skill_level = 1;
                }
                charsim.skill_level = charsim.skill_level.clamp(0, cap);
                let level = charsim.skill_level;
                (skill, level)
            };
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
            // `#[스킬ID]속성` 참조는 참조 스킬 노드를 열어야 풀린다(wcr-core는 다른 WZ를 열지 않는다).
            let cross = cross_skills(document, text, &[level, level.saturating_add(1)]);
            charsim.cross_refs = cross.len();
            Ok((
                wcr_core::chara::tooltip::skill_card_with_cross(
                    &skill,
                    text,
                    level,
                    &charsim.linker,
                    Some(&cross),
                ),
                title,
                kind,
                None,
            ))
        }
        CharaSimKind::Mob => {
            let (mob, portrait) = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                let mob = wcr_core::chara::Mob::from_node(id, root);
                let portrait = charsim.mob_portrait(document_path, root, image);
                (mob, portrait)
            };
            // 원본 `Mob.CreateFromNode`는 `info/link`가 있으면 **연결된 몹**의 그림을 쓴다.
            let portrait = portrait.or_else(|| {
                let link = mob.link?;
                linked_portrait(document, charsim, document_path, link, false)
            });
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
            let (npc, portrait) = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                let npc = wcr_core::chara::Npc::from_node(id, root);
                let portrait = charsim.npc_portrait(document_path, root, image);
                (npc, portrait)
            };
            // 원본 `Npc.CreateFromNode`도 `info/link`의 그림을 먼저 본다.
            let portrait = portrait.or_else(|| {
                let link = npc.link?;
                linked_portrait(document, charsim, document_path, link, true)
            });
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
            let set = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                wcr_core::chara::SetItem::from_node(id, root)
            };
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
        // ---- CHR-06: 모델 12종(요약 카드) ----
        CharaSimKind::Achievement => {
            let achievement = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                wcr_core::chara::Achievement::from_node_with_id(id, root)
            };
            let title = charsim
                .linker
                .get(wcr_core::string_linker::StringTable::Achievement, id)
                .map_or_else(|| format!("업적 {id}"), |entry| entry.name.clone());
            Ok((
                wcr_core::chara::tooltip::achievement_card(&achievement, &charsim.linker),
                title,
                kind,
                None,
            ))
        }
        CharaSimKind::Quest => {
            let quest = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                // 원본 `Quest.CreateFromNode(node, findNode, wzf, fromInfoNode: null)`은
                // `QuestInfo`가 없어도 같은 노드의 `Check`/`Act`를 읽는다. 정보 노드 모드
                // (`Quest/QuestInfo.img/<ID>`)는 `Check.img`·`Act.img`를 조회기로 찾는 경우뿐이다.
                if root.find("QuestInfo").is_some()
                    || root.find("Check").is_some()
                    || root.find("Act").is_some()
                {
                    wcr_core::chara::Quest::from_node(root)
                } else {
                    Some(wcr_core::chara::Quest::from_info_node(
                        id,
                        root,
                        &wcr_core::chara::NoLookup,
                    ))
                }
                .ok_or_else(|| format!("{id}: 퀘스트 모델을 읽지 못했다"))?
            };
            let title = charsim
                .linker
                .get(wcr_core::string_linker::StringTable::Quest, id)
                .map(|entry| entry.name.clone())
                .or_else(|| quest.name.clone())
                .unwrap_or_else(|| format!("퀘스트 {id}"));
            let sources = wcr_core::chara::tooltip::QuestSources {
                state: charsim.quest_state,
                ..wcr_core::chara::tooltip::QuestSources::default()
            };
            Ok((
                wcr_core::chara::tooltip::quest_card_with(&quest, &charsim.linker, &sources),
                title,
                kind,
                None,
            ))
        }
        CharaSimKind::Map => {
            // `info/link`만 있는 껍데기 맵은 내용(미니맵·life·portal)이 연결 맵 이미지에 있다
            // (실데이터 링크 맵 4,198건 중 4,185건이 이 모양). 원본 `Map.CreateFromNode`은
            // `findNode`로 연결 이미지를 찾으므로, 같은 문서에서 그 이미지를 열어 모델이 묻는
            // 경로(`Map/Map/Map<구역>/<ID>.img`)로 넘긴다. 원본도 링크는 **한 단계만** 푼다.
            let mut link_bag = wcr_core::chara::NodeBag::new();
            let mut linked_minimap = None;
            let link = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                root.find("info")
                    .and_then(|info| info.find("link"))
                    .and_then(wcr_core::chara::value::read_int_ex)
            };
            if let Some(link) = link
                && link != id
                && (0..=999_999_999).contains(&link)
            {
                let name = format!("{link:09}.img");
                // 배포본은 `Map/Map0/…`이지만 `Map` 폴더 이름이 다를 수 있으므로 같은 이름의
                // 폴더를 먼저 찾고(깊이 4) 없으면 문서 전체를 본다. 맵이 아닌 이미지를 훑지 않게
                // `Map` 폴더를 우선한다.
                let found = map_folder(document.root())
                    .and_then(|(node, folder_path)| find_image_node(node, &folder_path, &name, 4))
                    .or_else(|| find_image_node(document.root(), &NodePath::root(), &name, 3));
                if let Some(linked_path_found) = found
                    && let Ok(linked) = document.open_image_by_path(&linked_path_found.name_path())
                {
                    // 미니맵 그림도 연결 맵의 `miniMap/canvas`다(껍데기 맵에는 없다).
                    linked_minimap =
                        charsim.icon_at(document_path, &linked.root, &linked, &["miniMap/canvas"]);
                    link_bag
                        .insert_image(format!("Map/Map/Map{}/{name}", link / 100_000_000), linked);
                }
            }
            let map = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                wcr_core::chara::Map::from_node_with(root, &link_bag)
                    .ok_or_else(|| format!("{id}: 맵 모델을 읽지 못했다"))?
            };
            let title = charsim
                .linker
                .get(wcr_core::string_linker::StringTable::Map, id)
                .map_or_else(|| format!("맵 {id}"), |entry| entry.name.clone());
            // 미니맵 그림(원본 `Map.MiniMapNode/canvas`)과 맵 마크를 붙인다.
            //
            // 껍데기 맵은 자기 이미지에 `miniMap`이 없다(실데이터 링크 맵 155건 전부). 원본은
            // 연결 맵에서 읽은 `MiniMapNode`를 그리므로 여기서도 연결 이미지를 본다.
            let minimap = {
                let own = {
                    let image = document.open_image_for(path)?;
                    let root = model_root(image, &model_path)?;
                    charsim.icon_at(document_path, root, image, &["miniMap/canvas"])
                };
                own.or(linked_minimap)
            };
            let sources = wcr_core::chara::tooltip::MapSources {
                minimap,
                ..wcr_core::chara::tooltip::MapSources::default()
            };
            Ok((
                wcr_core::chara::tooltip::map_card_with(&map, &charsim.linker, &sources),
                title,
                kind,
                None,
            ))
        }
        CharaSimKind::Reactor => {
            // 원본 `Reactor.InnerCreateFromNode`은 `info/link`가 있으면 `Reactor/{linkID}.img`를
            // 찾아 그 내용을 자기 것으로 쓴다(썸네일·클립 수·이름까지).
            let mut link_bag = wcr_core::chara::NodeBag::new();
            let link = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                root.find("info")
                    .and_then(|info| info.find("link"))
                    .and_then(wcr_core::chara::value::read_int_ex)
            };
            if let Some(link) = link
                && link != id
                && (0..=99_999_999).contains(&link)
            {
                // 모델이 묻는 두 이름(0패딩·그대로) 중 있는 것을 넣는다.
                for name in [format!("{link:07}.img"), format!("{link}.img")] {
                    let found = find_image_node(document.root(), &NodePath::root(), &name, 3);
                    if let Some(found) = found
                        && let Ok(linked) = document.open_image_by_path(&found.name_path())
                    {
                        link_bag.insert_image(format!("Reactor/{name}"), linked);
                        break;
                    }
                }
            }
            let reactor = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                wcr_core::chara::Reactor::from_node_with(root, &link_bag)
                    .ok_or_else(|| format!("{id}: 리액터 모델을 읽지 못했다"))?
            };
            let title = reactor
                .name
                .clone()
                .unwrap_or_else(|| format!("리액터 {id}"));
            // 썸네일은 첫 클립 중 `1×1` 플레이스홀더가 **아닌** 무대의 첫 프레임이다
            // (원본 `Reactor.InnerCreateFromNode`의 `Thumbnail`).
            let thumbnail = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                let mut keys = Vec::new();
                let mut index = 0;
                while let Some(clip) = root.find(&index.to_string()) {
                    if let Some(frame) = clip.find("0")
                        && let WzValue::Canvas(canvas) = &frame.value
                        && (canvas.width > 1 || canvas.height > 1)
                    {
                        keys.push(format!("{index}/0"));
                        break;
                    }
                    index += 1;
                }
                // 그림을 하나도 못 찾으면 원본처럼 그림 없이 둔다.
                let borrowed: Vec<&str> = keys.iter().map(String::as_str).collect();
                charsim.icon_at(document_path, root, image, &borrowed)
            };
            Ok((
                wcr_core::chara::tooltip::reactor_card_with(&reactor, thumbnail),
                title,
                kind,
                None,
            ))
        }
        CharaSimKind::Morph => {
            let morph = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                wcr_core::chara::Morph::from_node(root)
                    .ok_or_else(|| format!("{id}: 모프 모델을 읽지 못했다"))?
            };
            let image = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                let action = morph
                    .default_action
                    .clone()
                    .unwrap_or_else(|| "stand".to_owned());
                let key = format!("{action}/0");
                charsim.icon_at(document_path, root, image, &[key.as_str()])
            };
            Ok((
                wcr_core::chara::tooltip::morph_card_with(&morph, image),
                format!("모프 {id}"),
                kind,
                None,
            ))
        }
        CharaSimKind::Recipe => {
            let recipe = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                wcr_core::chara::Recipe::from_node(root)
                    .ok_or_else(|| format!("{id}: 레시피 모델을 읽지 못했다"))?
            };
            Ok((
                wcr_core::chara::tooltip::recipe_card(&recipe, &charsim.linker),
                format!("레시피 {id}"),
                kind,
                None,
            ))
        }
        CharaSimKind::Familiar => {
            let familiar = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                wcr_core::chara::Familiar::from_node(root)
                    .ok_or_else(|| format!("{id}: 패밀리어 모델을 읽지 못했다"))?
            };
            let title = charsim
                .linker
                .mob(familiar.mob_id)
                .map_or_else(|| format!("패밀리어 {id}"), |entry| entry.name.clone());
            let cover = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                // 원본은 `stand/0`으로 먼저 잡고 `info/portrait`가 있으면 그것으로 덮는다.
                charsim.icon_at(document_path, root, image, &["stand/0", "info/portrait"])
            };
            // 등급(`FamiliarTier`)은 원본에서 **패밀리어 아이템의** `Grade`다
            // (`ItemTooltipRender2`가 `item.Grade`를 넘긴다). 노드 자체를 열 때는 아이템이 없어
            // 등급을 알 수 없으므로 0(보석 없음)이 원본과 같다.
            let sources = wcr_core::chara::tooltip::FamiliarSources { cover, tier: 0 };
            Ok((
                wcr_core::chara::tooltip::familiar_card_with(&familiar, &charsim.linker, &sources),
                title,
                kind,
                None,
            ))
        }
        CharaSimKind::CashPackage => {
            let package = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                // `Etc/CashPackage.img/<ID>`처럼 `SN` 목록만 있는 노드는 그 노드를 패키지 정보로도 쓴다.
                let package_node = root.find("SN").map(|_| root);
                wcr_core::chara::CashPackage::from_node(root, package_node)
                    .ok_or_else(|| format!("{id}: 캐시 패키지를 읽지 못했다"))?
            };
            Ok((
                wcr_core::chara::tooltip::cashpackage_card(&package, &charsim.linker),
                package
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("캐시 패키지 {id}")),
                kind,
                None,
            ))
        }
        CharaSimKind::DamageSkin => {
            let skin = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                wcr_core::chara::DamageSkin::from_node(root)
                    .ok_or_else(|| format!("{id}: 데미지 스킨을 읽지 못했다"))?
            };
            Ok((
                wcr_core::chara::tooltip::damageskin_card(&skin),
                format!("데미지 스킨 {id}"),
                kind,
                None,
            ))
        }
        CharaSimKind::ExclusiveEquip => {
            let equip = {
                let image = document.open_image_for(path)?;
                let root = model_root(image, &model_path)?;
                wcr_core::chara::ExclusiveEquip::from_node(root)
                    .ok_or_else(|| "전용 장비 모델을 읽지 못했다".to_owned())?
            };
            let title = equip
                .info
                .clone()
                .unwrap_or_else(|| format!("전용 장비 {id}"));
            Ok((
                wcr_core::chara::tooltip::exclusive_equip_card(&equip, &charsim.linker),
                title,
                kind,
                None,
            ))
        }
    }
}

/// 이미지 안의 모델 루트(빈 경로면 이미지 루트).
fn model_root<'a>(image: &'a WzImage, model_path: &str) -> Result<&'a WzNode, String> {
    if model_path.is_empty() {
        return Ok(&image.root);
    }
    image
        .root
        .find_path(model_path)
        .ok_or_else(|| format!("이미지 안에서 {model_path}를 찾지 못했다"))
}

/// `#[스킬ID]속성` 참조(`docs/charasim-arch.md` §4 Slice 3).
///
/// 원본 `SkillPropertyResolver.TryResolve(name, skillId, …)`는 `SourceWzNode`에서 참조 스킬을
/// 찾아 그 속성 식을 돌려준다. 다른 스킬 참조는 **그 스킬의 마스터 레벨**로 계산한다
/// (`target.GetCommon(target.MaxLevel)` — 원본 주석: 어느 레벨을 쓸지 알 수 없어 항상 마스터
/// 레벨). 자기 참조만 지금 레벨을 쓴다([`super::build::build`]의 `SkillSources`).
#[derive(Debug, Default)]
pub(crate) struct CrossSkills {
    properties: BTreeMap<(i32, String), ResolvedProperty>,
}

impl SkillPropertySource for CrossSkills {
    fn resolve(&self, _level: i32, _name: &str) -> Option<ResolvedProperty> {
        None
    }

    fn resolve_skill(&self, _level: i32, skill_id: i32, name: &str) -> Option<ResolvedProperty> {
        self.properties
            .get(&(skill_id, name.to_ascii_lowercase()))
            .cloned()
    }
}

impl CrossSkills {
    /// 모은 참조 수(진단·테스트).
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.properties.len()
    }
}

/// 참조 스킬의 속성을 **마스터 레벨**에서 읽는다(원본 다른-스킬 분기).
///
/// 원본은 `target.MaxLevel > 0`일 때만 풀고, 그 레벨의 `GetCommon`을 쓴다.
fn referenced_property(skill: &Skill, name: &str) -> Option<ResolvedProperty> {
    let level = skill.max_level();
    if level <= 0 {
        return None;
    }
    skill
        .property(level, name)
        .map(|expression| ResolvedProperty { expression, level })
}

/// 참조 스킬을 문서에서 찾아 식을 모은다.
///
/// 못 찾은 참조는 그대로 둔다(요약문이 원문을 유지한다 — 원본도 `null`이면 원문).
pub(crate) fn cross_skills(
    document: &Document,
    text: Option<&SkillText>,
    levels: &[i32],
) -> CrossSkills {
    let mut cross = CrossSkills::default();
    let Some(text) = text else {
        return cross;
    };
    let mut wanted: Vec<(i32, String)> = Vec::new();
    if let Some(desc) = text.desc.as_deref() {
        wanted.extend(referenced_skills(desc));
    }
    for level in levels {
        if let Some(summary) = text.summary(*level) {
            wanted.extend(referenced_skills(summary));
        }
    }
    let mut cached_skills: std::collections::HashMap<i32, Option<Skill>> =
        std::collections::HashMap::new();
    for (skill_id, property) in wanted {
        let key = (skill_id, property.to_ascii_lowercase());
        if cross.properties.contains_key(&key) {
            continue;
        }
        let skill = cached_skills
            .entry(skill_id)
            .or_insert_with(|| linked_skill(document, skill_id))
            .as_ref();
        let Some(skill) = skill else {
            continue;
        };
        if let Some(property) = referenced_property(skill, &property) {
            cross.properties.insert(key, property);
        }
    }
    cross
}

/// 문서에서 스킬 ID의 노드를 찾아 모델로 만든다(`Skill/NNN.img/skill/NNNNNNN`).
fn linked_skill(document: &Document, skill_id: i32) -> Option<Skill> {
    let image_name = if skill_id / 10_000_000 == 8 {
        format!("{:03}.img", skill_id / 100)
    } else {
        format!("{:03}.img", skill_id / 10_000)
    };
    let path = find_image_node(document.root(), &NodePath::root(), &image_name, 3)?;
    let image = document.open_image_by_path(&path.name_path()).ok()?;
    let node = image.root.find_path(&format!("skill/{skill_id:07}"))?;
    Some(Skill::from_node(skill_id, node))
}

/// `info/link`가 가리키는 몹/NPC의 그림(원본 `Mob.CreateFromNode`의 `linkNode`).
fn linked_portrait(
    document: &Document,
    charsim: &mut CharaSimState,
    document_path: &Path,
    id: i32,
    npc: bool,
) -> Option<wcr_core::chara::tooltip::IconImage> {
    let name = format!("{id:07}.img");
    let preferred = if npc { "Npc" } else { "Mob" };
    let path = find_image_in_folder(document.root(), preferred, &name, 3)
        .or_else(|| find_image_node(document.root(), &NodePath::root(), &name, 3))?;
    let image = document.open_image_by_path(&path.name_path()).ok()?;
    if npc {
        charsim.npc_portrait(document_path, &image.root, &image)
    } else {
        charsim.mob_portrait(document_path, &image.root, &image)
    }
}

/// `DATA` 폴더 문서에서 최상위 분류 폴더(`Mob`/`Npc` 등) 아래로 먼저 찾는다.
fn find_image_in_folder(
    root: &WzNode,
    folder_name: &str,
    image_name: &str,
    depth: usize,
) -> Option<NodePath> {
    for (index, child) in root.children.iter().enumerate() {
        if child.name.eq_ignore_ascii_case(folder_name)
            && !matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_))
        {
            let folder_path = NodePath::root().join(index, child.name.clone());
            if let Some(found) = find_image_node(child, &folder_path, image_name, depth) {
                return Some(found);
            }
        }
    }
    None
}

/// 문서 루트의 `Map` 폴더(노드, 경로).
fn map_folder(root: &WzNode) -> Option<(&WzNode, NodePath)> {
    for (index, child) in root.children.iter().enumerate() {
        if child.name.eq_ignore_ascii_case("Map") {
            return Some((child, NodePath::root().join(index, child.name.clone())));
        }
    }
    None
}

/// 이름이 같은 이미지 노드를 컨테이너 트리에서 찾는다(깊이 제한 — `_Canvas` 폴더는 건너뛴다).
fn find_image_node(node: &WzNode, path: &NodePath, name: &str, depth: usize) -> Option<NodePath> {
    for (index, child) in node.children.iter().enumerate() {
        if child.name.eq_ignore_ascii_case("_Canvas") {
            continue;
        }
        let child_path = path.join(index, child.name.clone());
        if matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_)) {
            if child.name.eq_ignore_ascii_case(name) {
                return Some(child_path);
            }
            continue;
        }
        if depth > 0
            && let Some(found) = find_image_node(child, &child_path, name, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{cross_skills, linked_skill};
    use crate::Document;
    use wcr_core::string_linker::SkillText;
    use wcr_wz::testkit;

    #[test]
    fn skill_nodes_are_found_by_the_upstream_path() {
        let dir = std::env::temp_dir().join(format!("wcr-cross-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp");
        let path = dir.join("Skill.wz");
        std::fs::write(&path, testkit::sample_skill_cross_wz_bytes()).expect("write");
        let document = Document::open(&path).expect("open");
        let skill = linked_skill(&document, 1_001_002).expect("1001002");
        assert_eq!(skill.property(1, "x").as_deref(), Some("5"));
        assert!(linked_skill(&document, 9_999_999).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cross_reference_expressions_are_collected() {
        let dir = std::env::temp_dir().join(format!("wcr-cross2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp");
        let path = dir.join("Skill.wz");
        std::fs::write(&path, testkit::sample_skill_cross_wz_bytes()).expect("write");
        let document = Document::open(&path).expect("open");
        let text = SkillText {
            name: "참조 스킬".to_owned(),
            h: vec!["공격력 #[1001002]x 증가".to_owned()],
            ..SkillText::default()
        };
        let cross = cross_skills(&document, Some(&text), &[1, 2]);
        assert_eq!(cross.len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }
}
