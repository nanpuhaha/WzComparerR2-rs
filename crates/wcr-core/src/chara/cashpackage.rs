//! 캐시 패키지·상품 모델 (CHR-06) — 원본 `CashPackage.cs`·`Commodity.cs`.
//!
//! * `CashPackage`: `Item/Cash/<분류>.img/<ID>` 노드와 `Etc/CashPackage.img`(또는 상품 목록)의
//!   `SN` 목록을 읽는다.
//! * `Commodity`: `Etc/Commodity.img/<SN>` 노드의 가격·기간·세계 목록을 읽고
//!   [`CommodityPriceInfo`]로 메소/Reboot 여부를 계산한다.
//!
//! # 원본과 같은 점
//!
//! * `CashPackage`의 ID는 노드 이름이 정수이거나 `<정수>.img`일 때만 나온다.
//! * `Commodity`의 각 값은 `Convert.ToString(값)`을 `Int32.TryParse`한 결과다(문자열 숫자 허용,
//!   실패는 0).
//! * `termEnd`는 값이 0이 아니면 `YYYYMMDD/HHmmss` 꼴(`value/100`, `value%100`), 0이면 원문.
//! * `PriceInfo`의 `Meso`는 `SN / 10000000 == 8`, `Reboot`은 세계 목록에 45가 있고 1·0이 둘 다
//!   있지 않을 때.
//!
//! # 원본과 다른 점(의도)
//!
//! * 아이콘 픽셀은 디코드하지 않는다 — 있는지만 기록한다(UOL 해석은 앱이 한다).

use wcr_wz::{WzNode, WzValue};

use crate::chara::value::{read_int_ex as read_int, value_text};

/// 캐시 패키지 하나(원본 `CashPackage`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CashPackage {
    /// 아이템 ID.
    pub item_id: i32,
    /// 이름(`name`).
    pub name: Option<String>,
    /// 설명(`desc`).
    pub desc: Option<String>,
    /// `onlyCash`.
    pub only_cash: i32,
    /// 포함 상품 일련번호(`SN/*`).
    pub sn: Vec<i32>,
    /// 아이콘이 있는가.
    pub has_icon: bool,
}

impl CashPackage {
    /// 아이템 노드에서 패키지를 만든다(원본 `CashPackage.CreateFromNode`).
    ///
    /// `package_node`는 `SN` 목록을 가진 노드(`Etc/CashPackage.img/<ID>`)다 — 없으면 `None`.
    #[must_use]
    pub fn from_node(item_node: &WzNode, package_node: Option<&WzNode>) -> Option<Self> {
        let item_id = parse_item_id(&item_node.name)?;
        let mut package = Self {
            item_id,
            ..Self::default()
        };
        for sub in &item_node.children {
            match sub.name.as_str() {
                "icon" => {
                    package.has_icon = matches!(sub.value, WzValue::Canvas(_) | WzValue::Uol(_));
                }
                "name" => package.name = value_text(sub),
                "desc" => package.desc = value_text(sub),
                "onlyCash" => package.only_cash = int_value(sub),
                _ => {}
            }
        }
        if let Some(sn_node) = package_node.and_then(|node| node.find("SN")) {
            for entry in &sn_node.children {
                package.sn.push(int_value(entry));
            }
        }
        Some(package)
    }
}

/// `CashPackage`의 ID 규칙 — 정수 이름 또는 `<정수>.img`.
///
/// `.img` 뒤에 다른 글자가 붙은 이름(`900.img.bak`)·음수 ID는 받지 않는다.
fn parse_item_id(name: &str) -> Option<i32> {
    let id = if let Ok(id) = name.parse::<i32>() {
        id
    } else {
        let stem = name.strip_suffix(".img")?;
        stem.parse().ok()?
    };
    (id > 0).then_some(id)
}

