//! 몹 모델 (CHR-04) — 원본 `Mob.cs`, `MobElemAttr.cs`.
//!
//! `Mob/<7자리>.img`의 `info`를 읽는다. 이름은 `String.wz`의 `Mob.img`에서 오고
//! (`StringLinker::mob`), 그림은 앱이 `stand/0`·`move/0`·`fly/0`·`info/thumbnail` 캔버스로 고른다
//! (원본 `Mob.Default` 순서와 같다).
//!
//! # 원본과 같은 점
//!
//! * `info`의 정수·불리언·문자열 필드(레벨, HP/MP, 공격력·방어력·방어율, 명중·회피·넉백·경험치,
//!   boss/undead/firstAttack/bodyAttack/… ), `category`, `removeAfter`, `fixedDamage`,
//!   `elemAttr`, `link`, `skeleton`, `jsonLoad`, `revive/0..`.
//! * `PDDamage`/`MDDamage`/`PDRate`/`MDRate`는 **없으면 -1**(원본 초기값).
//! * 속성 표기: `얼번불독성암물` + 저항 기호(×/△/○/◎)를 두 줄로.
//!
//! # 원본과 다른 점(의도)
//!
//! * `info/link`는 정수 또는 숫자 문자열이면 ID로 읽고, 숫자가 아니면 `None`으로 둔다.
//! * `AvatarLook`(아바타 합성)은 Slice 3(아바타 캔버스, AVT-01)로 미룬다. 여기서는 노드가
//!   있는지만 기록한다.

use wcr_wz::WzNode;

use crate::chara::value::{read_i64, read_int, read_link_id, read_string};

/// 속성 저항(원본 `ElemResistance`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ElemResistance {
    /// 보통(○).
    #[default]
    Normal,
    /// 면역(×).
    Immune,
    /// 반감(△).
    Resist,
    /// 약점(◎).
    Weak,
}

impl ElemResistance {
    /// 원본 `GetElemAttrResistString`.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Immune => "×",
            Self::Resist => "△",
            Self::Normal => "○",
            Self::Weak => "◎",
        }
    }
}

/// 몹 속성(원본 `MobElemAttr`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MobElemAttr {
    /// 얼음.
    pub ice: ElemResistance,
    /// 번개.
    pub lightning: ElemResistance,
    /// 불.
    pub fire: ElemResistance,
    /// 독.
    pub poison: ElemResistance,
    /// 성(신성).
    pub holy: ElemResistance,
    /// 암흑.
    pub dark: ElemResistance,
    /// 물리.
    pub physical: ElemResistance,
}

impl MobElemAttr {
    /// 원본 `new MobElemAttr(string)` — `I1L2F0…`처럼 2글자씩 읽는다.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut attr = Self::default();
        let chars: Vec<char> = text.chars().collect();
        for pair in chars.chunks(2) {
            if pair.len() < 2 {
                break;
            }
            let resistance = match pair[1] {
                '1' => ElemResistance::Immune,
                '2' => ElemResistance::Resist,
                '3' => ElemResistance::Weak,
                _ => ElemResistance::Normal,
            };
            match pair[0] {
                'I' => attr.ice = resistance,
                'L' => attr.lightning = resistance,
                'F' => attr.fire = resistance,
                'S' => attr.poison = resistance,
                'H' => attr.holy = resistance,
                'D' => attr.dark = resistance,
                'P' => attr.physical = resistance,
                _ => {}
            }
        }
        attr
    }

    /// 두 줄 문구(원본 `GetElemAttrString`): 머리글과 기호.
    #[must_use]
    pub fn text_rows(self) -> [String; 2] {
        let symbols = [
            self.ice,
            self.lightning,
            self.fire,
            self.poison,
            self.holy,
            self.dark,
            self.physical,
        ];
        [
            "얼번불독성암물".to_owned(),
            symbols.iter().map(|value| value.symbol()).collect(),
        ]
    }
}

