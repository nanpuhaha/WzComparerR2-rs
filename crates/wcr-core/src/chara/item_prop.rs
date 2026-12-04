//! 아이템 속성 enum (CHR-02).
//!
//! 원본 `WzComparerR2.Common/CharaSim/{ItemPropType,ItemSpecType,ItemCoreSpecType}.cs`를 값 그대로 옮겼다.

/// 아이템 속성(`Item.Props`의 키).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemPropType {
    /// `price`
    Price = 1,
    /// `lv`
    Lv = 2,
    /// `reqLevel`
    ReqLevel = 3,
    /// `cash`
    Cash = 4,
    /// `quest`
    Quest = 5,
    /// `pquest`
    Pquest = 6,
    /// `tradeBlock`
    TradeBlock = 7,
    /// `notSale`
    NotSale = 8,
    /// `only`
    Only = 9,
    /// `tradeAvailable`
    TradeAvailable = 10,
    /// `accountSharable`
    AccountSharable = 11,
    /// `exchangeableOnce`
    ExchangeableOnce = 12,
    /// `accountSharableAfterExchange`
    AccountSharableAfterExchange = 13,
    /// `timeLimited`
    TimeLimited = 14,
    /// `setItemID`
    SetItemId = 15,
    /// `charismaEXP`
    CharismaExp = 16,
    /// `senseEXP`
    SenseExp = 17,
    /// `insightEXP`
    InsightExp = 18,
    /// `willEXP`
    WillExp = 19,
    /// `craftEXP`
    CraftExp = 20,
    /// `charmEXP`
    CharmExp = 21,
    /// `nickTag`
    NickTag = 22,
    /// `wonderGrade`
    WonderGrade = 23,
    /// `life`
    Life = 24,
    /// `permanent`
    Permanent = 25,
    /// `multiPet`
    MultiPet = 26,
    /// `limitedLife`
    LimitedLife = 27,
    /// `flatRate`
    FlatRate = 28,
    /// `noMoveToLocker`
    NoMoveToLocker = 29,
    /// `exp_minLev`
    ExpMinLev = 30,
    /// `exp_maxLev`
    ExpMaxLev = 31,
    /// `dressUpgrade`
    DressUpgrade = 32,
    /// `onlyCash`
    OnlyCash = 33,
    /// `noScroll`
    NoScroll = 34,
    /// `noRevive`
    NoRevive = 35,
    /// `pickupItem`
    PickupItem = 36,
    /// `longRange`
    LongRange = 37,
    /// `sweepForDrop`
    SweepForDrop = 38,
    /// `pickupAll`
    PickupAll = 39,
    /// `consumeHP`
    ConsumeHp = 40,
    /// `consumeMP`
    ConsumeMp = 41,
    /// `autoBuff`
    AutoBuff = 42,
    /// `giantPet`
    GiantPet = 43,
    /// `useTradeBlock`
    UseTradeBlock = 44,
    /// `level`
    Level = 45,
    /// `sharableOnce`
    SharableOnce = 46,
    /// `BTSLabel`
    BtsLabel = 47,
    /// `BLACKPINKLabel`
    BlackpinkLabel = 48,
    /// `addTooltip_tuc`
    AddTooltipTuc = 49,
    /// `addTooltip_tucCnt`
    AddTooltipTucCnt = 50,
    /// `pointCost`
    PointCost = 51,
    /// `tamingMob`
    TamingMob = 52,
    /// `cashTradeBlock`
    CashTradeBlock = 53,
    /// `noPetEquipCoupon`
    NoPetEquipCoupon = 54,
    /// `mintable`
    Mintable = 55,
}

