//! 맵 모델 (CHR-06) — 원본 `WzComparerR2.Common/CharaSim/Map.cs`.
//!
//! `Map/Map/Map<구역>/<9자리>.img`의 `info`(mapMark·link·barrier·bgm), `miniMap`, `life`(몹·NPC),
//! `portal`, `illuminantCluster`를 읽어 **맵 툴팁**(마을·몹·NPC 목록)과 미니맵 아이콘을 만든다.
//!
//! # 원본과 같은 점
//!
//! * `.img` 이름이 `^(\d{9})\.img$`일 때만 맵이다.
//! * `info/link`가 있으면 연결 맵(`Map/Map/Map<link/100000000>/<link:09>.img`)의
//!   `miniMap`·`life`·`portal`·`illuminantCluster`를 쓴다(찾지 못하면 자기 노드).
//! * `Etc/MapObjectInfo.img/<ID>`가 있으면 몹·NPC 목록을 그것으로 채우고 **life 순회에서
//!   목록을 더 넣지 않는다**(원본 `mapObjectInfoReadied`).
//! * `info/AFKmob/flyingMob`은 몹 목록에 먼저 들어간다.
//! * NPC 미니맵 아이콘 종류: `shop`/`miniMapType == 1` → 1, `2` → 2, `3` → 3,
//!   `trunkPut != -1` → 4. `hide`(life 또는 NPC info)면 아이콘을 넣지 않는다.
//! * 몹 아이콘 y는 나는 몹이면 `y`, 아니면 `cy`.
//! * 포탈: `pt` 2·7(용암/블링크)은 `enchantPortal`로 0/1, 10은 같은 맵/`999999999`+이름이면 2,
//!   아니면 3, 8·11은 `shownAtMinimap`일 때만 3.
//! * `illuminantCluster/*/start` 벡터가 아이콘 좌표.
//!
//! # 원본과 다른 점(의도)
//!
//! * `MiniMapNode`(노드 참조) 대신 미니맵 크기·중심만 기록한다(소유 구조).

use wcr_wz::{WzNode, WzValue};

use crate::chara::link::{NodeLookup, NoLookup, child_int, child_string, lookup};
use crate::chara::value::{read_int_ex as read_int, read_string, read_vector};

/// 미니맵 아이콘 하나(원본 `Map.MiniMapIcon`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MiniMapIcon {
    /// x.
    pub x: i32,
    /// y.
    pub y: i32,
    /// 종류(0 일반, 1 상점, 2 이벤트, 3 이동, 4 창고 …).
    pub kind: i32,
}

/// 맵 하나(원본 `Map`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Map {
    /// 맵 ID.
    pub map_id: i32,
    /// 연결 맵 ID(`info/link`).
    pub link: Option<i32>,
    /// `info/barrier`.
    pub barrier: i32,
    /// `info/barrierArc`.
    pub barrier_arc: i32,
    /// `info/barrierAut`.
    pub barrier_aut: i32,
    /// 미니맵 폭.
    pub minimap_width: i32,
    /// 미니맵 높이.
    pub minimap_height: i32,
    /// 미니맵 중심 x.
    pub minimap_center_x: i32,
    /// 미니맵 중심 y.
    pub minimap_center_y: i32,
    /// 미니맵이 있는가(`miniMap` 노드).
    pub has_minimap: bool,
    /// 맵 표식(`info/mapMark`).
    pub map_mark: Option<String>,
    /// 배경 음악(`info/bgm`).
    pub bgm: Option<String>,
    /// 몹 ID.
    pub mobs: Vec<i32>,
    /// NPC ID.
    pub npcs: Vec<i32>,
    /// 미니맵 NPC 아이콘.
    pub minimap_npcs: Vec<MiniMapIcon>,
    /// 미니맵 몹 아이콘.
    pub minimap_mobs: Vec<MiniMapIcon>,
    /// 미니맵 포탈 아이콘.
    pub minimap_portals: Vec<MiniMapIcon>,
    /// 미니맵 조명 덩어리 아이콘.
    pub minimap_illuminant_clusters: Vec<MiniMapIcon>,
}

