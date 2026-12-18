//! WZ / `.ms` / `.img` 컨테이너 파서 (순수 Rust).
//!
//! # 경계 (불변식)
//!
//! 이 크레이트는 **GUI·렌더러 의존성이 없어야 한다**. `egui`, `wgpu`, `eframe`을 쓰지 않고,
//! 텍스처는 "디코드된 픽셀 버퍼"까지만 다룬다. 이 규칙은 문서가 아니라
//! `cargo xtask verify-arch`가 매니페스트와 소스를 직접 스캔해 기계적으로 강제한다.
//!
//! # 이식 원본
//!
//! `WzComparerR2.WzLib`(C#). 기능 ID와 대응 파일은 `docs/feature-map.md` §5-A를 따른다.
//!
//! # 현재 상태
//!
//! * WZ-01(PKG1 트리 열기·base.wz 병합·확장 WZ 자동탐지·분할 WZ 병합)이 실제로 동작한다.
//!   키 판별(BMS/KMS/GMS), wz 버전/해시 버전 탐색, 이미지 오프셋 검증, 노드 이름 복호,
//!   KMST1125+ 분할 세트(`X.ini` + `X_000.wz`…) 병합, 합성 픽스처 골든까지 포함한다.
//! * WZ-04(PKG2 KMST1208)가 실제로 동작한다: 383바이트 난수 헤더 판정(이중 HMAC-SHA256 해시),
//!   위치 의존 키로 암호화된 디렉터리(엔트리 수·노드 타입·이름·길이/체크섬·오프셋) 복호.
//! * WZ-05(`.img` 파싱)가 실제로 동작한다: 태그별 노드 트리, 문자열 참조, 체크섬, zlib 픽셀 해제,
//!   소리·다각형·UOL·RawData·동영상 메타데이터, `.lua` 본문.
//! * WZ-07(텍스처 픽셀 디코드)이 실제로 동작한다: [`texture::decode`]가 ARGB1555/4444/8888,
//!   RGB565(+scale), DXT1/3/5, BC7, RGBA1010102, R16, A8, RGBA32Float을 RGBA8로 바꾼다
//!   ([`WzImage::decode_canvas`]).
//! * 폴더 레이아웃([`WzPackage::open_folder`])이 실제로 동작한다: 빈 최상위 디렉터리를
//!   `<디렉터리 이름>/<디렉터리 이름>.wz` 하위 세트로 채우고(`loadWzAsFolder`), `Base.wz`는
//!   부모 폴더의 형제 세트에서 찾는다.
//! * WZ-09(MCV 동영상)는 헤더·프레임 표 판독까지 동작한다([`video::McvHeader`]). VP8/VP9
//!   디코드는 아직 없다.
//! * 텍스트 img(WZ-06)·다른 PKG2 프로파일(KMST1201~1206)은 명시적인
//!   [`WzError::Unsupported`] 지점으로 남아 있다. 조용히 틀린 값을 돌려주는 스텁은 두지 않는다.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod container;
pub mod crypto;
pub mod error;
pub mod folder;
mod hash;
pub mod image;
pub mod inflate;
pub mod ms;
pub mod node;
pub mod pkg2;
mod reader;
pub mod sound;
#[cfg(feature = "fixtures")]
pub mod testkit;
pub mod texture;
pub mod video;

// 합성 픽스처 빌더. `feature = "fixtures"`로 바깥 크레이트의 통합 테스트에 노출될 때는
// (a) 일부 빌더만 쓰이므로 dead_code를, (b) 테스트 데이터를 만드는 코드라 `expect`를 허용한다.
// 라이브러리 경로(파서·디코더)에는 이 예외가 적용되지 않는다.
#[cfg(any(test, feature = "fixtures"))]
#[allow(dead_code, clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod fixture;
#[cfg(any(test, feature = "fixtures"))]
#[allow(dead_code, clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod fixture_img;
#[cfg(any(test, feature = "fixtures"))]
#[allow(dead_code, clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod fixture_ms;
#[cfg(any(test, feature = "fixtures"))]
#[allow(dead_code, clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod fixture_tex;
#[cfg(any(test, feature = "fixtures"))]
#[allow(dead_code, clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod fixture_video;
#[cfg(test)]
mod golden_tests;

pub use container::{LoadOptions, PackageKind, WzHeader, WzPackage, WzSourceFile};
pub use crypto::{DirCipher, KeyKind};
pub use error::{Result, WzError};
pub use folder::FolderOptions;
pub use image::{WzImage, checksum_of};
pub use ms::{MsEntry, MsFile, MsHeader, MsVersion};
pub use node::{
    MsImageRef, UolResolution, WzCanvas, WzImageRef, WzNode, WzRawData, WzSound, WzSoundType,
    WzValue, WzVideo, WzWaveFormat,
};
pub use video::{McvDataFlags, McvFrameInfo, McvHeader};