/// 몹 하나(원본 `Mob`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mob {
    /// 몹 ID.
    pub id: i32,
    /// 레벨.
    pub level: i32,
    /// `defaultHP`(문자열 그대로).
    pub default_hp: Option<String>,
    /// `defaultMP`.
    pub default_mp: Option<String>,
    /// `finalmaxHP`(문자열 그대로 — 콤마가 찍힌 값이 온다).
    pub final_max_hp: Option<String>,
    /// `finalmaxMP`.
    pub final_max_mp: Option<String>,
    /// `maxHP`.
    pub max_hp: i64,
    /// `maxMP`.
    pub max_mp: i64,
    /// HP 회복.
    pub hp_recovery: i32,
    /// MP 회복.
    pub mp_recovery: i32,
    /// 이동 속도.
    pub speed: Option<i32>,
    /// 비행 속도.
    pub fly_speed: Option<i32>,
    /// 물리 공격력.
    pub padamage: i32,
    /// 마법 공격력.
    pub madamage: i32,
    /// 물리 방어력(없으면 -1).
    pub pddamage: i32,
    /// 마법 방어력(없으면 -1).
    pub mddamage: i32,
    /// 물리 방어율(없으면 -1).
    pub pdrate: i32,
    /// 마법 방어율(없으면 -1).
    pub mdrate: i32,
    /// 명중치.
    pub acc: i32,
    /// 회피치.
    pub eva: i32,
    /// 넉백.
    pub pushed: i32,
    /// 경험치.
    pub exp: i32,
    /// 보스.
    pub boss: bool,
    /// 언데드.
    pub undead: bool,
    /// 분류.
    pub category: i32,
    /// 선제공격.
    pub first_attack: bool,
    /// 바디어택.
    pub body_attack: bool,
    /// 생성 후 자동 소멸(초).
    pub remove_after: i32,
    /// 몹의 데미지를 받음.
    pub damaged_by_mob: bool,
    /// 무적.
    pub invincible: bool,
    /// 공격하지 않음.
    pub not_attack: bool,
    /// 고정 데미지.
    pub fixed_damage: i32,
    /// 속성.
    pub elem_attr: MobElemAttr,
    /// 링크 몹 ID.
    pub link: Option<i32>,
    /// 스켈레톤.
    pub skeleton: bool,
    /// JSON 로드 여부.
    pub json_load: bool,
    /// 죽을 때 소환하는 몹.
    pub revive: Vec<i32>,
    /// 아바타 합성 정보가 있는가(`info/avatarLook`).
    pub has_avatar_look: bool,
}

impl Default for Mob {
    fn default() -> Self {
        Self {
            id: -1,
            level: 0,
            default_hp: None,
            default_mp: None,
            final_max_hp: None,
            final_max_mp: None,
            max_hp: 0,
            max_mp: 0,
            hp_recovery: 0,
            mp_recovery: 0,
            speed: None,
            fly_speed: None,
            padamage: 0,
            madamage: 0,
            pddamage: -1,
            mddamage: -1,
            pdrate: -1,
            mdrate: -1,
            acc: 0,
            eva: 0,
            pushed: 0,
            exp: 0,
            boss: false,
            undead: false,
            category: 0,
            first_attack: false,
            body_attack: false,
            remove_after: 0,
            damaged_by_mob: false,
            invincible: false,
            not_attack: false,
            fixed_damage: 0,
            elem_attr: MobElemAttr::default(),
            link: None,
            skeleton: false,
            json_load: false,
            revive: Vec::new(),
            has_avatar_look: false,
        }
    }
}