impl Map {
    /// `.img` 이름에서 맵 ID를 꺼낸다(원본 `^(\d{9})\.img$`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img")?;
        if stem.len() != 9 || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// 노드에서 맵을 만든다(원본 `Map.CreateFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        Self::from_node_with(node, &NoLookup)
    }

    /// 조회기를 쓰는 `from_node`(원본 `findNode` 인자).
    #[must_use]
    pub fn from_node_with<L: NodeLookup + ?Sized>(node: &WzNode, find: &L) -> Option<Self> {
        let map_id = Self::id_from_name(&node.name)?;
        let mut map = Self {
            map_id,
            ..Self::default()
        };
        if let Some(info) = node.find("info") {
            for prop in &info.children {
                match prop.name.as_str() {
                    "mapMark" => map.map_mark = read_string(prop),
                    "link" => map.link = read_int(prop),
                    "barrier" => map.barrier = read_int(prop).unwrap_or(0),
                    "barrierArc" => map.barrier_arc = read_int(prop).unwrap_or(0),
                    "barrierAut" => map.barrier_aut = read_int(prop).unwrap_or(0),
                    "bgm" => map.bgm = read_string(prop),
                    _ => {}
                }
            }
            let flying = info
                .find("AFKmob")
                .and_then(|afk| afk.find("flyingMob"))
                .and_then(read_int)
                .unwrap_or(0);
            if flying != 0 {
                map.mobs.push(flying);
            }
        }

        // 연결 맵: `Map/Map/Map<구역>/<ID>.img`.
        let linked = map
            .link
            .and_then(|link| lookup(find, &format!("Map/Map/Map{}/{link:09}.img", link / 100_000_000)));
        let linked = linked.unwrap_or(node);

        if let Some(mini) = linked.find("miniMap") {
            map.has_minimap = true;
            map.minimap_width = child_int(Some(mini), "width", 0);
            map.minimap_height = child_int(Some(mini), "height", 0);
            map.minimap_center_x = child_int(Some(mini), "centerX", 0);
            map.minimap_center_y = child_int(Some(mini), "centerY", 0);
        }

        let mut readied = false;
        if let Some(map_info) = lookup(find, &format!("Etc/MapObjectInfo.img/{}", map.map_id)) {
            if let Some(mobs) = map_info.find("mob") {
                for value in &mobs.children {
                    if let Some(id) = read_int(value) {
                        map.mobs.push(id);
                    }
                }
            }
            if let Some(npcs) = map_info.find("npc") {
                for value in &npcs.children {
                    if let Some(id) = read_int(value) {
                        map.npcs.push(id);
                    }
                }
            }
            readied = true;
        }

        if let Some(life) = linked.find("life") {
            for entry in &life.children {
                let life_type = child_string(Some(entry), "type");
                let life_id = child_int(Some(entry), "id", 0);
                if life_id == 0 {
                    continue;
                }
                match life_type.as_deref() {
                    Some("n") => {
                        if !readied && !map.npcs.contains(&life_id) {
                            map.npcs.push(life_id);
                        }
                        let mut icon = MiniMapIcon {
                            x: child_int(Some(entry), "x", 0),
                            y: child_int(Some(entry), "y", 0),
                            kind: 0,
                        };
                        let npc_info = lookup(find, &format!("Npc/{life_id:07}.img/info"));
                        if let Some(npc_info) = npc_info {
                            let shop = child_int(Some(npc_info), "shop", 0);
                            let mini_type = child_int(Some(npc_info), "miniMapType", 0);
                            if shop != 0 || mini_type == 1 {
                                icon.kind = 1;
                            } else if mini_type == 2 {
                                icon.kind = 2;
                            } else if mini_type == 3 {
                                icon.kind = 3;
                            } else if child_int(Some(npc_info), "trunkPut", -1) != -1 {
                                icon.kind = 4;
                            }
                        }
                        let hide = child_int(Some(entry), "hide", 0) != 0
                            || npc_info.is_some_and(|info| child_int(Some(info), "hide", 0) != 0);
                        if !hide {
                            map.minimap_npcs.push(icon);
                        }
                    }
                    Some("m") => {
                        if !readied && !map.mobs.contains(&life_id) {
                            map.mobs.push(life_id);
                        }
                        let can_fly = lookup(find, &format!("Mob/{life_id:07}.img"))
                            .is_some_and(|mob| mob.find("fly").is_some());
                        map.minimap_mobs.push(MiniMapIcon {
                            x: child_int(Some(entry), "x", 0),
                            y: child_int(Some(entry), if can_fly { "y" } else { "cy" }, 0),
                            kind: 0,
                        });
                    }
                    _ => {}
                }
            }
        }

        if let Some(portals) = linked.find("portal") {
            for portal in &portals.children {
                let mut icon = MiniMapIcon {
                    x: child_int(Some(portal), "x", 0),
                    y: child_int(Some(portal), "y", 0),
                    kind: 0,
                };
                match child_int(Some(portal), "pt", -1) {
                    2 | 7 => {
                        icon.kind = if child_int(Some(portal), "enchantPortal", 0) != 0 {
                            1
                        } else {
                            0
                        };
                        map.minimap_portals.push(icon);
                    }
                    10 => {
                        let to_map = child_int(Some(portal), "tm", 0);
                        let to_name = child_string(Some(portal), "tn");
                        icon.kind = if to_map == map.map_id
                            || (to_map == 999_999_999
                                && to_name.is_some_and(|name| !name.is_empty()))
                        {
                            2
                        } else {
                            3
                        };
                        map.minimap_portals.push(icon);
                    }
                    8 | 11 => {
                        icon.kind = 3;
                        if child_int(Some(portal), "shownAtMinimap", 0) != 0 {
                            map.minimap_portals.push(icon);
                        }
                    }
                    _ => {}
                }
            }
        }

        if let Some(clusters) = linked.find("illuminantCluster") {
            for cluster in &clusters.children {
                if let Some(start) = cluster.find("start")
                    && let Some((x, y)) = read_vector(start)
                {
                    map.minimap_illuminant_clusters.push(MiniMapIcon {
                        x,
                        y,
                        kind: 0,
                    });
                }
            }
        }

        Some(map)
    }

    /// 몹·NPC·포탈 아이콘 총수(진단용).
    #[must_use]
    pub fn minimap_icon_count(&self) -> usize {
        self.minimap_npcs.len()
            + self.minimap_mobs.len()
            + self.minimap_portals.len()
            + self.minimap_illuminant_clusters.len()
    }
}

