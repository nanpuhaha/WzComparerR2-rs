//! `GearPropType` — 장비 속성 enum (CHR-01).
//!
//! 원본 `WzComparerR2.Common/CharaSim/GearPropType.cs`를 **값 그대로** 옮겼다.
//! 숫자 값은 원본 `Gear.Props`·`GetGearPropTypeWeight`·직렬화와 맞물려 있으므로 바꾸지 않는다.
//!
//! `info` 자식 이름은 원본처럼 대소문자 무시 **이름** 매칭으로 읽는다
//! (`Enum.TryParse(text, true, out GearPropType)` — [Gear.cs] 1411 부근).

/// 장비 속성(`Gear.Props`의 키).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GearPropType {
    /// `incARC`
    IncArc = 1,
    /// `incAUT`
    IncAut = 2,
    /// `incSTR`
    IncStr = 3,
    /// `incSTRr`
    IncStRr = 4,
    /// `incDEX`
    IncDex = 5,
    /// `incDEXr`
    IncDeXr = 6,
    /// `incINT`
    IncInt = 7,
    /// `incINTr`
    IncInTr = 8,
    /// `incLUK`
    IncLuk = 9,
    /// `incLUKr`
    IncLuKr = 10,
    /// `incAllStat_incMHP`
    IncAllStatIncMhp = 11,
    /// `incAllStat_incMHP_incMMP`
    IncAllStatIncMhpIncMmp = 12,
    /// `incAllStat_incMHP25`
    IncAllStatIncMhp25 = 13,
    /// `incAllStat_incMHP50_incMMP50`
    IncAllStatIncMhp50IncMmp50 = 14,
    /// `incAllStat`
    IncAllStat = 15,
    /// `statR`
    StatR = 16,
    /// `incMHP_incMMP`
    IncMhpIncMmp = 17,
    /// `incMHPr_incMMPr`
    IncMhPrIncMmPr = 18,
    /// `incMHP`
    IncMhp = 19,
    /// `incMHPr`
    IncMhPr = 20,
    /// `incMMP`
    IncMmp = 21,
    /// `incMMPr`
    IncMmPr = 22,
    /// `incMDF`
    IncMdf = 23,
    /// `incPAD_incMAD`
    IncPadIncMad = 24,
    /// `incPAD`
    IncPad = 25,
    /// `incWAT`
    IncWat = 26,
    /// `incMAD`
    IncMad = 27,
    /// `incAD`
    IncAd = 28,
    /// `incPDD_incMDD`
    IncPddIncMdd = 29,
    /// `incPDD`
    IncPdd = 30,
    /// `incMDD`
    IncMdd = 31,
    /// `incACC_incEVA`
    IncAccIncEva = 32,
    /// `incACC`
    IncAcc = 33,
    /// `incEVA`
    IncEva = 34,
    /// `incSpeed`
    IncSpeed = 35,
    /// `incJump`
    IncJump = 36,
    /// `incCraft`
    IncCraft = 37,
    /// `attackSpeed`
    AttackSpeed = 38,
    /// `knockback`
    Knockback = 39,
    /// `incPVPDamage`
    IncPvpDamage = 40,
    /// `damR`
    DamR = 41,
    /// `bdR`
    BdR = 42,
    /// `incBDR`
    IncBdr = 43,
    /// `imdR`
    ImdR = 44,
    /// `incIMDR`
    IncImdr = 45,
    /// `nbdR`
    NbdR = 46,
    /// `incCHUC`
    IncChuc = 47,
    /// `incPQEXPr`
    IncPqexPr = 48,
    /// `incEXPr`
    IncExPr = 49,
    /// `incCRT`
    IncCrt = 50,
    /// `incCRD`
    IncCrd = 51,
    /// `incPADr`
    IncPaDr = 100,
    /// `incMADr`
    IncMaDr = 101,
    /// `incPDDr`
    IncPdDr = 102,
    /// `incMDDr`
    IncMdDr = 103,
    /// `incACCr`
    IncAcCr = 104,
    /// `incEVAr`
    IncEvAr = 105,
    /// `incCr`
    IncCr = 106,
    /// `incCDr`
    IncCDr = 107,
    /// `incDAMr`
    IncDaMr = 108,
    /// `RecoveryHP`
    RecoveryHp = 109,
    /// `RecoveryMP`
    RecoveryMp = 110,
    /// `face`
    Face = 111,
    /// `prop`
    Prop = 112,
    /// `time`
    Time = 113,
    /// `HP`
    Hp = 114,
    /// `MP`
    Mp = 115,
    /// `attackType`
    AttackType = 116,
    /// `ignoreTargetDEF`
    IgnoreTargetDef = 117,
    /// `ignoreDAM`
    IgnoreDam = 118,
    /// `ignoreDAMr`
    IgnoreDaMr = 119,
    /// `DAMreflect`
    DaMreflect = 120,
    /// `mpconReduce`
    MpconReduce = 121,
    /// `mpRestore`
    MpRestore = 122,
    /// `incMesoProp`
    IncMesoProp = 123,
    /// `incRewardProp`
    IncRewardProp = 124,
    /// `incAllskill`
    IncAllskill = 125,
    /// `RecoveryUP`
    RecoveryUp = 126,
    /// `boss`
    Boss = 127,
    /// `level`
    Level = 128,
    /// `incTerR`
    IncTerR = 129,
    /// `incAsrR`
    IncAsrR = 130,
    /// `reduceCooltime`
    ReduceCooltime = 131,
    /// `incCriticaldamageMax`
    IncCriticaldamageMax = 132,
    /// `incCriticaldamageMin`
    IncCriticaldamageMin = 133,
    /// `@sealed`
    Sealed = 134,
    /// `incSTRlv`
    IncStRlv = 135,
    /// `incDEXlv`
    IncDeXlv = 136,
    /// `incINTlv`
    IncInTlv = 137,
    /// `incLUKlv`
    IncLuKlv = 138,
    /// `incMaxDamage`
    IncMaxDamage = 139,
    /// `incMHPlv`
    IncMhPlv = 140,
    /// `incPADlv`
    IncPaDlv = 141,
    /// `incMADlv`
    IncMaDlv = 142,
    /// `incCriticaldamage`
    IncCriticaldamage = 143,
    /// `incCriticaldamageF`
    IncCriticaldamageF = 144,
    /// `Option`
    Option = 145,
    /// `OptionToMob`
    OptionToMob = 146,
    /// `activeSkill`
    ActiveSkill = 147,
    /// `bonusByTime`
    BonusByTime = 148,
    /// `tuc`
    Tuc = 200,
    /// `setItemID`
    SetItemId = 201,
    /// `durability`
    Durability = 202,
    /// `reqCraft`
    ReqCraft = 203,
    /// `cash`
    Cash = 204,
    /// `royalSpecial`
    RoyalSpecial = 205,
    /// `masterSpecial`
    MasterSpecial = 206,
    /// `reduceReq`
    ReduceReq = 207,
    /// `mastery`
    Mastery = 300,
    /// `criticaldamage`
    Criticaldamage = 301,
    /// `epad`
    Epad = 302,
    /// `emad`
    Emad = 303,
    /// `epdd`
    Epdd = 304,
    /// `emdd`
    Emdd = 305,
    /// `emhp`
    Emhp = 306,
    /// `emmp`
    Emmp = 307,
    /// `smartpad`
    Smartpad = 308,
    /// `smartacc`
    Smartacc = 309,
    /// `smarteva`
    Smarteva = 310,
    /// `reqLevel`
    ReqLevel = 1000,
    /// `reqSTR`
    ReqStr = 1001,
    /// `reqDEX`
    ReqDex = 1002,
    /// `reqINT`
    ReqInt = 1003,
    /// `reqLUK`
    ReqLuk = 1004,
    /// `reqJob`
    ReqJob = 1005,
    /// `reqPOP`
    ReqPop = 1006,
    /// `reqSpecJob`
    ReqSpecJob = 1007,
    /// `reqWeekDay`
    ReqWeekDay = 1008,
    /// `grade`
    Grade = 1009,
    /// `only`
    Only = 1100,
    /// `tradeBlock`
    TradeBlock = 1101,
    /// `accountSharable`
    AccountSharable = 1102,
    /// `accountSharableAfterExchange`
    AccountSharableAfterExchange = 1103,
    /// `onlyEquip`
    OnlyEquip = 1104,
    /// `tradeAvailable`
    TradeAvailable = 1105,
    /// `equipTradeBlock`
    EquipTradeBlock = 1106,
    /// `sharableOnce`
    SharableOnce = 1107,
    /// `notExtend`
    NotExtend = 1108,
    /// `epicItem`
    EpicItem = 1109,
    /// `charismaEXP`
    CharismaExp = 1110,
    /// `senseEXP`
    SenseExp = 1111,
    /// `insightEXP`
    InsightExp = 1112,
    /// `willEXP`
    WillExp = 1113,
    /// `craftEXP`
    CraftExp = 1114,
    /// `charmEXP`
    CharmExp = 1115,
    /// `cashForceCharmExp`
    CashForceCharmExp = 1116,
    /// `accountShareTag`
    AccountShareTag = 1117,
    /// `noPotential`
    NoPotential = 1118,
    /// `fixedPotential`
    FixedPotential = 1119,
    /// `timeLimited`
    TimeLimited = 1120,
    /// `specialGrade`
    SpecialGrade = 1121,
    /// `fixedGrade`
    FixedGrade = 1122,
    /// `unchangeable`
    Unchangeable = 1123,
    /// `superiorEqp`
    SuperiorEqp = 1124,
    /// `limitBreak`
    LimitBreak = 1125,
    /// `nActivatedSocket`
    NActivatedSocket = 1126,
    /// `jokerToSetItem`
    JokerToSetItem = 1127,
    /// `medalTag`
    MedalTag = 1128,
    /// `chatBalloon`
    ChatBalloon = 1129,
    /// `nameTag`
    NameTag = 1130,
    /// `ringOptionSkill`
    RingOptionSkill = 1131,
    /// `ringOptionSkillLv`
    RingOptionSkillLv = 1132,
    /// `abilityTimeLimited`
    AbilityTimeLimited = 1133,
    /// `blockGoldHammer`
    BlockGoldHammer = 1134,
    /// `exceptUpgrade`
    ExceptUpgrade = 1135,
    /// `colorvar`
    Colorvar = 1136,
    /// `noMoveToLocker`
    NoMoveToLocker = 1137,
    /// `onlyUpgrade`
    OnlyUpgrade = 1138,
    /// `cantRepair`
    CantRepair = 1139,
    /// `noPetEquipStatMoveItem`
    NoPetEquipStatMoveItem = 1140,
    /// `BTSLabel`
    BtsLabel = 1141,
    /// `BLACKPINKLabel`
    BlackpinkLabel = 1142,
    /// `android`
    Android = 1143,
    /// `noLookChange`
    NoLookChange = 1144,
    /// `tucIgnoreForPotential`
    TucIgnoreForPotential = 1145,
    /// `Etuc`
    Etuc = 1146,
    /// `CuttableCount`
    CuttableCount = 1147,
    /// `illusionGrade`
    IllusionGrade = 1148,
    /// `limitedLabel`
    LimitedLabel = 1149,
    /// `noPrism`
    NoPrism = 1150,
    /// `noTradeLimitCash`
    NoTradeLimitCash = 1151,
    /// `magicLayerWz2`
    MagicLayerWz2 = 1152,
    /// `setExtraOption`
    SetExtraOption = 1153,
    /// `reissueBan`
    ReissueBan = 1154,
    /// `collabo`
    Collabo = 1155,
    /// `isAbleCustomIllust`
    IsAbleCustomIllust = 1156,
    /// `activeSkillRing`
    ActiveSkillRing = 1157,
    /// `blockUpgradeExtraOption`
    BlockUpgradeExtraOption = 1158,
    /// `blockUpgradeStarforce`
    BlockUpgradeStarforce = 1159,
    /// `mintable`
    Mintable = 1160,
    /// `gatherTool_incSkillLevel`
    GatherToolIncSkillLevel = 2000,
    /// `gatherTool_incSpeed`
    GatherToolIncSpeed = 2001,
    /// `gatherTool_incNum`
    GatherToolIncNum = 2002,
    /// `gatherTool_reqSkillLevel`
    GatherToolReqSkillLevel = 2003,
}