impl Mob {
    /// `.img` 이름에서 몹 ID를 꺼낸다(원본 `^(\d{7})\.img$`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img").unwrap_or(name);
        if stem.len() != 7 || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// `info`를 가진 노드에서 만든다.
    #[must_use]
    pub fn from_node(id: i32, node: &WzNode) -> Self {
        let mut mob = Self {
            id,
            ..Self::default()
        };
        let Some(info) = node.find("info") else {
            return mob;
        };
        for prop in &info.children {
            match prop.name.as_str() {
                "level" => mob.level = read_int(prop).unwrap_or(0),
                "defaultHP" => mob.default_hp = read_string(prop),
                "defaultMP" => mob.default_mp = read_string(prop),
                "finalmaxHP" => mob.final_max_hp = read_string(prop),
                "finalmaxMP" => mob.final_max_mp = read_string(prop),
                "maxHP" => mob.max_hp = read_i64(prop).unwrap_or(0),
                "maxMP" => mob.max_mp = read_i64(prop).unwrap_or(0),
                "hpRecovery" => mob.hp_recovery = read_int(prop).unwrap_or(0),
                "mpRecovery" => mob.mp_recovery = read_int(prop).unwrap_or(0),
                "speed" => mob.speed = read_int(prop),
                "flySpeed" => mob.fly_speed = read_int(prop),
                "PADamage" => mob.padamage = read_int(prop).unwrap_or(0),
                "MADamage" => mob.madamage = read_int(prop).unwrap_or(0),
                "PDDamage" => mob.pddamage = read_int(prop).unwrap_or(0),
                "MDDamage" => mob.mddamage = read_int(prop).unwrap_or(0),
                "PDRate" => mob.pdrate = read_int(prop).unwrap_or(0),
                "MDRate" => mob.mdrate = read_int(prop).unwrap_or(0),
                "acc" => mob.acc = read_int(prop).unwrap_or(0),
                "eva" => mob.eva = read_int(prop).unwrap_or(0),
                "pushed" => mob.pushed = read_int(prop).unwrap_or(0),
                "exp" => mob.exp = read_int(prop).unwrap_or(0),
                "boss" => mob.boss = read_int(prop).unwrap_or(0) != 0,
                "undead" => mob.undead = read_int(prop).unwrap_or(0) != 0,
                "firstAttack" => mob.first_attack = read_int(prop).unwrap_or(0) != 0,
                "bodyAttack" => mob.body_attack = read_int(prop).unwrap_or(0) != 0,
                "category" => mob.category = read_int(prop).unwrap_or(0),
                "removeAfter" => mob.remove_after = read_int(prop).unwrap_or(0),
                "damagedByMob" => mob.damaged_by_mob = read_int(prop).unwrap_or(0) != 0,
                "invincible" => mob.invincible = read_int(prop).unwrap_or(0) != 0,
                "notAttack" => mob.not_attack = read_int(prop).unwrap_or(0) != 0,
                "fixedDamage" => mob.fixed_damage = read_int(prop).unwrap_or(0),
                "elemAttr" => {
                    mob.elem_attr =
                        MobElemAttr::parse(read_string(prop).unwrap_or_default().as_str());
                }
                "link" => mob.link = read_link_id(prop),
                "skeleton" => mob.skeleton = read_int(prop).unwrap_or(0) != 0,
                "jsonLoad" => mob.json_load = read_int(prop).unwrap_or(0) != 0,
                "avatarLook" => mob.has_avatar_look = true,
                "revive" => {
                    for revive in crate::chara::value::indexed_children(prop) {
                        mob.revive.push(read_int(revive).unwrap_or(0));
                    }
                }
                _ => {}
            }
        }
        mob
    }

    /// 카드에 쓰는 HP 문자열(원본 `finalmaxHP` 우선, 비어 있으면 `maxHP`에 콤마).
    #[must_use]
    pub fn hp_text(&self) -> String {
        self.final_max_hp
            .as_deref()
            .filter(|text| !text.is_empty())
            .map_or_else(|| comma_separators(self.max_hp), str::to_owned)
    }

    /// 카드에 쓰는 MP 문자열.
    #[must_use]
    pub fn mp_text(&self) -> String {
        self.final_max_mp
            .as_deref()
            .filter(|text| !text.is_empty())
            .map_or_else(|| comma_separators(self.max_mp), str::to_owned)
    }
}