/// `Convert.ToString` → `Int32.TryParse`(실패는 0).
fn int_value(node: &WzNode) -> i32 {
    read_int(node)
        .or_else(|| value_text(node).and_then(|text| text.trim().parse().ok()))
        .unwrap_or(0)
}

/// 상품 하나(원본 `Commodity`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Commodity {
    /// 일련번호.
    pub sn: i32,
    /// 아이템 ID.
    pub item_id: i32,
    /// 수량.
    pub count: i32,
    /// 가격.
    pub price: i32,
    /// 보너스.
    pub bonus: i32,
    /// 기간(일).
    pub period: i32,
    /// 우선순위.
    pub priority: i32,
    /// 요구 인기도.
    pub req_pop: i32,
    /// 요구 레벨.
    pub req_lev: i32,
    /// 성별.
    pub gender: i32,
    /// 판매 여부.
    pub on_sale: i32,
    /// 분류.
    pub class: i32,
    /// 구매 제한.
    pub limit: i32,
    /// 세계 원문(`gameWorld`).
    pub game_world: Option<String>,
    /// 세계 목록(`gameWorld`를 `/`로 나눈 숫자).
    pub game_worlds: Vec<i32>,
    /// 최대 구매 제한.
    pub limit_max: i32,
    /// 제한 퀘스트 ID.
    pub limit_quest_id: i32,
    /// 원가.
    pub original_price: i32,
    /// 할인율.
    pub discount: i32,
    /// `PbCash`.
    pub pb_cash: i32,
    /// `PbPoint`.
    pub pb_point: i32,
    /// `PbGift`.
    pub pb_gift: i32,
    /// 환불 가능.
    pub refundable: i32,
    /// 웹 상점 여부.
    pub web_shop: i32,
    /// 기간 시작.
    pub term_start: i32,
    /// 기간 끝(`YYYYMMDD/HHmmss` 또는 원문).
    pub term_end: Option<String>,
    /// 가격 정보(원본 생성자에서 계산).
    pub price_info: CommodityPriceInfo,
}

/// 상품 가격 비교 키(원본 `CommodityPriceInfo`).
///
/// 정렬 순서는 원본 `CompareTo`와 같다 — **Reboot → Count → Meso → Price**.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommodityPriceInfo {
    /// Reboot 세계 전용인가.
    pub reboot: bool,
    /// 수량.
    pub count: i32,
    /// 메소 상품인가.
    pub meso: bool,
    /// 가격.
    pub price: i32,
}

impl Commodity {
    /// 노드에서 상품을 만든다(원본 `Commodity.CreateFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        let mut commodity = Self::default();
        for sub in &node.children {
            let value = int_value(sub);
            match sub.name.as_str() {
                "SN" => commodity.sn = value,
                "ItemId" => commodity.item_id = value,
                "Count" => commodity.count = value,
                "Price" => commodity.price = value,
                "Bonus" => commodity.bonus = value,
                "Period" => commodity.period = value,
                "Priority" => commodity.priority = value,
                "ReqPOP" => commodity.req_pop = value,
                "ReqLEV" => commodity.req_lev = value,
                "Gender" => commodity.gender = value,
                "OnSale" => commodity.on_sale = value,
                "Class" => commodity.class = value,
                "Limit" => commodity.limit = value,
                "LimitMax" => commodity.limit_max = value,
                "LimitQuestID" => commodity.limit_quest_id = value,
                "gameWorld" => {
                    let text = value_text(sub).unwrap_or_default();
                    commodity.game_worlds = text
                        .split('/')
                        .filter_map(|part| part.trim().parse().ok())
                        .collect();
                    commodity.game_world = Some(text);
                }
                "originalPrice" => commodity.original_price = value,
                "discount" => commodity.discount = value,
                "PbCash" => commodity.pb_cash = value,
                "PbPoint" => commodity.pb_point = value,
                "PbGift" => commodity.pb_gift = value,
                "Refundable" => commodity.refundable = value,
                "WebShop" => commodity.web_shop = value,
                "termStart" => commodity.term_start = value,
                "termEnd" => {
                    commodity.term_end = Some(if value != 0 {
                        format!("{:08}/{:02}0000", value / 100, value % 100)
                    } else {
                        value_text(sub).unwrap_or_default()
                    });
                }
                _ => {}
            }
        }
        commodity.price_info = CommodityPriceInfo {
            reboot: commodity.game_worlds.contains(&45)
                && (!commodity.game_worlds.contains(&1) || !commodity.game_worlds.contains(&0)),
            count: commodity.count,
            meso: commodity.sn / 10_000_000 == 8,
            price: commodity.price,
        };
        commodity
    }
}

