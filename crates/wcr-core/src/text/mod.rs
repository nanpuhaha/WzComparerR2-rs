//! 텍스트 계층 — 게임 문자열 마크업 해석 (CHR-09).
//!
//! 원본 `WzComparerR2.Common/Text/{Parser,DocumentElements,TextAlignment}.cs`에 해당한다.
//! Slice 2는 **색·줄바꿈·인라인 이미지 자리**까지만 옮긴다(폰트 스택과 정렬은 카드 렌더러가
//! 하나의 폰트로 그리므로 쓰지 않는다). 값 치환은 [`crate::summary`]가 이 파서를 쓴다.

pub mod markup;
