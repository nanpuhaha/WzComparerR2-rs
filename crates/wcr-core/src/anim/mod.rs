//! 애니메이션 런타임 (ANI-01~03) — 지금은 스파인만 둔다.
//!
//! * [`spine`] — Spine 2.x JSON / 4.x JSON·바이너리 판독, 애틀러스, 타임라인 포즈 평가.
//!
//! 프레임 애니메이션(ANI-01)·멀티프레임(ANI-02)은 MapRender Slice 2에서 앱 해석기
//! (`wcr-app::maprender::Resolver` + `wcr-render::map::SpriteSequence`)로 이미 동작한다.
//! 그 코드는 WZ 노드·캔버스에 붙어 있어 이 크레이트로 옮기지 않았다(그림 해석은 앱 몫).

pub mod spine;