/// 이름이 상품 노드인지(정수 이름).
#[must_use]
pub fn is_commodity_name(name: &str) -> bool {
    name.parse::<i32>().is_ok()
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{CashPackage, Commodity, CommodityPriceInfo};

    #[test]
    fn cash_package_reads_item_and_sn_list() {
        let mut item = WzNode::directory("0900.img");
        item.push(WzNode::string("name", "세트"));
        item.push(WzNode::string("desc", "설명"));
        item.push(WzNode::int("onlyCash", 1));
        let mut package = WzNode::directory("91000");
        let mut sn = WzNode::directory("SN");
        sn.push(WzNode::int("0", 10));
        sn.push(WzNode::string("1", "20"));
        package.push(sn);
        let cash = CashPackage::from_node(&item, Some(&package)).expect("package");
        assert_eq!(cash.item_id, 900);
        assert_eq!(cash.name.as_deref(), Some("세트"));
        assert_eq!(cash.desc.as_deref(), Some("설명"));
        assert_eq!(cash.only_cash, 1);
        assert_eq!(cash.sn, vec![10, 20]);
        assert!(!cash.has_icon);
    }

    #[test]
    fn cash_package_item_id_accepts_stem() {
        let item = WzNode::directory("09001234.img");
        let cash = CashPackage::from_node(&item, None).expect("package");
        assert_eq!(cash.item_id, 900_1234);
        assert!(CashPackage::from_node(&WzNode::directory("info"), None).is_none());
    }

    #[test]
    fn commodity_formats_term_end_and_price_info() {
        let mut node = WzNode::directory("80000001");
        node.push(WzNode::int("SN", 80_000_001));
        node.push(WzNode::int("ItemId", 5_000_000));
        node.push(WzNode::int("Count", 1));
        node.push(WzNode::int("Price", 990));
        node.push(WzNode::string("gameWorld", "45/1"));
        node.push(WzNode::int("termEnd", 2026123123));
        let commodity = Commodity::from_node(&node);
        assert_eq!(commodity.sn, 80_000_001);
        assert!(commodity.price_info.meso, "SN/10000000 == 8이면 메소");
        assert_eq!(commodity.term_end.as_deref(), Some("20261231/230000"));
        assert_eq!(commodity.game_worlds, vec![45, 1]);
        // 원본: 45가 있고 (1이 없거나 0이 없으면) Reboot — [45, 1]은 Reboot다.
        assert!(commodity.price_info.reboot, "[45, 1]은 Reboot");
    }

    #[test]
    fn commodity_price_info_orders_like_upstream() {
        let cheap = CommodityPriceInfo {
            reboot: false,
            count: 1,
            meso: false,
            price: 100,
        };
        let expensive = CommodityPriceInfo {
            price: 200,
            ..cheap
        };
        assert!(cheap < expensive);
        let reboot = CommodityPriceInfo {
            reboot: true,
            ..cheap
        };
        assert!(cheap < reboot, "Reboot가 가장 먼저 비교된다");
    }

    #[test]
    fn commodity_zero_term_end_keeps_text() {
        let mut node = WzNode::directory("1");
        node.push(WzNode::string("termEnd", "상시"));
        let commodity = Commodity::from_node(&node);
        assert_eq!(commodity.term_end.as_deref(), Some("상시"));
    }
}