/// 노드가 미니맵 아이콘 좌표 벡터인지(테스트·앱 도우미).
#[must_use]
pub fn start_vector(node: &WzNode) -> Option<(i32, i32)> {
    match node.value {
        WzValue::Vector { x, y } => Some((x, y)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use wcr_wz::{WzNode, WzValue};

    use super::{Map, MiniMapIcon};
    use crate::chara::link::NodeLookup;

    struct Bag<'a> {
        nodes: BTreeMap<String, &'a WzNode>,
    }

    impl NodeLookup for Bag<'_> {
        fn find(&self, path: &str) -> Option<&WzNode> {
            self.nodes.get(path).copied()
        }
    }

    fn map_image() -> WzNode {
        let mut node = WzNode::directory("100000000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("mapMark", "마을"));
        info.push(WzNode::string("bgm", "Bgm00/GoPicnic"));
        info.push(WzNode::int("barrier", 1));
        let mut afk = WzNode::directory("AFKmob");
        afk.push(WzNode::int("flyingMob", 100_200));
        info.push(afk);
        node.push(info);

        let mut mini = WzNode::directory("miniMap");
        mini.push(WzNode::int("width", 300));
        mini.push(WzNode::int("height", 200));
        mini.push(WzNode::int("centerX", 10));
        mini.push(WzNode::int("centerY", -20));
        node.push(mini);

        let mut life = WzNode::directory("life");
        let mut npc = WzNode::directory("0");
        npc.push(WzNode::string("type", "n"));
        npc.push(WzNode::int("id", 1_000_000));
        npc.push(WzNode::int("x", 5));
        npc.push(WzNode::int("y", 6));
        life.push(npc);
        let mut mob = WzNode::directory("1");
        mob.push(WzNode::string("type", "m"));
        mob.push(WzNode::int("id", 100_100));
        mob.push(WzNode::int("x", 7));
        mob.push(WzNode::int("cy", -3));
        life.push(mob);
        node.push(life);

        let mut portal = WzNode::directory("portal");
        let mut p0 = WzNode::directory("0");
        p0.push(WzNode::int("x", 1));
        p0.push(WzNode::int("y", 2));
        p0.push(WzNode::int("pt", 2));
        p0.push(WzNode::int("enchantPortal", 1));
        portal.push(p0);
        let mut p1 = WzNode::directory("1");
        p1.push(WzNode::int("pt", 10));
        p1.push(WzNode::int("tm", 100_000_000));
        portal.push(p1);
        let mut p2 = WzNode::directory("2");
        p2.push(WzNode::int("pt", 8));
        p2.push(WzNode::int("shownAtMinimap", 0));
        portal.push(p2);
        node.push(portal);

        let mut clusters = WzNode::directory("illuminantCluster");
        let mut cluster = WzNode::directory("0");
        cluster.push(WzNode::new(
            "start",
            WzValue::Vector { x: 11, y: 12 },
        ));
        clusters.push(cluster);
        node.push(clusters);
        node
    }

    #[test]
    fn parses_map_with_npc_mob_and_portal_icons() {
        let node = map_image();
        let mut npc_info = WzNode::directory("info");
        npc_info.push(WzNode::int("shop", 1));
        let bag = Bag {
            nodes: BTreeMap::from([(
                "Npc/1000000.img/info".to_owned(),
                &npc_info,
            )]),
        };
        let map = Map::from_node_with(&node, &bag).expect("map");
        assert_eq!(map.map_id, 100_000_000);
        assert_eq!(map.map_mark.as_deref(), Some("마을"));
        assert_eq!(map.bgm.as_deref(), Some("Bgm00/GoPicnic"));
        assert_eq!(map.barrier, 1);
        assert!(map.has_minimap);
        assert_eq!(map.minimap_width, 300);
        assert_eq!(map.minimap_center_y, -20);
        assert_eq!(map.mobs, vec![100_200, 100_100]);
        assert_eq!(map.npcs, vec![1_000_000]);
        assert_eq!(
            map.minimap_npcs[0],
            MiniMapIcon {
                x: 5,
                y: 6,
                kind: 1
            }
        );
        assert_eq!(map.minimap_mobs[0].y, -3, "나는 몹이 아니면 cy");
        assert_eq!(map.minimap_portals.len(), 2, "shownAtMinimap=0인 pt8은 뺀다");
        assert_eq!(map.minimap_portals[0].kind, 1);
        assert_eq!(map.minimap_portals[1].kind, 2);
        assert_eq!(map.minimap_illuminant_clusters[0].x, 11);
    }

    #[test]
    fn map_object_info_replaces_life_lists() {
        let node = map_image();
        let mut object_info = WzNode::directory("100000000");
        let mut mobs = WzNode::directory("mob");
        mobs.push(WzNode::int("0", 100_300));
        object_info.push(mobs);
        let mut npcs = WzNode::directory("npc");
        npcs.push(WzNode::int("0", 1_000_003));
        object_info.push(npcs);
        let bag = Bag {
            nodes: BTreeMap::from([(
                "Etc/MapObjectInfo.img/100000000".to_owned(),
                &object_info,
            )]),
        };
        let map = Map::from_node_with(&node, &bag).expect("map");
        assert_eq!(map.mobs, vec![100_200, 100_300], "life의 몹은 더하지 않는다");
        assert_eq!(map.npcs, vec![1_000_003]);
        // 아이콘은 life에서 그대로 만든다.
        assert_eq!(map.minimap_npcs.len(), 1);
        assert_eq!(map.minimap_mobs.len(), 1);
    }

    #[test]
    fn link_uses_linked_map() {
        let mut linked = WzNode::directory("100000001.img");
        let mut mini = WzNode::directory("miniMap");
        mini.push(WzNode::int("width", 999));
        linked.push(mini);

        let mut node = WzNode::directory("100000002.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("link", 100_000_001));
        node.push(info);
        let bag = Bag {
            nodes: BTreeMap::from([(
                "Map/Map/Map1/100000001.img".to_owned(),
                &linked,
            )]),
        };
        let map = Map::from_node_with(&node, &bag).expect("map");
        assert_eq!(map.map_id, 100_000_002);
        assert_eq!(map.link, Some(100_000_001));
        assert_eq!(map.minimap_width, 999);
    }

    #[test]
    fn non_nine_digit_names_are_not_maps() {
        assert!(Map::from_node(&WzNode::directory("10000000.img")).is_none());
        assert_eq!(Map::id_from_name("100000000.img"), Some(100_000_000));
    }
}