/// 1000단위 콤마(원본 `AddCommaSeparators` + `N0` 서식).
#[must_use]
pub fn comma_separators(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if negative {
        out.insert(0, '-');
    }
    out
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{ElemResistance, Mob, MobElemAttr, comma_separators};

    fn mob_node() -> WzNode {
        let mut node = WzNode::directory("0100100.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("level", 10));
        info.push(WzNode::string("finalmaxHP", "1,250"));
        info.push(WzNode::int("maxHP", 1250));
        info.push(WzNode::int("PADamage", 30));
        info.push(WzNode::int("PDDamage", 5));
        info.push(WzNode::int("exp", 12));
        info.push(WzNode::int("boss", 1));
        info.push(WzNode::string("elemAttr", "I1L2F0S0H0D3P0"));
        info.push(WzNode::int("link", 100_101));
        let mut revive = WzNode::directory("revive");
        revive.push(WzNode::int("0", 100_200));
        revive.push(WzNode::int("1", 100_200));
        info.push(revive);
        node.push(info);
        node
    }

    #[test]
    fn parses_info_fields_like_upstream_defaults() {
        let mob = Mob::from_node(100_100, &mob_node());
        assert_eq!(mob.level, 10);
        assert_eq!(mob.hp_text(), "1,250");
        assert_eq!(mob.padamage, 30);
        assert_eq!(mob.pddamage, 5);
        assert_eq!(mob.mddamage, -1, "없는 방어력은 -1");
        assert!(mob.boss);
        assert_eq!(mob.link, Some(100_101));
        assert_eq!(mob.revive, vec![100_200, 100_200]);
        assert_eq!(mob.elem_attr.ice, ElemResistance::Immune);
        assert_eq!(mob.elem_attr.lightning, ElemResistance::Resist);
        assert_eq!(mob.elem_attr.dark, ElemResistance::Weak);
    }

    #[test]
    fn id_from_name_needs_seven_digits() {
        assert_eq!(Mob::id_from_name("0100100.img"), Some(100_100));
        assert_eq!(Mob::id_from_name("100100.img"), None);
    }

    #[test]
    fn elem_attr_rows_are_names_and_symbols() {
        let attr = MobElemAttr::parse("F1P2");
        let rows = attr.text_rows();
        assert_eq!(rows[0], "얼번불독성암물");
        assert_eq!(rows[1], "○○×○○○△");
        assert_eq!(attr.fire, ElemResistance::Immune);
        assert_eq!(attr.physical, ElemResistance::Resist);
    }

    #[test]
    fn comma_separators_matches_dotnet_n0() {
        assert_eq!(comma_separators(0), "0");
        assert_eq!(comma_separators(999), "999");
        assert_eq!(comma_separators(1_000), "1,000");
        assert_eq!(comma_separators(1_234_567), "1,234,567");
        assert_eq!(comma_separators(-1_500), "-1,500");
    }

    #[test]
    fn empty_final_max_falls_back_and_link_accepts_numeric_strings() {
        let mut node = WzNode::directory("0100100.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("finalmaxHP", ""));
        info.push(WzNode::string("finalmaxMP", ""));
        info.push(WzNode::int("maxHP", 2_500));
        info.push(WzNode::int("maxMP", 1_000));
        info.push(WzNode::string("link", "0100101"));
        node.push(info);
        let mob = Mob::from_node(100_100, &node);
        assert_eq!(mob.hp_text(), "2,500");
        assert_eq!(mob.mp_text(), "1,000");
        assert_eq!(mob.link, Some(100_101));

        let mut bad_link_node = WzNode::directory("0100100.img");
        let mut bad_info = WzNode::directory("info");
        bad_info.push(WzNode::string("link", "not_an_id"));
        bad_link_node.push(bad_info);
        assert_eq!(Mob::from_node(100_100, &bad_link_node).link, None);
    }
}
