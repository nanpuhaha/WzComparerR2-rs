//! `GearType` — 장비 분류 (CHR-01).
//!
//! 원본 `WzComparerR2.Common/CharaSim/GearType.cs`의 값과 이름을 그대로 옮긴 **뉴타입**이다.
//! C# `Gear.GetGearType`은 `(GearType)(code / 10000)`처럼 **정의되지 않은 값도 캐스팅**하므로
//! Rust enum으로는 같은 동작을 낼 수 없다. 그래서 `i32` 뉴타입 + 상수로 둔다.
//!
//! 분류 판정(무기/방어구/코스메틱)은 `Gear.IsWeapon`/`IsLeftWeapon`/`IsDoubleHandWeapon`/
//! `IsSubWeapon`/`IsArmor`/`IsAccessory`/`IsCosmetic`을 옮긴 것이다.

/// 장비 분류 코드(`(int)GearType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct GearType(pub i32);

impl GearType {
    /// `body`
    pub const BODY: Self = Self(0);
    /// `head`
    pub const HEAD: Self = Self(1);
    /// `face`
    pub const FACE: Self = Self(2);
    /// `hair`
    pub const HAIR: Self = Self(3);
    /// `hair2`
    pub const HAIR2: Self = Self(4);
    /// `face2`
    pub const FACE2: Self = Self(5);
    /// `hair3`
    pub const HAIR3: Self = Self(6);
    /// `hair4`
    pub const HAIR4: Self = Self(7);
    /// `face3`
    pub const FACE3: Self = Self(8);
    /// `faceAccessory`
    pub const FACE_ACCESSORY: Self = Self(101);
    /// `eyeAccessory`
    pub const EYE_ACCESSORY: Self = Self(102);
    /// `earrings`
    pub const EARRINGS: Self = Self(103);
    /// `pendant`
    pub const PENDANT: Self = Self(112);
    /// `belt`
    pub const BELT: Self = Self(113);
    /// `medal`
    pub const MEDAL: Self = Self(114);
    /// `shoulderPad`
    pub const SHOULDER_PAD: Self = Self(115);
    /// `cap`
    pub const CAP: Self = Self(100);
    /// `cape`
    pub const CAPE: Self = Self(110);
    /// `coat`
    pub const COAT: Self = Self(104);
    /// `dragonMask`
    pub const DRAGON_MASK: Self = Self(194);
    /// `dragonPendant`
    pub const DRAGON_PENDANT: Self = Self(195);
    /// `dragonWings`
    pub const DRAGON_WINGS: Self = Self(196);
    /// `dragonTail`
    pub const DRAGON_TAIL: Self = Self(197);
    /// `glove`
    pub const GLOVE: Self = Self(108);
    /// `longcoat`
    pub const LONGCOAT: Self = Self(105);
    /// `machineEngine`
    pub const MACHINE_ENGINE: Self = Self(161);
    /// `machineArms`
    pub const MACHINE_ARMS: Self = Self(162);
    /// `machineLegs`
    pub const MACHINE_LEGS: Self = Self(163);
    /// `machineBody`
    pub const MACHINE_BODY: Self = Self(164);
    /// `machineTransistors`
    pub const MACHINE_TRANSISTORS: Self = Self(165);
    /// `android`
    pub const ANDROID: Self = Self(166);
    /// `machineHeart`
    pub const MACHINE_HEART: Self = Self(167);
    /// `pocket`
    pub const POCKET: Self = Self(116);
    /// `badge`
    pub const BADGE: Self = Self(118);
    /// `emblem`
    pub const EMBLEM: Self = Self(119);
    /// `powerSource`
    pub const POWER_SOURCE: Self = Self(119020);
    /// `pants`
    pub const PANTS: Self = Self(106);
    /// `ring`
    pub const RING: Self = Self(111);
    /// `shield`
    pub const SHIELD: Self = Self(109);
    /// `soulShield`
    pub const SOUL_SHIELD: Self = Self(1098);
    /// `demonShield`
    pub const DEMON_SHIELD: Self = Self(1099);
    /// `shoes`
    pub const SHOES: Self = Self(107);
    /// `shiningRod`
    pub const SHINING_ROD: Self = Self(1212);
    /// `tuner`
    pub const TUNER: Self = Self(1213);
    /// `breathShooter`
    pub const BREATH_SHOOTER: Self = Self(1214);
    /// `longSword`
    pub const LONG_SWORD: Self = Self(1215);
    /// `carta`
    pub const CARTA: Self = Self(1216);
    /// `soulShooter`
    pub const SOUL_SHOOTER: Self = Self(122);
    /// `desperado`
    pub const DESPERADO: Self = Self(123);
    /// `energySword`
    pub const ENERGY_SWORD: Self = Self(124);
    /// `memorialStaff`
    pub const MEMORIAL_STAFF: Self = Self(1252);
    /// `celestialLight`
    pub const CELESTIAL_LIGHT: Self = Self(1253);
    /// `onmyouSen`
    pub const ONMYOU_SEN: Self = Self(1254);
    /// `magicStick`
    pub const MAGIC_STICK: Self = Self(1259);
    /// `espLimiter`
    pub const ESP_LIMITER: Self = Self(126);
    /// `chain2`
    pub const CHAIN2: Self = Self(127);
    /// `magicGauntlet`
    pub const MAGIC_GAUNTLET: Self = Self(128);
    /// `handFan`
    pub const HAND_FAN: Self = Self(129);
    /// `ohSword`
    pub const OH_SWORD: Self = Self(130);
    /// `ohAxe`
    pub const OH_AXE: Self = Self(131);
    /// `ohBlunt`
    pub const OH_BLUNT: Self = Self(132);
    /// `dagger`
    pub const DAGGER: Self = Self(133);
    /// `katara`
    pub const KATARA: Self = Self(134);
    /// `magicArrow`
    pub const MAGIC_ARROW: Self = Self(135200);
    /// `card`
    pub const CARD: Self = Self(135210);
    /// `heroMedal`
    pub const HERO_MEDAL: Self = Self(135220);
    /// `rosario`
    pub const ROSARIO: Self = Self(135221);
    /// `chain`
    pub const CHAIN: Self = Self(135222);
    /// `book1`
    pub const BOOK1: Self = Self(135223);
    /// `book2`
    pub const BOOK2: Self = Self(135224);
    /// `book3`
    pub const BOOK3: Self = Self(135225);
    /// `bowMasterFeather`
    pub const BOW_MASTER_FEATHER: Self = Self(135226);
    /// `crossBowThimble`
    pub const CROSS_BOW_THIMBLE: Self = Self(135227);
    /// `shadowerSheath`
    pub const SHADOWER_SHEATH: Self = Self(135228);
    /// `nightLordPoutch`
    pub const NIGHT_LORD_POUTCH: Self = Self(135229);
    /// `box`
    pub const BOX: Self = Self(135230);
    /// `orb`
    pub const ORB: Self = Self(135240);
    /// `novaMarrow`
    pub const NOVA_MARROW: Self = Self(135250);
    /// `soulBangle`
    pub const SOUL_BANGLE: Self = Self(135260);
    /// `mailin`
    pub const MAILIN: Self = Self(135270);
    /// `kodachi`
    pub const KODACHI: Self = Self(135280);
    /// `whistle`
    pub const WHISTLE: Self = Self(135281);
    /// `boxingClaw`
    pub const BOXING_CLAW: Self = Self(135282);
    /// `kodachi2`
    pub const KODACHI2: Self = Self(135283);
    /// `whistle2`
    pub const WHISTLE2: Self = Self(135284);
    /// `boxingSky`
    pub const BOXING_SKY: Self = Self(135286);
    /// `compass`
    pub const COMPASS: Self = Self(135287);
    /// `keir`
    pub const KEIR: Self = Self(135288);
    /// `viperWristband`
    pub const VIPER_WRISTBAND: Self = Self(135290);
    /// `captainSight`
    pub const CAPTAIN_SIGHT: Self = Self(135291);
    /// `connonGunPowder`
    pub const CONNON_GUN_POWDER: Self = Self(135292);
    /// `aranPendulum`
    pub const ARAN_PENDULUM: Self = Self(135293);
    /// `evanPaper`
    pub const EVAN_PAPER: Self = Self(135294);
    /// `battlemageBall`
    pub const BATTLEMAGE_BALL: Self = Self(135295);
    /// `wildHunterArrowHead`
    pub const WILD_HUNTER_ARROW_HEAD: Self = Self(135296);
    /// `cygnusGem`
    pub const CYGNUS_GEM: Self = Self(135297);
    /// `connonGunPowder2`
    pub const CONNON_GUN_POWDER2: Self = Self(135298);
    /// `controller`
    pub const CONTROLLER: Self = Self(135300);
    /// `foxPearl`
    pub const FOX_PEARL: Self = Self(135310);
    /// `chess`
    pub const CHESS: Self = Self(135320);
    /// `transmitter`
    pub const TRANSMITTER: Self = Self(135330);
    /// `ExplosivePill`
    pub const EXPLOSIVE_PILL: Self = Self(135340);
    /// `magicWing`
    pub const MAGIC_WING: Self = Self(135350);
    /// `pathOfAbyss`
    pub const PATH_OF_ABYSS: Self = Self(135360);
    /// `relic`
    pub const RELIC: Self = Self(135370);
    /// `fanTassel`
    pub const FAN_TASSEL: Self = Self(135380);
    /// `bracelet`
    pub const BRACELET: Self = Self(135400);
    /// `weaponBelt`
    pub const WEAPON_BELT: Self = Self(135401);
    /// `ornament`
    pub const ORNAMENT: Self = Self(135402);
    /// `hexSeeker`
    pub const HEX_SEEKER: Self = Self(135403);
    /// `sacredJewel`
    pub const SACRED_JEWEL: Self = Self(135404);
    /// `kannaReifu`
    pub const KANNA_REIFU: Self = Self(135430);
    /// `cane`
    pub const CANE: Self = Self(136);
    /// `wand`
    pub const WAND: Self = Self(137);
    /// `staff`
    pub const STAFF: Self = Self(138);
    /// `barehand`
    pub const BAREHAND: Self = Self(139);
    /// `thSword`
    pub const TH_SWORD: Self = Self(140);
    /// `boxingCannon`
    pub const BOXING_CANNON: Self = Self(1403);
    /// `chakram`
    pub const CHAKRAM: Self = Self(1404);
    /// `thAxe`
    pub const TH_AXE: Self = Self(141);
    /// `thBlunt`
    pub const TH_BLUNT: Self = Self(142);
    /// `spear`
    pub const SPEAR: Self = Self(143);
    /// `gram`
    pub const GRAM: Self = Self(1433);
    /// `polearm`
    pub const POLEARM: Self = Self(144);
    /// `bow`
    pub const BOW: Self = Self(145);
    /// `crossbow`
    pub const CROSSBOW: Self = Self(146);
    /// `throwingGlove`
    pub const THROWING_GLOVE: Self = Self(147);
    /// `knuckle`
    pub const KNUCKLE: Self = Self(148);
    /// `gun`
    pub const GUN: Self = Self(149);
    /// `shovel`
    pub const SHOVEL: Self = Self(150);
    /// `pickaxe`
    pub const PICKAXE: Self = Self(151);
    /// `dualBow`
    pub const DUAL_BOW: Self = Self(152);
    /// `handCannon`
    pub const HAND_CANNON: Self = Self(153);
    /// `katana`
    pub const KATANA: Self = Self(154);
    /// `fan`
    pub const FAN: Self = Self(155);
    /// `swordZB`
    pub const SWORD_ZB: Self = Self(156);
    /// `swordZL`
    pub const SWORD_ZL: Self = Self(157);
    /// `GauntletBuster`
    pub const GAUNTLET_BUSTER: Self = Self(158);
    /// `ancientBow`
    pub const ANCIENT_BOW: Self = Self(159);
    /// `bit`
    pub const BIT: Self = Self(168);
    /// `cashWeapon`
    pub const CASH_WEAPON: Self = Self(170);
    /// `weapon`
    pub const WEAPON: Self = Self(-1);
    /// `subWeapon`
    pub const SUB_WEAPON: Self = Self(-2);
    /// `totem`
    pub const TOTEM: Self = Self(120);
    /// `arcaneSymbol`
    pub const ARCANE_SYMBOL: Self = Self(1712);
    /// `authenticSymbol`
    pub const AUTHENTIC_SYMBOL: Self = Self(1713);
    /// `grandAuthenticSymbol`
    pub const GRAND_AUTHENTIC_SYMBOL: Self = Self(1714);
    /// `hourGlass`
    pub const HOUR_GLASS: Self = Self(17237);
    /// `magicQuill`
    pub const MAGIC_QUILL: Self = Self(1726);
    /// `jewel`
    pub const JEWEL: Self = Self(178);
    /// `face_n`
    pub const FACE_N: Self = Self(1790);
    /// `hair_n`
    pub const HAIR_N: Self = Self(1791);
    /// `head_n`
    pub const HEAD_N: Self = Self(1792);
    /// `hair2_n`
    pub const HAIR2_N: Self = Self(1793);
    /// `petEquip`
    pub const PET_EQUIP: Self = Self(180);
    /// `equipBag`
    pub const EQUIP_BAG: Self = Self(184);
    /// `taming`
    pub const TAMING: Self = Self(190);
    /// `saddle`
    pub const SADDLE: Self = Self(191);
    /// `taming2`
    pub const TAMING2: Self = Self(193);
    /// `taming3`
    pub const TAMING3: Self = Self(199);
    /// `tamingChair`
    pub const TAMING_CHAIR: Self = Self(198);
}