impl ItemPropType {
    /// 원본 C# 이름(진단·골든용).
    #[must_use]
    pub const fn original_name(self) -> &'static str {
        match self {
            Self::Price => "price",
            Self::Lv => "lv",
            Self::ReqLevel => "reqLevel",
            Self::Cash => "cash",
            Self::Quest => "quest",
            Self::Pquest => "pquest",
            Self::TradeBlock => "tradeBlock",
            Self::NotSale => "notSale",
            Self::Only => "only",
            Self::TradeAvailable => "tradeAvailable",
            Self::AccountSharable => "accountSharable",
            Self::ExchangeableOnce => "exchangeableOnce",
            Self::AccountSharableAfterExchange => "accountSharableAfterExchange",
            Self::TimeLimited => "timeLimited",
            Self::SetItemId => "setItemID",
            Self::CharismaExp => "charismaEXP",
            Self::SenseExp => "senseEXP",
            Self::InsightExp => "insightEXP",
            Self::WillExp => "willEXP",
            Self::CraftExp => "craftEXP",
            Self::CharmExp => "charmEXP",
            Self::NickTag => "nickTag",
            Self::WonderGrade => "wonderGrade",
            Self::Life => "life",
            Self::Permanent => "permanent",
            Self::MultiPet => "multiPet",
            Self::LimitedLife => "limitedLife",
            Self::FlatRate => "flatRate",
            Self::NoMoveToLocker => "noMoveToLocker",
            Self::ExpMinLev => "exp_minLev",
            Self::ExpMaxLev => "exp_maxLev",
            Self::DressUpgrade => "dressUpgrade",
            Self::OnlyCash => "onlyCash",
            Self::NoScroll => "noScroll",
            Self::NoRevive => "noRevive",
            Self::PickupItem => "pickupItem",
            Self::LongRange => "longRange",
            Self::SweepForDrop => "sweepForDrop",
            Self::PickupAll => "pickupAll",
            Self::ConsumeHp => "consumeHP",
            Self::ConsumeMp => "consumeMP",
            Self::AutoBuff => "autoBuff",
            Self::GiantPet => "giantPet",
            Self::UseTradeBlock => "useTradeBlock",
            Self::Level => "level",
            Self::SharableOnce => "sharableOnce",
            Self::BtsLabel => "BTSLabel",
            Self::BlackpinkLabel => "BLACKPINKLabel",
            Self::AddTooltipTuc => "addTooltip_tuc",
            Self::AddTooltipTucCnt => "addTooltip_tucCnt",
            Self::PointCost => "pointCost",
            Self::TamingMob => "tamingMob",
            Self::CashTradeBlock => "cashTradeBlock",
            Self::NoPetEquipCoupon => "noPetEquipCoupon",
            Self::Mintable => "mintable",
        }
    }

    /// 숫자 값.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// WZ `info` 자식 이름으로 찾는다(대소문자 무시).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "price" => Some(Self::Price),
            "lv" => Some(Self::Lv),
            "reqlevel" => Some(Self::ReqLevel),
            "cash" => Some(Self::Cash),
            "quest" => Some(Self::Quest),
            "pquest" => Some(Self::Pquest),
            "tradeblock" => Some(Self::TradeBlock),
            "notsale" => Some(Self::NotSale),
            "only" => Some(Self::Only),
            "tradeavailable" => Some(Self::TradeAvailable),
            "accountsharable" => Some(Self::AccountSharable),
            "exchangeableonce" => Some(Self::ExchangeableOnce),
            "accountsharableafterexchange" => Some(Self::AccountSharableAfterExchange),
            "timelimited" => Some(Self::TimeLimited),
            "setitemid" => Some(Self::SetItemId),
            "charismaexp" => Some(Self::CharismaExp),
            "senseexp" => Some(Self::SenseExp),
            "insightexp" => Some(Self::InsightExp),
            "willexp" => Some(Self::WillExp),
            "craftexp" => Some(Self::CraftExp),
            "charmexp" => Some(Self::CharmExp),
            "nicktag" => Some(Self::NickTag),
            "wondergrade" => Some(Self::WonderGrade),
            "life" => Some(Self::Life),
            "permanent" => Some(Self::Permanent),
            "multipet" => Some(Self::MultiPet),
            "limitedlife" => Some(Self::LimitedLife),
            "flatrate" => Some(Self::FlatRate),
            "nomovetolocker" => Some(Self::NoMoveToLocker),
            "exp_minlev" => Some(Self::ExpMinLev),
            "exp_maxlev" => Some(Self::ExpMaxLev),
            "dressupgrade" => Some(Self::DressUpgrade),
            "onlycash" => Some(Self::OnlyCash),
            "noscroll" => Some(Self::NoScroll),
            "norevive" => Some(Self::NoRevive),
            "pickupitem" => Some(Self::PickupItem),
            "longrange" => Some(Self::LongRange),
            "sweepfordrop" => Some(Self::SweepForDrop),
            "pickupall" => Some(Self::PickupAll),
            "consumehp" => Some(Self::ConsumeHp),
            "consumemp" => Some(Self::ConsumeMp),
            "autobuff" => Some(Self::AutoBuff),
            "giantpet" => Some(Self::GiantPet),
            "usetradeblock" => Some(Self::UseTradeBlock),
            "level" => Some(Self::Level),
            "sharableonce" => Some(Self::SharableOnce),
            "btslabel" => Some(Self::BtsLabel),
            "blackpinklabel" => Some(Self::BlackpinkLabel),
            "addtooltip_tuc" => Some(Self::AddTooltipTuc),
            "addtooltip_tuccnt" => Some(Self::AddTooltipTucCnt),
            "pointcost" => Some(Self::PointCost),
            "tamingmob" => Some(Self::TamingMob),
            "cashtradeblock" => Some(Self::CashTradeBlock),
            "nopetequipcoupon" => Some(Self::NoPetEquipCoupon),
            "mintable" => Some(Self::Mintable),
            _ => None,
        }
    }
}