impl GearPropType {
    /// 원본 C# 이름(진단·골든용).
    #[must_use]
    pub const fn original_name(self) -> &'static str {
        match self {
            Self::IncArc => "incARC",
            Self::IncAut => "incAUT",
            Self::IncStr => "incSTR",
            Self::IncStRr => "incSTRr",
            Self::IncDex => "incDEX",
            Self::IncDeXr => "incDEXr",
            Self::IncInt => "incINT",
            Self::IncInTr => "incINTr",
            Self::IncLuk => "incLUK",
            Self::IncLuKr => "incLUKr",
            Self::IncAllStatIncMhp => "incAllStat_incMHP",
            Self::IncAllStatIncMhpIncMmp => "incAllStat_incMHP_incMMP",
            Self::IncAllStatIncMhp25 => "incAllStat_incMHP25",
            Self::IncAllStatIncMhp50IncMmp50 => "incAllStat_incMHP50_incMMP50",
            Self::IncAllStat => "incAllStat",
            Self::StatR => "statR",
            Self::IncMhpIncMmp => "incMHP_incMMP",
            Self::IncMhPrIncMmPr => "incMHPr_incMMPr",
            Self::IncMhp => "incMHP",
            Self::IncMhPr => "incMHPr",
            Self::IncMmp => "incMMP",
            Self::IncMmPr => "incMMPr",
            Self::IncMdf => "incMDF",
            Self::IncPadIncMad => "incPAD_incMAD",
            Self::IncPad => "incPAD",
            Self::IncWat => "incWAT",
            Self::IncMad => "incMAD",
            Self::IncAd => "incAD",
            Self::IncPddIncMdd => "incPDD_incMDD",
            Self::IncPdd => "incPDD",
            Self::IncMdd => "incMDD",
            Self::IncAccIncEva => "incACC_incEVA",
            Self::IncAcc => "incACC",
            Self::IncEva => "incEVA",
            Self::IncSpeed => "incSpeed",
            Self::IncJump => "incJump",
            Self::IncCraft => "incCraft",
            Self::AttackSpeed => "attackSpeed",
            Self::Knockback => "knockback",
            Self::IncPvpDamage => "incPVPDamage",
            Self::DamR => "damR",
            Self::BdR => "bdR",
            Self::IncBdr => "incBDR",
            Self::ImdR => "imdR",
            Self::IncImdr => "incIMDR",
            Self::NbdR => "nbdR",
            Self::IncChuc => "incCHUC",
            Self::IncPqexPr => "incPQEXPr",
            Self::IncExPr => "incEXPr",
            Self::IncCrt => "incCRT",
            Self::IncCrd => "incCRD",
            Self::IncPaDr => "incPADr",
            Self::IncMaDr => "incMADr",
            Self::IncPdDr => "incPDDr",
            Self::IncMdDr => "incMDDr",
            Self::IncAcCr => "incACCr",
            Self::IncEvAr => "incEVAr",
            Self::IncCr => "incCr",
            Self::IncCDr => "incCDr",
            Self::IncDaMr => "incDAMr",
            Self::RecoveryHp => "RecoveryHP",
            Self::RecoveryMp => "RecoveryMP",
            Self::Face => "face",
            Self::Prop => "prop",
            Self::Time => "time",
            Self::Hp => "HP",
            Self::Mp => "MP",
            Self::AttackType => "attackType",
            Self::IgnoreTargetDef => "ignoreTargetDEF",
            Self::IgnoreDam => "ignoreDAM",
            Self::IgnoreDaMr => "ignoreDAMr",
            Self::DaMreflect => "DAMreflect",
            Self::MpconReduce => "mpconReduce",
            Self::MpRestore => "mpRestore",
            Self::IncMesoProp => "incMesoProp",
            Self::IncRewardProp => "incRewardProp",
            Self::IncAllskill => "incAllskill",
            Self::RecoveryUp => "RecoveryUP",
            Self::Boss => "boss",
            Self::Level => "level",
            Self::IncTerR => "incTerR",
            Self::IncAsrR => "incAsrR",
            Self::ReduceCooltime => "reduceCooltime",
            Self::IncCriticaldamageMax => "incCriticaldamageMax",
            Self::IncCriticaldamageMin => "incCriticaldamageMin",
            Self::Sealed => "@sealed",
            Self::IncStRlv => "incSTRlv",
            Self::IncDeXlv => "incDEXlv",
            Self::IncInTlv => "incINTlv",
            Self::IncLuKlv => "incLUKlv",
            Self::IncMaxDamage => "incMaxDamage",
            Self::IncMhPlv => "incMHPlv",
            Self::IncPaDlv => "incPADlv",
            Self::IncMaDlv => "incMADlv",
            Self::IncCriticaldamage => "incCriticaldamage",
            Self::IncCriticaldamageF => "incCriticaldamageF",
            Self::Option => "Option",
            Self::OptionToMob => "OptionToMob",
            Self::ActiveSkill => "activeSkill",
            Self::BonusByTime => "bonusByTime",
            Self::Tuc => "tuc",
            Self::SetItemId => "setItemID",
            Self::Durability => "durability",
            Self::ReqCraft => "reqCraft",
            Self::Cash => "cash",
            Self::RoyalSpecial => "royalSpecial",
            Self::MasterSpecial => "masterSpecial",
            Self::ReduceReq => "reduceReq",
            Self::Mastery => "mastery",
            Self::Criticaldamage => "criticaldamage",
            Self::Epad => "epad",
            Self::Emad => "emad",
            Self::Epdd => "epdd",
            Self::Emdd => "emdd",
            Self::Emhp => "emhp",
            Self::Emmp => "emmp",
            Self::Smartpad => "smartpad",
            Self::Smartacc => "smartacc",
            Self::Smarteva => "smarteva",
            Self::ReqLevel => "reqLevel",
            Self::ReqStr => "reqSTR",
            Self::ReqDex => "reqDEX",
            Self::ReqInt => "reqINT",
            Self::ReqLuk => "reqLUK",
            Self::ReqJob => "reqJob",
            Self::ReqPop => "reqPOP",
            Self::ReqSpecJob => "reqSpecJob",
            Self::ReqWeekDay => "reqWeekDay",
            Self::Grade => "grade",
            Self::Only => "only",
            Self::TradeBlock => "tradeBlock",
            Self::AccountSharable => "accountSharable",
            Self::AccountSharableAfterExchange => "accountSharableAfterExchange",
            Self::OnlyEquip => "onlyEquip",
            Self::TradeAvailable => "tradeAvailable",
            Self::EquipTradeBlock => "equipTradeBlock",
            Self::SharableOnce => "sharableOnce",
            Self::NotExtend => "notExtend",
            Self::EpicItem => "epicItem",
            Self::CharismaExp => "charismaEXP",
            Self::SenseExp => "senseEXP",
            Self::InsightExp => "insightEXP",
            Self::WillExp => "willEXP",
            Self::CraftExp => "craftEXP",
            Self::CharmExp => "charmEXP",
            Self::CashForceCharmExp => "cashForceCharmExp",
            Self::AccountShareTag => "accountShareTag",
            Self::NoPotential => "noPotential",
            Self::FixedPotential => "fixedPotential",
            Self::TimeLimited => "timeLimited",
            Self::SpecialGrade => "specialGrade",
            Self::FixedGrade => "fixedGrade",
            Self::Unchangeable => "unchangeable",
            Self::SuperiorEqp => "superiorEqp",
            Self::LimitBreak => "limitBreak",
            Self::NActivatedSocket => "nActivatedSocket",
            Self::JokerToSetItem => "jokerToSetItem",
            Self::MedalTag => "medalTag",
            Self::ChatBalloon => "chatBalloon",
            Self::NameTag => "nameTag",
            Self::RingOptionSkill => "ringOptionSkill",
            Self::RingOptionSkillLv => "ringOptionSkillLv",
            Self::AbilityTimeLimited => "abilityTimeLimited",
            Self::BlockGoldHammer => "blockGoldHammer",
            Self::ExceptUpgrade => "exceptUpgrade",
            Self::Colorvar => "colorvar",
            Self::NoMoveToLocker => "noMoveToLocker",
            Self::OnlyUpgrade => "onlyUpgrade",
            Self::CantRepair => "cantRepair",
            Self::NoPetEquipStatMoveItem => "noPetEquipStatMoveItem",
            Self::BtsLabel => "BTSLabel",
            Self::BlackpinkLabel => "BLACKPINKLabel",
            Self::Android => "android",
            Self::NoLookChange => "noLookChange",
            Self::TucIgnoreForPotential => "tucIgnoreForPotential",
            Self::Etuc => "Etuc",
            Self::CuttableCount => "CuttableCount",
            Self::IllusionGrade => "illusionGrade",
            Self::LimitedLabel => "limitedLabel",
            Self::NoPrism => "noPrism",
            Self::NoTradeLimitCash => "noTradeLimitCash",
            Self::MagicLayerWz2 => "magicLayerWz2",
            Self::SetExtraOption => "setExtraOption",
            Self::ReissueBan => "reissueBan",
            Self::Collabo => "collabo",
            Self::IsAbleCustomIllust => "isAbleCustomIllust",
            Self::ActiveSkillRing => "activeSkillRing",
            Self::BlockUpgradeExtraOption => "blockUpgradeExtraOption",
            Self::BlockUpgradeStarforce => "blockUpgradeStarforce",
            Self::Mintable => "mintable",
            Self::GatherToolIncSkillLevel => "gatherTool_incSkillLevel",
            Self::GatherToolIncSpeed => "gatherTool_incSpeed",
            Self::GatherToolIncNum => "gatherTool_incNum",
            Self::GatherToolReqSkillLevel => "gatherTool_reqSkillLevel",
        }
    }

    /// 숫자 값(`(int)type`).
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// 숫자 값으로 찾는다(정의되지 않은 값은 `None`).
    #[must_use]
    pub fn from_code(code: i32) -> Option<Self> {
        match code {
            1 => Some(Self::IncArc),
            2 => Some(Self::IncAut),
            3 => Some(Self::IncStr),
            4 => Some(Self::IncStRr),
            5 => Some(Self::IncDex),
            6 => Some(Self::IncDeXr),
            7 => Some(Self::IncInt),
            8 => Some(Self::IncInTr),
            9 => Some(Self::IncLuk),
            10 => Some(Self::IncLuKr),
            11 => Some(Self::IncAllStatIncMhp),
            12 => Some(Self::IncAllStatIncMhpIncMmp),
            13 => Some(Self::IncAllStatIncMhp25),
            14 => Some(Self::IncAllStatIncMhp50IncMmp50),
            15 => Some(Self::IncAllStat),
            16 => Some(Self::StatR),
            17 => Some(Self::IncMhpIncMmp),
            18 => Some(Self::IncMhPrIncMmPr),
            19 => Some(Self::IncMhp),
            20 => Some(Self::IncMhPr),
            21 => Some(Self::IncMmp),
            22 => Some(Self::IncMmPr),
            23 => Some(Self::IncMdf),
            24 => Some(Self::IncPadIncMad),
            25 => Some(Self::IncPad),
            26 => Some(Self::IncWat),
            27 => Some(Self::IncMad),
            28 => Some(Self::IncAd),
            29 => Some(Self::IncPddIncMdd),
            30 => Some(Self::IncPdd),
            31 => Some(Self::IncMdd),
            32 => Some(Self::IncAccIncEva),
            33 => Some(Self::IncAcc),
            34 => Some(Self::IncEva),
            35 => Some(Self::IncSpeed),
            36 => Some(Self::IncJump),
            37 => Some(Self::IncCraft),
            38 => Some(Self::AttackSpeed),
            39 => Some(Self::Knockback),
            40 => Some(Self::IncPvpDamage),
            41 => Some(Self::DamR),
            42 => Some(Self::BdR),
            43 => Some(Self::IncBdr),
            44 => Some(Self::ImdR),
            45 => Some(Self::IncImdr),
            46 => Some(Self::NbdR),
            47 => Some(Self::IncChuc),
            48 => Some(Self::IncPqexPr),
            49 => Some(Self::IncExPr),
            50 => Some(Self::IncCrt),
            51 => Some(Self::IncCrd),
            100 => Some(Self::IncPaDr),
            101 => Some(Self::IncMaDr),
            102 => Some(Self::IncPdDr),
            103 => Some(Self::IncMdDr),
            104 => Some(Self::IncAcCr),
            105 => Some(Self::IncEvAr),
            106 => Some(Self::IncCr),
            107 => Some(Self::IncCDr),
            108 => Some(Self::IncDaMr),
            109 => Some(Self::RecoveryHp),
            110 => Some(Self::RecoveryMp),
            111 => Some(Self::Face),
            112 => Some(Self::Prop),
            113 => Some(Self::Time),
            114 => Some(Self::Hp),
            115 => Some(Self::Mp),
            116 => Some(Self::AttackType),
            117 => Some(Self::IgnoreTargetDef),
            118 => Some(Self::IgnoreDam),
            119 => Some(Self::IgnoreDaMr),
            120 => Some(Self::DaMreflect),
            121 => Some(Self::MpconReduce),
            122 => Some(Self::MpRestore),
            123 => Some(Self::IncMesoProp),
            124 => Some(Self::IncRewardProp),
            125 => Some(Self::IncAllskill),
            126 => Some(Self::RecoveryUp),
            127 => Some(Self::Boss),
            128 => Some(Self::Level),
            129 => Some(Self::IncTerR),
            130 => Some(Self::IncAsrR),
            131 => Some(Self::ReduceCooltime),
            132 => Some(Self::IncCriticaldamageMax),
            133 => Some(Self::IncCriticaldamageMin),
            134 => Some(Self::Sealed),
            135 => Some(Self::IncStRlv),
            136 => Some(Self::IncDeXlv),
            137 => Some(Self::IncInTlv),
            138 => Some(Self::IncLuKlv),
            139 => Some(Self::IncMaxDamage),
            140 => Some(Self::IncMhPlv),
            141 => Some(Self::IncPaDlv),
            142 => Some(Self::IncMaDlv),
            143 => Some(Self::IncCriticaldamage),
            144 => Some(Self::IncCriticaldamageF),
            145 => Some(Self::Option),
            146 => Some(Self::OptionToMob),
            147 => Some(Self::ActiveSkill),
            148 => Some(Self::BonusByTime),
            200 => Some(Self::Tuc),
            201 => Some(Self::SetItemId),
            202 => Some(Self::Durability),
            203 => Some(Self::ReqCraft),
            204 => Some(Self::Cash),
            205 => Some(Self::RoyalSpecial),
            206 => Some(Self::MasterSpecial),
            207 => Some(Self::ReduceReq),
            300 => Some(Self::Mastery),
            301 => Some(Self::Criticaldamage),
            302 => Some(Self::Epad),
            303 => Some(Self::Emad),
            304 => Some(Self::Epdd),
            305 => Some(Self::Emdd),
            306 => Some(Self::Emhp),
            307 => Some(Self::Emmp),
            308 => Some(Self::Smartpad),
            309 => Some(Self::Smartacc),
            310 => Some(Self::Smarteva),
            1000 => Some(Self::ReqLevel),
            1001 => Some(Self::ReqStr),
            1002 => Some(Self::ReqDex),
            1003 => Some(Self::ReqInt),
            1004 => Some(Self::ReqLuk),
            1005 => Some(Self::ReqJob),
            1006 => Some(Self::ReqPop),
            1007 => Some(Self::ReqSpecJob),
            1008 => Some(Self::ReqWeekDay),
            1009 => Some(Self::Grade),
            1100 => Some(Self::Only),
            1101 => Some(Self::TradeBlock),
            1102 => Some(Self::AccountSharable),
            1103 => Some(Self::AccountSharableAfterExchange),
            1104 => Some(Self::OnlyEquip),
            1105 => Some(Self::TradeAvailable),
            1106 => Some(Self::EquipTradeBlock),
            1107 => Some(Self::SharableOnce),
            1108 => Some(Self::NotExtend),
            1109 => Some(Self::EpicItem),
            1110 => Some(Self::CharismaExp),
            1111 => Some(Self::SenseExp),
            1112 => Some(Self::InsightExp),
            1113 => Some(Self::WillExp),
            1114 => Some(Self::CraftExp),
            1115 => Some(Self::CharmExp),
            1116 => Some(Self::CashForceCharmExp),
            1117 => Some(Self::AccountShareTag),
            1118 => Some(Self::NoPotential),
            1119 => Some(Self::FixedPotential),
            1120 => Some(Self::TimeLimited),
            1121 => Some(Self::SpecialGrade),
            1122 => Some(Self::FixedGrade),
            1123 => Some(Self::Unchangeable),
            1124 => Some(Self::SuperiorEqp),
            1125 => Some(Self::LimitBreak),
            1126 => Some(Self::NActivatedSocket),
            1127 => Some(Self::JokerToSetItem),
            1128 => Some(Self::MedalTag),
            1129 => Some(Self::ChatBalloon),
            1130 => Some(Self::NameTag),
            1131 => Some(Self::RingOptionSkill),
            1132 => Some(Self::RingOptionSkillLv),
            1133 => Some(Self::AbilityTimeLimited),
            1134 => Some(Self::BlockGoldHammer),
            1135 => Some(Self::ExceptUpgrade),
            1136 => Some(Self::Colorvar),
            1137 => Some(Self::NoMoveToLocker),
            1138 => Some(Self::OnlyUpgrade),
            1139 => Some(Self::CantRepair),
            1140 => Some(Self::NoPetEquipStatMoveItem),
            1141 => Some(Self::BtsLabel),
            1142 => Some(Self::BlackpinkLabel),
            1143 => Some(Self::Android),
            1144 => Some(Self::NoLookChange),
            1145 => Some(Self::TucIgnoreForPotential),
            1146 => Some(Self::Etuc),
            1147 => Some(Self::CuttableCount),
            1148 => Some(Self::IllusionGrade),
            1149 => Some(Self::LimitedLabel),
            1150 => Some(Self::NoPrism),
            1151 => Some(Self::NoTradeLimitCash),
            1152 => Some(Self::MagicLayerWz2),
            1153 => Some(Self::SetExtraOption),
            1154 => Some(Self::ReissueBan),
            1155 => Some(Self::Collabo),
            1156 => Some(Self::IsAbleCustomIllust),
            1157 => Some(Self::ActiveSkillRing),
            1158 => Some(Self::BlockUpgradeExtraOption),
            1159 => Some(Self::BlockUpgradeStarforce),
            1160 => Some(Self::Mintable),
            2000 => Some(Self::GatherToolIncSkillLevel),
            2001 => Some(Self::GatherToolIncSpeed),
            2002 => Some(Self::GatherToolIncNum),
            2003 => Some(Self::GatherToolReqSkillLevel),
            _ => None,
        }
    }

    /// WZ `info` 자식 이름으로 찾는다(대소문자 무시, 앞뒤 공백 무시).
    ///
    /// 원본은 `Enum.TryParse(text, true, …)`이고 .NET의 `Enum.TryParse`는 **앞뒤 공백을
    /// 허용**한다. 실제 `Character.wz`에는 `reqJob `·`reqLevel `처럼 끝에 공백이 붙은 키가
    /// 수백 개 있어(2026-12-04 `Cap`·`Weapon`·`Coat` 등), 공백을 지우지 않으면 그 장비의
    /// 요구 직업·레벨이 통째로 0이 된다.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "incarc" => Some(Self::IncArc),
            "incaut" => Some(Self::IncAut),
            "incstr" => Some(Self::IncStr),
            "incstrr" => Some(Self::IncStRr),
            "incdex" => Some(Self::IncDex),
            "incdexr" => Some(Self::IncDeXr),
            "incint" => Some(Self::IncInt),
            "incintr" => Some(Self::IncInTr),
            "incluk" => Some(Self::IncLuk),
            "inclukr" => Some(Self::IncLuKr),
            "incallstat_incmhp" => Some(Self::IncAllStatIncMhp),
            "incallstat_incmhp_incmmp" => Some(Self::IncAllStatIncMhpIncMmp),
            "incallstat_incmhp25" => Some(Self::IncAllStatIncMhp25),
            "incallstat_incmhp50_incmmp50" => Some(Self::IncAllStatIncMhp50IncMmp50),
            "incallstat" => Some(Self::IncAllStat),
            "statr" => Some(Self::StatR),
            "incmhp_incmmp" => Some(Self::IncMhpIncMmp),
            "incmhpr_incmmpr" => Some(Self::IncMhPrIncMmPr),
            "incmhp" => Some(Self::IncMhp),
            "incmhpr" => Some(Self::IncMhPr),
            "incmmp" => Some(Self::IncMmp),
            "incmmpr" => Some(Self::IncMmPr),
            "incmdf" => Some(Self::IncMdf),
            "incpad_incmad" => Some(Self::IncPadIncMad),
            "incpad" => Some(Self::IncPad),
            "incwat" => Some(Self::IncWat),
            "incmad" => Some(Self::IncMad),
            "incad" => Some(Self::IncAd),
            "incpdd_incmdd" => Some(Self::IncPddIncMdd),
            "incpdd" => Some(Self::IncPdd),
            "incmdd" => Some(Self::IncMdd),
            "incacc_inceva" => Some(Self::IncAccIncEva),
            "incacc" => Some(Self::IncAcc),
            "inceva" => Some(Self::IncEva),
            "incspeed" => Some(Self::IncSpeed),
            "incjump" => Some(Self::IncJump),
            "inccraft" => Some(Self::IncCraft),
            "attackspeed" => Some(Self::AttackSpeed),
            "knockback" => Some(Self::Knockback),
            "incpvpdamage" => Some(Self::IncPvpDamage),
            "damr" => Some(Self::DamR),
            "bdr" => Some(Self::BdR),
            "incbdr" => Some(Self::IncBdr),
            "imdr" => Some(Self::ImdR),
            "incimdr" => Some(Self::IncImdr),
            "nbdr" => Some(Self::NbdR),
            "incchuc" => Some(Self::IncChuc),
            "incpqexpr" => Some(Self::IncPqexPr),
            "incexpr" => Some(Self::IncExPr),
            "inccrt" => Some(Self::IncCrt),
            "inccrd" => Some(Self::IncCrd),
            "incpadr" => Some(Self::IncPaDr),
            "incmadr" => Some(Self::IncMaDr),
            "incpddr" => Some(Self::IncPdDr),
            "incmddr" => Some(Self::IncMdDr),
            "incaccr" => Some(Self::IncAcCr),
            "incevar" => Some(Self::IncEvAr),
            "inccr" => Some(Self::IncCr),
            "inccdr" => Some(Self::IncCDr),
            "incdamr" => Some(Self::IncDaMr),
            "recoveryhp" => Some(Self::RecoveryHp),
            "recoverymp" => Some(Self::RecoveryMp),
            "face" => Some(Self::Face),
            "prop" => Some(Self::Prop),
            "time" => Some(Self::Time),
            "hp" => Some(Self::Hp),
            "mp" => Some(Self::Mp),
            "attacktype" => Some(Self::AttackType),
            "ignoretargetdef" => Some(Self::IgnoreTargetDef),
            "ignoredam" => Some(Self::IgnoreDam),
            "ignoredamr" => Some(Self::IgnoreDaMr),
            "damreflect" => Some(Self::DaMreflect),
            "mpconreduce" => Some(Self::MpconReduce),
            "mprestore" => Some(Self::MpRestore),
            "incmesoprop" => Some(Self::IncMesoProp),
            "increwardprop" => Some(Self::IncRewardProp),
            "incallskill" => Some(Self::IncAllskill),
            "recoveryup" => Some(Self::RecoveryUp),
            "boss" => Some(Self::Boss),
            "level" => Some(Self::Level),
            "incterr" => Some(Self::IncTerR),
            "incasrr" => Some(Self::IncAsrR),
            "reducecooltime" => Some(Self::ReduceCooltime),
            "inccriticaldamagemax" => Some(Self::IncCriticaldamageMax),
            "inccriticaldamagemin" => Some(Self::IncCriticaldamageMin),
            "@sealed" | "sealed" => Some(Self::Sealed),
            "incstrlv" => Some(Self::IncStRlv),
            "incdexlv" => Some(Self::IncDeXlv),
            "incintlv" => Some(Self::IncInTlv),
            "incluklv" => Some(Self::IncLuKlv),
            "incmaxdamage" => Some(Self::IncMaxDamage),
            "incmhplv" => Some(Self::IncMhPlv),
            "incpadlv" => Some(Self::IncPaDlv),
            "incmadlv" => Some(Self::IncMaDlv),
            "inccriticaldamage" => Some(Self::IncCriticaldamage),
            "inccriticaldamagef" => Some(Self::IncCriticaldamageF),
            "option" => Some(Self::Option),
            "optiontomob" => Some(Self::OptionToMob),
            "activeskill" => Some(Self::ActiveSkill),
            "bonusbytime" => Some(Self::BonusByTime),
            "tuc" => Some(Self::Tuc),
            "setitemid" => Some(Self::SetItemId),
            "durability" => Some(Self::Durability),
            "reqcraft" => Some(Self::ReqCraft),
            "cash" => Some(Self::Cash),
            "royalspecial" => Some(Self::RoyalSpecial),
            "masterspecial" => Some(Self::MasterSpecial),
            "reducereq" => Some(Self::ReduceReq),
            "mastery" => Some(Self::Mastery),
            "criticaldamage" => Some(Self::Criticaldamage),
            "epad" => Some(Self::Epad),
            "emad" => Some(Self::Emad),
            "epdd" => Some(Self::Epdd),
            "emdd" => Some(Self::Emdd),
            "emhp" => Some(Self::Emhp),
            "emmp" => Some(Self::Emmp),
            "smartpad" => Some(Self::Smartpad),
            "smartacc" => Some(Self::Smartacc),
            "smarteva" => Some(Self::Smarteva),
            "reqlevel" => Some(Self::ReqLevel),
            "reqstr" => Some(Self::ReqStr),
            "reqdex" => Some(Self::ReqDex),
            "reqint" => Some(Self::ReqInt),
            "reqluk" => Some(Self::ReqLuk),
            "reqjob" => Some(Self::ReqJob),
            "reqpop" => Some(Self::ReqPop),
            "reqspecjob" => Some(Self::ReqSpecJob),
            "reqweekday" => Some(Self::ReqWeekDay),
            "grade" => Some(Self::Grade),
            "only" => Some(Self::Only),
            "tradeblock" => Some(Self::TradeBlock),
            "accountsharable" => Some(Self::AccountSharable),
            "accountsharableafterexchange" => Some(Self::AccountSharableAfterExchange),
            "onlyequip" => Some(Self::OnlyEquip),
            "tradeavailable" => Some(Self::TradeAvailable),
            "equiptradeblock" => Some(Self::EquipTradeBlock),
            "sharableonce" => Some(Self::SharableOnce),
            "notextend" => Some(Self::NotExtend),
            "epicitem" => Some(Self::EpicItem),
            "charismaexp" => Some(Self::CharismaExp),
            "senseexp" => Some(Self::SenseExp),
            "insightexp" => Some(Self::InsightExp),
            "willexp" => Some(Self::WillExp),
            "craftexp" => Some(Self::CraftExp),
            "charmexp" => Some(Self::CharmExp),
            "cashforcecharmexp" => Some(Self::CashForceCharmExp),
            "accountsharetag" => Some(Self::AccountShareTag),
            "nopotential" => Some(Self::NoPotential),
            "fixedpotential" => Some(Self::FixedPotential),
            "timelimited" => Some(Self::TimeLimited),
            "specialgrade" => Some(Self::SpecialGrade),
            "fixedgrade" => Some(Self::FixedGrade),
            "unchangeable" => Some(Self::Unchangeable),
            "superioreqp" => Some(Self::SuperiorEqp),
            "limitbreak" => Some(Self::LimitBreak),
            "nactivatedsocket" => Some(Self::NActivatedSocket),
            "jokertosetitem" => Some(Self::JokerToSetItem),
            "medaltag" => Some(Self::MedalTag),
            "chatballoon" => Some(Self::ChatBalloon),
            "nametag" => Some(Self::NameTag),
            "ringoptionskill" => Some(Self::RingOptionSkill),
            "ringoptionskilllv" => Some(Self::RingOptionSkillLv),
            "abilitytimelimited" => Some(Self::AbilityTimeLimited),
            "blockgoldhammer" => Some(Self::BlockGoldHammer),
            "exceptupgrade" => Some(Self::ExceptUpgrade),
            "colorvar" => Some(Self::Colorvar),
            "nomovetolocker" => Some(Self::NoMoveToLocker),
            "onlyupgrade" => Some(Self::OnlyUpgrade),
            "cantrepair" => Some(Self::CantRepair),
            "nopetequipstatmoveitem" => Some(Self::NoPetEquipStatMoveItem),
            "btslabel" => Some(Self::BtsLabel),
            "blackpinklabel" => Some(Self::BlackpinkLabel),
            "android" => Some(Self::Android),
            "nolookchange" => Some(Self::NoLookChange),
            "tucignoreforpotential" => Some(Self::TucIgnoreForPotential),
            "etuc" => Some(Self::Etuc),
            "cuttablecount" => Some(Self::CuttableCount),
            "illusiongrade" => Some(Self::IllusionGrade),
            "limitedlabel" => Some(Self::LimitedLabel),
            "noprism" => Some(Self::NoPrism),
            "notradelimitcash" => Some(Self::NoTradeLimitCash),
            "magiclayerwz2" => Some(Self::MagicLayerWz2),
            "setextraoption" => Some(Self::SetExtraOption),
            "reissueban" => Some(Self::ReissueBan),
            "collabo" => Some(Self::Collabo),
            "isablecustomillust" => Some(Self::IsAbleCustomIllust),
            "activeskillring" => Some(Self::ActiveSkillRing),
            "blockupgradeextraoption" => Some(Self::BlockUpgradeExtraOption),
            "blockupgradestarforce" => Some(Self::BlockUpgradeStarforce),
            "mintable" => Some(Self::Mintable),
            "gathertool_incskilllevel" => Some(Self::GatherToolIncSkillLevel),
            "gathertool_incspeed" => Some(Self::GatherToolIncSpeed),
            "gathertool_incnum" => Some(Self::GatherToolIncNum),
            "gathertool_reqskilllevel" => Some(Self::GatherToolReqSkillLevel),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GearPropType;

    #[test]
    fn names_and_codes_roundtrip() {
        for (name, code) in [
            ("incSTR", 3),
            ("incPAD", 25),
            ("tuc", 200),
            ("reqLevel", 1000),
            ("CuttableCount", 1147),
            ("gatherTool_incSkillLevel", 2000),
        ] {
            let parsed = GearPropType::from_name(name).expect("known name");
            assert_eq!(parsed.code(), code, "{name}");
            assert_eq!(GearPropType::from_code(code), Some(parsed));
            assert_eq!(parsed.original_name(), name);
        }
    }

    #[test]
    fn names_are_case_insensitive_and_unknown_is_none() {
        assert_eq!(
            GearPropType::from_name("INCSTR"),
            Some(GearPropType::IncStr)
        );
        assert_eq!(GearPropType::from_name("nope"), None);
        assert_eq!(GearPropType::from_name("1234"), None);
        assert_eq!(GearPropType::from_code(9_999), None);
    }
}