impl GearType {
    /// 원본 C# 이름(진단·골든용). 정의되지 않은 값은 `None`.
    #[must_use]
    pub fn original_name(self) -> Option<&'static str> {
        match self.0 {
            -2 => Some("subWeapon"),
            -1 => Some("weapon"),
            0 => Some("body"),
            1 => Some("head"),
            2 => Some("face"),
            3 => Some("hair"),
            4 => Some("hair2"),
            5 => Some("face2"),
            6 => Some("hair3"),
            7 => Some("hair4"),
            8 => Some("face3"),
            100 => Some("cap"),
            101 => Some("faceAccessory"),
            102 => Some("eyeAccessory"),
            103 => Some("earrings"),
            104 => Some("coat"),
            105 => Some("longcoat"),
            106 => Some("pants"),
            107 => Some("shoes"),
            108 => Some("glove"),
            109 => Some("shield"),
            110 => Some("cape"),
            111 => Some("ring"),
            112 => Some("pendant"),
            113 => Some("belt"),
            114 => Some("medal"),
            115 => Some("shoulderPad"),
            116 => Some("pocket"),
            118 => Some("badge"),
            119 => Some("emblem"),
            120 => Some("totem"),
            122 => Some("soulShooter"),
            123 => Some("desperado"),
            124 => Some("energySword"),
            126 => Some("espLimiter"),
            127 => Some("chain2"),
            128 => Some("magicGauntlet"),
            129 => Some("handFan"),
            130 => Some("ohSword"),
            131 => Some("ohAxe"),
            132 => Some("ohBlunt"),
            133 => Some("dagger"),
            134 => Some("katara"),
            136 => Some("cane"),
            137 => Some("wand"),
            138 => Some("staff"),
            139 => Some("barehand"),
            140 => Some("thSword"),
            141 => Some("thAxe"),
            142 => Some("thBlunt"),
            143 => Some("spear"),
            144 => Some("polearm"),
            145 => Some("bow"),
            146 => Some("crossbow"),
            147 => Some("throwingGlove"),
            148 => Some("knuckle"),
            149 => Some("gun"),
            150 => Some("shovel"),
            151 => Some("pickaxe"),
            152 => Some("dualBow"),
            153 => Some("handCannon"),
            154 => Some("katana"),
            155 => Some("fan"),
            156 => Some("swordZB"),
            157 => Some("swordZL"),
            158 => Some("GauntletBuster"),
            159 => Some("ancientBow"),
            161 => Some("machineEngine"),
            162 => Some("machineArms"),
            163 => Some("machineLegs"),
            164 => Some("machineBody"),
            165 => Some("machineTransistors"),
            166 => Some("android"),
            167 => Some("machineHeart"),
            168 => Some("bit"),
            170 => Some("cashWeapon"),
            178 => Some("jewel"),
            180 => Some("petEquip"),
            184 => Some("equipBag"),
            190 => Some("taming"),
            191 => Some("saddle"),
            193 => Some("taming2"),
            194 => Some("dragonMask"),
            195 => Some("dragonPendant"),
            196 => Some("dragonWings"),
            197 => Some("dragonTail"),
            198 => Some("tamingChair"),
            199 => Some("taming3"),
            1098 => Some("soulShield"),
            1099 => Some("demonShield"),
            1212 => Some("shiningRod"),
            1213 => Some("tuner"),
            1214 => Some("breathShooter"),
            1215 => Some("longSword"),
            1216 => Some("carta"),
            1252 => Some("memorialStaff"),
            1253 => Some("celestialLight"),
            1254 => Some("onmyouSen"),
            1259 => Some("magicStick"),
            1403 => Some("boxingCannon"),
            1404 => Some("chakram"),
            1433 => Some("gram"),
            1712 => Some("arcaneSymbol"),
            1713 => Some("authenticSymbol"),
            1714 => Some("grandAuthenticSymbol"),
            1726 => Some("magicQuill"),
            1790 => Some("face_n"),
            1791 => Some("hair_n"),
            1792 => Some("head_n"),
            1793 => Some("hair2_n"),
            17237 => Some("hourGlass"),
            119020 => Some("powerSource"),
            135200 => Some("magicArrow"),
            135210 => Some("card"),
            135220 => Some("heroMedal"),
            135221 => Some("rosario"),
            135222 => Some("chain"),
            135223 => Some("book1"),
            135224 => Some("book2"),
            135225 => Some("book3"),
            135226 => Some("bowMasterFeather"),
            135227 => Some("crossBowThimble"),
            135228 => Some("shadowerSheath"),
            135229 => Some("nightLordPoutch"),
            135230 => Some("box"),
            135240 => Some("orb"),
            135250 => Some("novaMarrow"),
            135260 => Some("soulBangle"),
            135270 => Some("mailin"),
            135280 => Some("kodachi"),
            135281 => Some("whistle"),
            135282 => Some("boxingClaw"),
            135283 => Some("kodachi2"),
            135284 => Some("whistle2"),
            135286 => Some("boxingSky"),
            135287 => Some("compass"),
            135288 => Some("keir"),
            135290 => Some("viperWristband"),
            135291 => Some("captainSight"),
            135292 => Some("connonGunPowder"),
            135293 => Some("aranPendulum"),
            135294 => Some("evanPaper"),
            135295 => Some("battlemageBall"),
            135296 => Some("wildHunterArrowHead"),
            135297 => Some("cygnusGem"),
            135298 => Some("connonGunPowder2"),
            135300 => Some("controller"),
            135310 => Some("foxPearl"),
            135320 => Some("chess"),
            135330 => Some("transmitter"),
            135340 => Some("ExplosivePill"),
            135350 => Some("magicWing"),
            135360 => Some("pathOfAbyss"),
            135370 => Some("relic"),
            135380 => Some("fanTassel"),
            135400 => Some("bracelet"),
            135401 => Some("weaponBelt"),
            135402 => Some("ornament"),
            135403 => Some("hexSeeker"),
            135404 => Some("sacredJewel"),
            135430 => Some("kannaReifu"),
            _ => None,
        }
    }

    /// 원본 `ItemStringHelper.GetGearTypeString`.
    #[must_use]
    pub fn label(self) -> Option<&'static str> {
        match self.0 {
            -2 => Some("보조무기"),
            -1 => Some("무기"),
            0 => Some("纸娃娃(身体)"),
            1 => Some("피부"),
            2 => Some("성형"),
            3 => Some("헤어"),
            4 => Some("헤어"),
            5 => Some("성형"),
            6 => Some("헤어"),
            7 => Some("헤어"),
            8 => Some("성형"),
            100 => Some("모자"),
            101 => Some("얼굴장식"),
            102 => Some("눈장식"),
            103 => Some("귀고리"),
            104 => Some("상의"),
            105 => Some("한벌옷"),
            106 => Some("하의"),
            107 => Some("신발"),
            108 => Some("장갑"),
            109 => Some("방패"),
            110 => Some("망토"),
            111 => Some("반지"),
            112 => Some("펜던트"),
            113 => Some("벨트"),
            114 => Some("훈장"),
            115 => Some("어깨장식"),
            116 => Some("포켓 아이템"),
            118 => Some("뱃지"),
            119 => Some("엠블렘"),
            120 => Some("토템"),
            122 => Some("소울 슈터"),
            123 => Some("데스페라도"),
            124 => Some("에너지소드"),
            126 => Some("ESP 리미터"),
            127 => Some("체인"),
            128 => Some("매직 건틀렛"),
            129 => Some("부채"),
            130 => Some("한손검"),
            131 => Some("한손도끼"),
            132 => Some("한손둔기"),
            133 => Some("단검"),
            134 => Some("블레이드"),
            136 => Some("케인"),
            137 => Some("완드"),
            138 => Some("스태프"),
            140 => Some("두손검"),
            141 => Some("두손도끼"),
            142 => Some("두손둔기"),
            143 => Some("창"),
            144 => Some("폴암"),
            145 => Some("활"),
            146 => Some("석궁"),
            147 => Some("아대"),
            148 => Some("너클"),
            149 => Some("건"),
            150 => Some("약초채집 도구"),
            151 => Some("채광 도구"),
            152 => Some("듀얼 보우건"),
            153 => Some("핸드캐논"),
            154 => Some("카타나"),
            155 => Some("부채"),
            156 => Some("대검"),
            157 => Some("태도"),
            158 => Some("건틀렛 리볼버"),
            159 => Some("에인션트 보우"),
            161 => Some("엔진"),
            162 => Some("암"),
            163 => Some("레그"),
            164 => Some("프레임"),
            165 => Some("트랜지스터"),
            166 => Some("안드로이드"),
            167 => Some("기계 심장"),
            178 => Some("쥬얼"),
            180 => Some("펫장비"),
            184 => Some("장비 가방"),
            190 => Some("길들인 몬스터"),
            191 => Some("안장"),
            193 => Some("길들인 몬스터"),
            194 => Some("드래곤 모자"),
            195 => Some("드래곤 펜던트"),
            196 => Some("날개장식"),
            197 => Some("꼬리장식"),
            198 => Some("길들인 몬스터"),
            199 => Some("길들인 몬스터"),
            1098 => Some("소울실드"),
            1099 => Some("포스실드"),
            1212 => Some("샤이닝 로드"),
            1213 => Some("튜너"),
            1214 => Some("브레스 슈터"),
            1215 => Some("장검"),
            1216 => Some("카르타"),
            1252 => Some("메모리얼 스태프"),
            1253 => Some("셀레스티얼 라이트"),
            1254 => Some("음양선"),
            1259 => Some("셉터"),
            1403 => Some("무권"),
            1404 => Some("차크람"),
            1433 => Some("그람"),
            1712 => Some("아케인심볼"),
            1713 => Some("어센틱심볼"),
            1714 => Some("그랜드 어센틱심볼"),
            1726 => Some("마법깃펜"),
            1790 => Some("성형"),
            1791 => Some("헤어"),
            1792 => Some("피부"),
            1793 => Some("헤어"),
            17237 => Some("모래시계"),
            119020 => Some("파워소스"),
            135200 => Some("마법화살"),
            135210 => Some("카드"),
            135220 => Some("메달"),
            135221 => Some("로자리오"),
            135222 => Some("쇠사슬"),
            135223 => Some("마도서"),
            135224 => Some("마도서"),
            135225 => Some("마도서"),
            135226 => Some("화살깃"),
            135227 => Some("활골무"),
            135228 => Some("단검용 검집"),
            135229 => Some("부적"),
            135230 => Some("보석함"),
            135240 => Some("오브"),
            135250 => Some("용의 정수"),
            135260 => Some("소울링"),
            135270 => Some("매그넘"),
            135280 => Some("와키자시"),
            135281 => Some("리프"),
            135282 => Some("피스트"),
            135283 => Some("와키자시"),
            135284 => Some("리프"),
            135286 => Some("권환"),
            135287 => Some("컴파스"),
            135288 => Some("케이르"),
            135290 => Some("리스트밴드"),
            135291 => Some("조준기"),
            135292 => Some("화약통"),
            135293 => Some("무게추"),
            135294 => Some("문서"),
            135295 => Some("마법구슬"),
            135296 => Some("화살촉"),
            135297 => Some("보석"),
            135298 => Some("화약통"),
            135300 => Some("컨트롤러"),
            135310 => Some("여우 구슬"),
            135320 => Some("체스피스"),
            135330 => Some("무기 전송장치"),
            135340 => Some("장약"),
            135350 => Some("매직윙"),
            135360 => Some("패스 오브 어비스"),
            135370 => Some("렐릭"),
            135380 => Some("선추"),
            135400 => Some("브레이슬릿"),
            135401 => Some("웨폰 벨트"),
            135402 => Some("노리개"),
            135403 => Some("헥스시커"),
            135404 => Some("여의보주"),
            135430 => Some("영부"),
            _ => None,
        }
    }

    /// 원본 `Gear.GetGearType`.
    #[must_use]
    pub fn from_code(code: i32) -> Self {
        match code / 1000 {
            1098 | 1099 | 1212 | 1213 | 1214 | 1215 | 1216 | 1252 | 1253 | 1254 | 1259 | 1403
            | 1404 | 1433 | 1712 | 1713 | 1714 | 1726 => return Self(code / 1000),
            _ => {}
        }
        if code / 10000 == 135 {
            match code / 100 {
                13522 | 13528 | 13529 | 13540 => return Self(code / 10),
                _ => return Self(code / 100 * 10),
            }
        }
        if code / 10000 == 119 && code / 100 == 11902 {
            return Self(code / 10);
        }
        if code / 10000 == 179 {
            match code / 1000 {
                1790..=1793 => return Self(code / 1000),
                _ => return Self(code / 100 * 10),
            }
        }
        // 아스트라 보조무기(원본 `AstraSubweaponTable`) — `172xx`는 표의 분류, 표에 없으면 보조무기.
        if code / 10000 == 172 {
            let index = (code % 10000) / 100;
            return astra_subweapon_type(index).unwrap_or(Self::SUB_WEAPON);
        }
        Self(code / 10000)
    }

    /// 원본 `Gear.IsLeftWeapon`.
    #[must_use]
    pub fn is_left_weapon(self) -> bool {
        let code = self.0;
        (121..=139).contains(&code) && self != Self::KATARA || code / 10 == 121 || code / 10 == 125
    }

    /// 원본 `Gear.IsDoubleHandWeapon`.
    #[must_use]
    pub fn is_double_hand_weapon(self) -> bool {
        let code = self.0;
        (140..=149).contains(&code)
            || (152..=159).contains(&code)
            || self == Self::BOXING_CANNON
            || self == Self::CHAKRAM
            || self == Self::GRAM
    }

    /// 원본 `Gear.IsWeapon`.
    #[must_use]
    pub fn is_weapon(self) -> bool {
        self.is_left_weapon() || self.is_double_hand_weapon()
    }

    /// 원본 `Gear.IsSubWeapon`.
    #[must_use]
    pub fn is_sub_weapon(self) -> bool {
        matches!(
            self,
            Self::SUB_WEAPON
                | Self::KATARA
                | Self::DEMON_SHIELD
                | Self::SOUL_SHIELD
                | Self::HOUR_GLASS
                | Self::MAGIC_QUILL
        ) || self.0 / 1000 == 135
    }

    /// 원본 `Gear.IsArmor`.
    #[must_use]
    pub fn is_armor(self) -> bool {
        matches!(
            self,
            Self::CAP
                | Self::COAT
                | Self::LONGCOAT
                | Self::PANTS
                | Self::SHOES
                | Self::GLOVE
                | Self::CAPE
        )
    }

    /// 원본 `Gear.IsAccessory`.
    #[must_use]
    pub fn is_accessory(self) -> bool {
        matches!(
            self,
            Self::FACE_ACCESSORY
                | Self::EYE_ACCESSORY
                | Self::EARRINGS
                | Self::RING
                | Self::PENDANT
                | Self::BELT
        )
    }

    /// 원본 `Gear.IsCosmetic`.
    #[must_use]
    pub fn is_cosmetic(self) -> bool {
        matches!(
            self,
            Self::BODY | Self::HEAD | Self::FACE | Self::FACE2 | Self::FACE3
        ) || matches!(self.0, 3..=7 | 1000..=1003)
    }
}