/// 아이템 스펙(`Item.Specs`의 키).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemSpecType {
    /// `recipe`
    Recipe = 100,
    /// `reqSkill`
    ReqSkill = 101,
    /// `reqSkillLevel`
    ReqSkillLevel = 102,
    /// `reqSkillProficiency`
    ReqSkillProficiency = 103,
    /// `recipeValidDay`
    RecipeValidDay = 104,
    /// `recipeUseCount`
    RecipeUseCount = 105,
    /// `cosmetic`
    Cosmetic = 106,
    /// `morph`
    Morph = 107,
}

impl ItemSpecType {
    /// 원본 C# 이름(진단·골든용).
    #[must_use]
    pub const fn original_name(self) -> &'static str {
        match self {
            Self::Recipe => "recipe",
            Self::ReqSkill => "reqSkill",
            Self::ReqSkillLevel => "reqSkillLevel",
            Self::ReqSkillProficiency => "reqSkillProficiency",
            Self::RecipeValidDay => "recipeValidDay",
            Self::RecipeUseCount => "recipeUseCount",
            Self::Cosmetic => "cosmetic",
            Self::Morph => "morph",
        }
    }

    /// 숫자 값.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// WZ `info` 자식 이름으로 찾는다(대소문자 무시).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "recipe" => Some(Self::Recipe),
            "reqskill" => Some(Self::ReqSkill),
            "reqskilllevel" => Some(Self::ReqSkillLevel),
            "reqskillproficiency" => Some(Self::ReqSkillProficiency),
            "recipevalidday" => Some(Self::RecipeValidDay),
            "recipeusecount" => Some(Self::RecipeUseCount),
            "cosmetic" => Some(Self::Cosmetic),
            "morph" => Some(Self::Morph),
            _ => None,
        }
    }
}

/// 코어 아이템 스펙(`Item.CoreSpecs`의 키).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemCoreSpecType {
    /// `Ctrl_mobLv`
    CtrlMobLv = 0,
    /// `Ctrl_mobHPRate`
    CtrlMobHpRate = 1,
    /// `Ctrl_mobRate`
    CtrlMobRate = 2,
    /// `Ctrl_mobRateSpecial`
    CtrlMobRateSpecial = 3,
    /// `Ctrl_change_Mob`
    CtrlChangeMob = 4,
    /// `Ctrl_change_BGM`
    CtrlChangeBgm = 5,
    /// `Ctrl_change_BackGrnd`
    CtrlChangeBackGrnd = 6,
    /// `Ctrl_partyExp`
    CtrlPartyExp = 7,
    /// `Ctrl_partyExpSpecial`
    CtrlPartyExpSpecial = 8,
    /// `Ctrl_addMob`
    CtrlAddMob = 9,
    /// `Ctrl_dropRate`
    CtrlDropRate = 10,
    /// `Ctrl_dropRateSpecial`
    CtrlDropRateSpecial = 11,
    /// `Ctrl_dropRate_Herb`
    CtrlDropRateHerb = 12,
    /// `Ctrl_dropRate_Mineral`
    CtrlDropRateMineral = 13,
    /// `Ctrl_dropRareEquip`
    CtrlDropRareEquip = 14,
    /// `Ctrl_reward`
    CtrlReward = 15,
    /// `Ctrl_addMission`
    CtrlAddMission = 16,
}

