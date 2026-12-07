//! 월드 아카이브 그림 종류 (CHR-06) — 원본 `WorldArchiveImageType.cs`.
//!
//! 몹/NPC 월드 아카이브 카드가 어느 그림(`stand`·`illust`·`fly`·`default`·`custom`)을 쓰는지
//! 나타내는 작은 열거형이다. 값은 원본과 같다(`Unknown = -1`).

/// 월드 아카이브 그림 종류(원본 `WorldArchiveImageType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum WorldArchiveImageType {
    /// 알 수 없음(-1).
    #[default]
    Unknown = -1,
    /// 서 있는 그림(0).
    Stand = 0,
    /// 일러스트(1).
    Illust = 1,
    /// 나는 그림(2).
    Fly = 2,
    /// 기본 그림(3).
    Default = 3,
    /// 사용자 지정(4).
    Custom = 4,
}

impl WorldArchiveImageType {
    /// 값으로 찾는다(정의 밖은 [`WorldArchiveImageType::Unknown`]).
    ///
    /// 원본은 `(WorldArchiveImageType)value` 캐스팅이라 정의 밖 값도 만들 수 있지만, Rust
    /// 열거형은 그럴 수 없어 가장 가까운 뜻(`Unknown`)으로 떨어뜨린다.
    #[must_use]
    pub const fn from_value(value: i32) -> Self {
        match value {
            0 => Self::Stand,
            1 => Self::Illust,
            2 => Self::Fly,
            3 => Self::Default,
            4 => Self::Custom,
            _ => Self::Unknown,
        }
    }

    /// 노드 이름으로 찾는다(`stand`·`illust`·`fly`·`default`·`custom`, 대소문자 무시).
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "stand" => Self::Stand,
            "illust" => Self::Illust,
            "fly" => Self::Fly,
            "default" => Self::Default,
            "custom" => Self::Custom,
            _ => Self::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WorldArchiveImageType;

    #[test]
    fn values_match_upstream() {
        assert_eq!(WorldArchiveImageType::Unknown as i32, -1);
        assert_eq!(WorldArchiveImageType::Stand as i32, 0);
        assert_eq!(WorldArchiveImageType::Custom as i32, 4);
    }

    #[test]
    fn lookups_fall_back_to_unknown() {
        assert_eq!(
            WorldArchiveImageType::from_value(2),
            WorldArchiveImageType::Fly
        );
        assert_eq!(
            WorldArchiveImageType::from_value(9),
            WorldArchiveImageType::Unknown
        );
        assert_eq!(
            WorldArchiveImageType::from_name(" Illust "),
            WorldArchiveImageType::Illust
        );
        assert_eq!(
            WorldArchiveImageType::from_name("nope"),
            WorldArchiveImageType::Unknown
        );
    }
}
