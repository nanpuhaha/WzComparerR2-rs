//! CharaSim 모델 (CHR-01~CHR-12).
//!
//! 원본은 `Common/CharaSim/*.cs` + 메인 앱의 `CharaSim/*.cs`에 걸쳐 40여 개 모델이 있다.
//! 모델은 `Wz_Node`를 받아 `CreateFromNode`로 만들어지고, `StringLinker`가 이름·설명을 붙인다.
//!
//! # 구현 순서 제안
//!
//! `docs/feature-map.md` §8의 M2가 "모델 + 요약문" 단계다. 장비(CHR-01)가 가장 크므로
//! **속성 enum을 문자열 키 테이블로 옮기는 것**부터 시작한다(버전별 이름 변형 흡수).

pub mod gear;

pub use gear::Gear;