/// 아스트라 보조무기 분류표(원본 `Gear.AstraSubweaponTable` — 순서 → 분류).
///
/// 순서는 `172<순서>xx` 아이템 코드의 가운데 두 자리다(예: `1720000` → 0).
#[must_use]
pub fn astra_subweapon_type(index: i32) -> Option<GearType> {
    let gear_type = match index {
        0 => GearType::HERO_MEDAL,
        1 => GearType::ROSARIO,
        2 => GearType::CHAIN,
        3 => GearType::BOOK1,
        4 => GearType::BOOK2,
        5 => GearType::BOOK3,
        6 => GearType::BOW_MASTER_FEATHER,
        7 => GearType::CROSS_BOW_THIMBLE,
        8 => GearType::RELIC,
        9 => GearType::NIGHT_LORD_POUTCH,
        10 => GearType::SHADOWER_SHEATH,
        11 => GearType::VIPER_WRISTBAND,
        12 => GearType::CAPTAIN_SIGHT,
        13 => GearType::CONNON_GUN_POWDER,
        14..=19 => GearType::CYGNUS_GEM,
        20 => GearType::ARAN_PENDULUM,
        21 => GearType::MAGIC_ARROW,
        22 => GearType::CARD,
        23 => GearType::ORB,
        24 => GearType::FOX_PEARL,
        25 => GearType::EVAN_PAPER,
        26 | 32 => GearType::DEMON_SHIELD,
        27 => GearType::BATTLEMAGE_BALL,
        28 => GearType::WILD_HUNTER_ARROW_HEAD,
        29 => GearType::MAILIN,
        30 => GearType::CONTROLLER,
        31 => GearType::EXPLOSIVE_PILL,
        33 => GearType::NOVA_MARROW,
        34 => GearType::WEAPON_BELT,
        35 => GearType::TRANSMITTER,
        36 => GearType::SOUL_BANGLE,
        37 => GearType::HOUR_GLASS,
        38 => GearType::CHESS,
        39 => GearType::BRACELET,
        40 => GearType::MAGIC_WING,
        41 => GearType::HEX_SEEKER,
        42 => GearType::PATH_OF_ABYSS,
        43 => GearType::SACRED_JEWEL,
        44 => GearType::ORNAMENT,
        45 => GearType::FAN_TASSEL,
        50 => GearType::KODACHI2,
        51 => GearType::WHISTLE2,
        52 => GearType::BOXING_SKY,
        53 => GearType::COMPASS,
        54 => GearType::KEIR,
        _ => return None,
    };
    Some(gear_type)
}