impl ItemCoreSpecType {
    /// 원본 C# 이름(진단·골든용).
    #[must_use]
    pub const fn original_name(self) -> &'static str {
        match self {
            Self::CtrlMobLv => "Ctrl_mobLv",
            Self::CtrlMobHpRate => "Ctrl_mobHPRate",
            Self::CtrlMobRate => "Ctrl_mobRate",
            Self::CtrlMobRateSpecial => "Ctrl_mobRateSpecial",
            Self::CtrlChangeMob => "Ctrl_change_Mob",
            Self::CtrlChangeBgm => "Ctrl_change_BGM",
            Self::CtrlChangeBackGrnd => "Ctrl_change_BackGrnd",
            Self::CtrlPartyExp => "Ctrl_partyExp",
            Self::CtrlPartyExpSpecial => "Ctrl_partyExpSpecial",
            Self::CtrlAddMob => "Ctrl_addMob",
            Self::CtrlDropRate => "Ctrl_dropRate",
            Self::CtrlDropRateSpecial => "Ctrl_dropRateSpecial",
            Self::CtrlDropRateHerb => "Ctrl_dropRate_Herb",
            Self::CtrlDropRateMineral => "Ctrl_dropRate_Mineral",
            Self::CtrlDropRareEquip => "Ctrl_dropRareEquip",
            Self::CtrlReward => "Ctrl_reward",
            Self::CtrlAddMission => "Ctrl_addMission",
        }
    }

    /// 숫자 값.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// WZ `info` 자식 이름으로 찾는다(대소문자 무시).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "ctrl_moblv" => Some(Self::CtrlMobLv),
            "ctrl_mobhprate" => Some(Self::CtrlMobHpRate),
            "ctrl_mobrate" => Some(Self::CtrlMobRate),
            "ctrl_mobratespecial" => Some(Self::CtrlMobRateSpecial),
            "ctrl_change_mob" => Some(Self::CtrlChangeMob),
            "ctrl_change_bgm" => Some(Self::CtrlChangeBgm),
            "ctrl_change_backgrnd" => Some(Self::CtrlChangeBackGrnd),
            "ctrl_partyexp" => Some(Self::CtrlPartyExp),
            "ctrl_partyexpspecial" => Some(Self::CtrlPartyExpSpecial),
            "ctrl_addmob" => Some(Self::CtrlAddMob),
            "ctrl_droprate" => Some(Self::CtrlDropRate),
            "ctrl_dropratespecial" => Some(Self::CtrlDropRateSpecial),
            "ctrl_droprate_herb" => Some(Self::CtrlDropRateHerb),
            "ctrl_droprate_mineral" => Some(Self::CtrlDropRateMineral),
            "ctrl_droprareequip" => Some(Self::CtrlDropRareEquip),
            "ctrl_reward" => Some(Self::CtrlReward),
            "ctrl_addmission" => Some(Self::CtrlAddMission),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ItemPropType, ItemSpecType};

    #[test]
    fn item_props_parse_by_name() {
        assert_eq!(ItemPropType::from_name("price"), Some(ItemPropType::Price));
        assert_eq!(
            ItemPropType::from_name("tradeBlock"),
            Some(ItemPropType::TradeBlock)
        );
        assert_eq!(
            ItemPropType::from_name("addTooltip_tuc"),
            Some(ItemPropType::AddTooltipTuc)
        );
        assert_eq!(ItemPropType::from_name("nope"), None);
        assert_eq!(ItemSpecType::from_name("morph"), Some(ItemSpecType::Morph));
    }
}