#[cfg(test)]
mod tests {
    use super::GearType;

    #[test]
    fn from_code_matches_upstream_table() {
        assert_eq!(GearType::from_code(1_002_000), GearType::CAP);
        assert_eq!(GearType::from_code(1_099_000), GearType(1_099));
        assert_eq!(GearType::from_code(1_352_200), GearType(135_220));
        assert_eq!(GearType::from_code(1_350_200), GearType(135_020));
        assert_eq!(GearType::from_code(1_723_700), GearType::HOUR_GLASS);
        assert_eq!(GearType::from_code(1_726_000), GearType::MAGIC_QUILL);
        assert_eq!(GearType::from_code(1_720_000), GearType::HERO_MEDAL);
        assert_eq!(GearType::from_code(1_729_900), GearType::SUB_WEAPON);
        assert_eq!(GearType::from_code(999), GearType(0));
    }

    #[test]
    fn weapon_classification() {
        assert!(GearType::OH_SWORD.is_left_weapon());
        assert!(GearType::TH_SWORD.is_double_hand_weapon());
        assert!(GearType::TH_SWORD.is_weapon());
        assert!(!GearType::KATARA.is_left_weapon());
        assert!(GearType::KATARA.is_sub_weapon());
        assert!(GearType::CAP.is_armor());
        assert!(GearType::RING.is_accessory());
    }

    #[test]
    fn labels_are_korean_text_from_upstream() {
        assert_eq!(GearType::CAP.label(), Some("모자"));
        assert_eq!(GearType::OH_SWORD.label(), Some("한손검"));
        assert_eq!(GearType(999_999).label(), None);
    }
}
