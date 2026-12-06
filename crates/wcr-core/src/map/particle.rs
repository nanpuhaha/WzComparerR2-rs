//! 파티클 시스템 (MAP-06) — 원본 `Particles/*`의 결정적 CPU 재현.
//!
//! 원본은 두 갈래다.
//!
//! * **data_type 0** (`ParticleDesc`) — 고전 방식. `totalParticle`·`angle`·`life`·`GRAVITY`·
//!   `RADIUS`·색/알파 중간점을 읽어 이미터 하나로 쏜다(원본 `ParticleSystem.LoadDescription`).
//! * **data_type 1/2/3** (`ParticleDesc1`/`ParticleDesc3`) — 모듈 방식. `init_modules`·
//!   `update_modules`·`output_modules`의 `ParticleParameter`를 시간·난수로 표본한다.
//!   3은 트랙(`0`,`1`…)이 각자 `item`(보통 data_type 1)을 갖는 묶음이다.
//!
//! 여기서는 **그림을 모른 채** 시뮬레이션만 한다. 각 파티클은 텍스처 참조([`SpriteRef`])와
//! 위치·크기·회전·색을 내놓고, 앱이 텍스처를 풀어 `wcr-render`에 넘긴다. 난수는
//! xorshift64\* 시드로 고정해 같은 입력이면 같은 궤적·골든이 나온다.
//!
//! # 원본과 같은 점
//!
//! * 고전: 발생률 계산(`total / min(duration,1)` 또는 `total / life`), `GRAVITY`의 방사 가속,
//!   `RADIUS`의 회전 이동, `MiddlePoint` 알파 보간을 그대로 옮겼다.
//! * 모듈: `ParticleParameter.Sample`의 모드 0~7과 3차 베지어 구간을 옮겼다. 30fps 고정 스텝이
//!   아니라 호출자가 주는 `dt`를 그대로 쓰므로 프레임레이트와 무관하다(원본도 `elapsed`를 쓴다).
//!
//! # 한계
//!
//! * compute 셰이더(`update_cs5_bin`/`output_cs5_bin`)의 GPU 연산은 재현하지 않는다 — 모듈
//!   파라미터로 표현되는 위치·속도·중력·회전·크기·색만 계산한다.
//! * 트랙의 `leader_emitter_index`(꼬리)와 `texture_sheet_animation`은 아직 쓰지 않는다.
//! * 메시·트레일(`ParticleDesc2`)은 리전 텍스처로 근사한다.

use wcr_wz::WzNode;

use super::{int_of, text_of};
use crate::map::SpriteRef;

/// 이미터 하나가 동시에 살릴 수 있는 파티클 수 상한.
///
/// 손상된 `max_particle_count`·`totalParticle`(예: `1e9`, `Inf`)이 그대로 오면 첫 스텝에서
/// 메모리가 터진다. 원본 데이터의 실제 상한(수백~수천)보다 넉넉한 값을 둔다.
pub const MAX_PARTICLES_PER_EMITTER: usize = 4096;

/// 고전 파티클의 혼합 함수(원본 `ParticleBlendFunc`, D3D11 값).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendFunc {
    /// `ZERO`.
    #[default]
    Zero,
    /// `ONE`.
    One,
    /// `SRC_COLOR`.
    SrcColor,
    /// `INV_SRC_COLOR`.
    InvSrcColor,
    /// `SRC_ALPHA`.
    SrcAlpha,
    /// `INV_SRC_ALPHA`.
    InvSrcAlpha,
    /// `DEST_ALPHA`.
    DestAlpha,
    /// `INV_DEST_ALPHA`.
    InvDestAlpha,
    /// `DEST_COLOR`.
    DestColor,
    /// `INV_DEST_COLOR`.
    InvDestColor,
}

impl BlendFunc {
    /// 원본 값(1~10).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Zero,
            3 => Self::SrcColor,
            4 => Self::InvSrcColor,
            5 => Self::SrcAlpha,
            6 => Self::InvSrcAlpha,
            7 => Self::DestAlpha,
            8 => Self::InvDestAlpha,
            9 => Self::DestColor,
            10 => Self::InvDestColor,
            _ => Self::One,
        }
    }

    /// 목적지에 더하는 혼합인가(원본 `BlendState.Additive`와 같은 판정).
    #[must_use]
    pub const fn is_additive(self, destination: Self) -> bool {
        matches!(self, Self::SrcAlpha | Self::One)
            && matches!(destination, Self::One | Self::SrcAlpha)
    }
}

/// 고전 파티클 설명(원본 `ParticleDesc`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LegacyDesc {
    /// `totalParticle`.
    pub total_particle: i32,
    /// `angle`(도).
    pub angle: f32,
    /// `angleVar`.
    pub angle_var: f32,
    /// `duration`(초, -1이면 무한).
    pub duration: f32,
    /// `blendFuncSrc`.
    pub blend_src: BlendFunc,
    /// `blendFuncDst`.
    pub blend_dst: BlendFunc,
    /// `startColor`(RGBA).
    pub start_color: [u8; 4],
    /// `startColorVar`.
    pub start_color_var: [u8; 4],
    /// `endColor`.
    pub end_color: [u8; 4],
    /// `endColorVar`.
    pub end_color_var: [u8; 4],
    /// `MiddlePoint0`(%).
    pub middle_point0: i32,
    /// `MiddlePointAlpha0`.
    pub middle_alpha0: i32,
    /// `MiddlePoint1`(%).
    pub middle_point1: i32,
    /// `MiddlePointAlpha1`.
    pub middle_alpha1: i32,
    /// `startSize`.
    pub start_size: f32,
    /// `startSizeVar`.
    pub start_size_var: f32,
    /// `endSize`.
    pub end_size: f32,
    /// `endSizeVar`.
    pub end_size_var: f32,
    /// `posX`.
    pub pos_x: f32,
    /// `posY`.
    pub pos_y: f32,
    /// `posVarX`.
    pub pos_var_x: f32,
    /// `posVarY`.
    pub pos_var_y: f32,
    /// `startSpin`.
    pub start_spin: f32,
    /// `startSpinVar`.
    pub start_spin_var: f32,
    /// `endSpin`.
    pub end_spin: f32,
    /// `endSpinVar`.
    pub end_spin_var: f32,
    /// `GRAVITY`.
    pub gravity: Option<GravityDesc>,
    /// `RADIUS`.
    pub radius: Option<RadiusDesc>,
    /// `life`(초).
    pub life: f32,
    /// `lifeVar`.
    pub life_var: f32,
    /// `opacityModifyRGB`.
    pub opacity_modify_rgb: bool,
    /// `texture`.
    pub texture: Option<SpriteRef>,
}

/// 고전 파티클의 중력(원본 `ParticleGravityDesc`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GravityDesc {
    /// `x`.
    pub x: f32,
    /// `y`.
    pub y: f32,
    /// `speed`.
    pub speed: f32,
    /// `speedVar`.
    pub speed_var: f32,
    /// `radialAccel`.
    pub radial_accel: f32,
    /// `radialAccelVar`.
    pub radial_accel_var: f32,
    /// `tangentialAccel`.
    pub tangential_accel: f32,
    /// `tangentialAccelVar`.
    pub tangential_accel_var: f32,
    /// `rotationIsDir`.
    pub rotation_is_dir: bool,
}

/// 고전 파티클의 원운동(원본 `ParticleRadiusDesc`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RadiusDesc {
    /// `startRadius`.
    pub start_radius: f32,
    /// `startRadiusVar`.
    pub start_radius_var: f32,
    /// `endRadius`.
    pub end_radius: f32,
    /// `endRadiusVar`.
    pub end_radius_var: f32,
    /// `rotatePerSecond`.
    pub rotate_per_second: f32,
    /// `rotatePerSecondVar`.
    pub rotate_per_second_var: f32,
}

/// 베지어 구간 하나(원본 `CurveSegment`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CurveSegment {
    /// 시작 시각(0~1).
    pub begin: f32,
    /// 끝 시각.
    pub end: f32,
    /// 시작 값.
    pub a: f32,
    /// 제어점 1.
    pub b: f32,
    /// 제어점 2.
    pub c: f32,
    /// 끝 값.
    pub d: f32,
}

/// 모듈 파라미터(원본 `ParticleParameter`).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleParameter {
    /// `element_count`(1~4).
    pub components: i32,
    /// `variable_type`(0~7).
    pub mode: i32,
    /// `fvalue0` — 아래 값.
    pub lower: [f32; 4],
    /// `fvalue1` — 위 값.
    pub upper: [f32; 4],
    /// `cvalue0`/`curve_value0` — 채널별 구간.
    pub curves_lower: [Vec<CurveSegment>; 4],
    /// `cvalue1`/`curve_value1`.
    pub curves_upper: [Vec<CurveSegment>; 4],
    /// 이름 해시 소금(원본 `node.Text` 누적).
    pub salt: f32,
    /// `fvalue0`의 채널별 배율(원본 `curveMultiplier`).
    pub multiplier: [f32; 4],
}

impl Default for ParticleParameter {
    fn default() -> Self {
        Self {
            components: 1,
            mode: 0,
            lower: [0.0; 4],
            upper: [0.0; 4],
            curves_lower: std::array::from_fn(|_| Vec::new()),
            curves_upper: std::array::from_fn(|_| Vec::new()),
            salt: 0.0,
            multiplier: [1.0; 4],
        }
    }
}

impl ParticleParameter {
    /// 노드 하나를 읽는다(원본 `ParticleParameter.Read`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        let mut parameter = Self {
            components: int_of(node.find("element_count")).unwrap_or(1).clamp(0, 4),
            mode: int_of(node.find("variable_type")).unwrap_or(0),
            lower: vector4(node.find("fvalue0")),
            upper: vector4(node.find("fvalue1")),
            ..Self::default()
        };
        for (channel, slot) in parameter.multiplier.iter_mut().enumerate() {
            *slot = node
                .find("fvalue0")
                .and_then(|value| value.children.get(channel))
                .and_then(|child| child.name.parse::<f32>().ok())
                .unwrap_or(1.0);
        }
        for byte in node.name.bytes() {
            parameter.salt = (parameter.salt * 17.0 + f32::from(byte)) % 8192.0;
        }
        for set in 0..2 {
            let Some(curve) = node
                .find(&format!("cvalue{set}"))
                .or_else(|| node.find(&format!("curve_value{set}")))
            else {
                continue;
            };
            let target = if set == 0 {
                &mut parameter.curves_lower
            } else {
                &mut parameter.curves_upper
            };
            for (channel, slot) in target.iter_mut().enumerate() {
                let Some(source) = curve.find(&channel.to_string()) else {
                    continue;
                };
                let mut segments: Vec<CurveSegment> = source
                    .children
                    .iter()
                    .map(|part| CurveSegment {
                        begin: float_of(part.find("begin")),
                        end: float_of(part.find("end")),
                        a: float_of(part.find("p0")),
                        b: float_of(part.find("p1")),
                        c: float_of(part.find("p2")),
                        d: float_of(part.find("p3")),
                    })
                    .collect();
                segments.sort_by(|left, right| {
                    left.begin
                        .total_cmp(&right.begin)
                        .then(left.end.total_cmp(&right.end))
                });
                *slot = segments;
            }
        }
        parameter
    }

    /// 시각·난수로 값을 표본한다(원본 `Sample`).
    #[must_use]
    pub fn sample(&self, time: f32, random: f32) -> [f32; 4] {
        let mode = if self.mode == 6 { 0 } else { self.mode };
        let a = if mode == 2 || mode == 3 {
            self.curve(0, time, self.lower)
        } else {
            self.lower
        };
        if mode == 0 || mode == 2 {
            return a;
        }
        let b = if mode == 3 {
            self.curve(1, time, self.upper)
        } else {
            self.upper
        };
        let shared = hash(random + self.salt);
        let mix = if mode == 7 {
            [shared; 4]
        } else {
            [
                shared,
                hash(random + self.salt + 1.0),
                hash(random + self.salt + 2.0),
                hash(random + self.salt + 3.0),
            ]
        };
        let mut out = [0.0; 4];
        for channel in 0..4 {
            out[channel] = a[channel] + (b[channel] - a[channel]) * mix[channel];
        }
        out
    }

    fn curve(&self, set: usize, time: f32, fallback: [f32; 4]) -> [f32; 4] {
        let mut result = fallback;
        let segments_sets = if set == 0 {
            &self.curves_lower
        } else {
            &self.curves_upper
        };
        for channel in 0..usize::try_from(self.components.clamp(0, 4)).unwrap_or(0) {
            let segments = &segments_sets[channel];
            if segments.is_empty() {
                continue;
            }
            result[channel] = segments
                .last()
                .map_or(fallback[channel], |segment| segment.d);
            for segment in segments {
                if time < segment.begin {
                    result[channel] = segment.a;
                    break;
                }
                if time <= segment.end && segment.end > segment.begin {
                    let t =
                        ((time - segment.begin) / (segment.end - segment.begin)).clamp(0.0, 1.0);
                    let s = 1.0 - t;
                    result[channel] = s * s * s * segment.a
                        + 3.0 * s * s * t * segment.b
                        + 3.0 * s * t * t * segment.c
                        + t * t * t * segment.d;
                    break;
                }
            }
        }
        result
    }
}

/// 모듈 하나(원본 `ParticleModule`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParticleModule {
    /// `module_name`.
    pub name: String,
    /// 파라미터(이름 → 값).
    pub parameters: std::collections::BTreeMap<String, ParticleParameter>,
}

impl ParticleModule {
    /// 파라미터 하나를 표본한다.
    #[must_use]
    pub fn sample(&self, key: &str, time: f32, random: f32, fallback: [f32; 4]) -> [f32; 4] {
        self.parameters
            .get(key)
            .map_or(fallback, |parameter| parameter.sample(time, random))
    }

    /// 값 하나(첫 성분).
    #[must_use]
    pub fn value(&self, key: &str, fallback: f32) -> f32 {
        self.parameters
            .get(key)
            .map_or(fallback, |parameter| parameter.sample(0.0, 0.5)[0])
    }
}

/// 모듈 파티클의 텍스처·혼합(원본 `ParticleMaterial`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParticleMaterial {
    /// `texture`.
    pub texture: Option<SpriteRef>,
    /// `blend_src`.
    pub blend_src: BlendFunc,
    /// `blend_dst`.
    pub blend_dst: BlendFunc,
    /// `output_modules`.
    pub modules: Vec<ParticleModule>,
}

/// 모듈 파티클 이미터 하나(원본 `ParticleDesc1`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModularDesc {
    /// 이름.
    pub name: String,
    /// `max_particle_count`.
    pub max_particles: i32,
    /// `burst_count`.
    pub burst_count: f32,
    /// `burst_rate`.
    pub burst_rate: f32,
    /// `emitter_life_time`.
    pub emitter_life: f32,
    /// `loop`.
    pub looped: bool,
    /// `prewarm`.
    pub prewarm: bool,
    /// `prewarm_time`.
    pub prewarm_time: f32,
    /// `longest_lifetime`.
    pub longest_life: f32,
    /// `init_modules`.
    pub initializers: Vec<ParticleModule>,
    /// `update_modules`.
    pub updaters: Vec<ParticleModule>,
    /// 텍스처·출력 모듈.
    pub material: ParticleMaterial,
}

/// 파티클 설명(원본 `LoadParticleDesc`의 결과).
#[derive(Debug, Clone, PartialEq)]
pub enum ParticleDesc {
    /// data_type 0.
    Legacy(LegacyDesc),
    /// data_type 1/2.
    Modular(ModularDesc),
    /// data_type 3 — 트랙 묶음. 각 항목은 (위치, 배율, 회전, 이미터).
    Group(Vec<GroupTrack>),
}

/// data_type 3의 트랙 하나.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupTrack {
    /// `leader_emitter_index`(-1이면 없음).
    pub leader: i32,
    /// `position`(x,y).
    pub position: ParticleParameter,
    /// `scale`.
    pub scale: ParticleParameter,
    /// `rotation`.
    pub rotation: ParticleParameter,
    /// `loop`.
    pub looped: bool,
    /// `item`.
    pub item: Box<ParticleDesc>,
}

impl ParticleDesc {
    /// 노드 하나를 읽는다(원본 `ResourceLoader.LoadParticleDesc`).
    ///
    /// # Errors
    ///
    /// 지원하지 않는 `data_type`이면 오류 문구를 돌려준다(원본도 `NotSupportedException`).
    pub fn from_node(node: &WzNode) -> Result<Self, String> {
        let data_type = int_of(node.find("data_type")).unwrap_or(0);
        match data_type {
            0 => Ok(Self::Legacy(read_legacy(node))),
            1 | 2 => Ok(Self::Modular(read_modular(node)?)),
            3 => Ok(Self::Group(read_group(node)?)),
            other => Err(format!("지원하지 않는 파티클 data_type {other}")),
        }
    }

    /// 이미터 수(진단).
    #[must_use]
    pub fn emitter_count(&self) -> usize {
        match self {
            Self::Legacy(_) | Self::Modular(_) => 1,
            Self::Group(tracks) => tracks.iter().map(|track| track.item.emitter_count()).sum(),
        }
    }
}

fn read_legacy(node: &WzNode) -> LegacyDesc {
    let mut desc = LegacyDesc {
        texture: node
            .find("texture")
            .and_then(|node| sprite_ref_at(node, "texture")),
        ..LegacyDesc::default()
    };
    for child in &node.children {
        match child.name.as_str() {
            "totalParticle" => desc.total_particle = int_of(Some(child)).unwrap_or(0),
            "angle" => desc.angle = float_of(Some(child)),
            "angleVar" => desc.angle_var = float_of(Some(child)),
            "duration" => desc.duration = float_of(Some(child)),
            "blendFuncSrc" => {
                desc.blend_src = BlendFunc::from_code(int_of(Some(child)).unwrap_or(2));
            }
            "blendFuncDst" => {
                desc.blend_dst = BlendFunc::from_code(int_of(Some(child)).unwrap_or(2));
            }
            "startColor" => desc.start_color = color_of(Some(child)),
            "startColorVar" => desc.start_color_var = color_of(Some(child)),
            "endColor" => desc.end_color = color_of(Some(child)),
            "endColorVar" => desc.end_color_var = color_of(Some(child)),
            "MiddlePoint0" => desc.middle_point0 = int_of(Some(child)).unwrap_or(0),
            "MiddlePointAlpha0" => desc.middle_alpha0 = int_of(Some(child)).unwrap_or(0),
            "MiddlePoint1" => desc.middle_point1 = int_of(Some(child)).unwrap_or(0),
            "MiddlePointAlpha1" => desc.middle_alpha1 = int_of(Some(child)).unwrap_or(0),
            "startSize" => desc.start_size = float_of(Some(child)),
            "startSizeVar" => desc.start_size_var = float_of(Some(child)),
            "endSize" => desc.end_size = float_of(Some(child)),
            "endSizeVar" => desc.end_size_var = float_of(Some(child)),
            "posX" => desc.pos_x = float_of(Some(child)),
            "posY" => desc.pos_y = float_of(Some(child)),
            "posVarX" => desc.pos_var_x = float_of(Some(child)),
            "posVarY" => desc.pos_var_y = float_of(Some(child)),
            "startSpin" => desc.start_spin = float_of(Some(child)),
            "startSpinVar" => desc.start_spin_var = float_of(Some(child)),
            "endSpin" => desc.end_spin = float_of(Some(child)),
            "endSpinVar" => desc.end_spin_var = float_of(Some(child)),
            "life" => desc.life = float_of(Some(child)),
            "lifeVar" => desc.life_var = float_of(Some(child)),
            "opacityModifyRGB" => desc.opacity_modify_rgb = int_of(Some(child)).unwrap_or(0) != 0,
            "GRAVITY" => {
                desc.gravity = Some(GravityDesc {
                    x: float_of(child.find("x")),
                    y: float_of(child.find("y")),
                    speed: float_of(child.find("speed")),
                    speed_var: float_of(child.find("speedVar")),
                    radial_accel: float_of(child.find("radialAccel")),
                    radial_accel_var: float_of(child.find("radialAccelVar")),
                    tangential_accel: float_of(child.find("tangentialAccel")),
                    tangential_accel_var: float_of(child.find("tangentialAccelVar")),
                    rotation_is_dir: int_of(child.find("rotationIsDir")).unwrap_or(0) != 0,
                });
            }
            "RADIUS" => {
                desc.radius = Some(RadiusDesc {
                    start_radius: float_of(child.find("startRadius")),
                    start_radius_var: float_of(child.find("startRadiusVar")),
                    end_radius: float_of(child.find("endRadius")),
                    end_radius_var: float_of(child.find("endRadiusVar")),
                    rotate_per_second: float_of(child.find("rotatePerSecond")),
                    rotate_per_second_var: float_of(child.find("rotatePerSecondVar")),
                });
            }
            _ => {}
        }
    }
    desc
}

fn read_modular(node: &WzNode) -> Result<ModularDesc, String> {
    let name = text_of(node.find("name")).unwrap_or_else(|| node.name.clone());
    let shared = node.find("value_objects");
    let initializers = read_modules(node.find("init_modules"), shared);
    let updaters = read_modules(node.find("update_modules"), shared);
    let mut material = ParticleMaterial {
        texture: node
            .find("texture")
            .and_then(|node| sprite_ref_at(node, "texture")),
        blend_src: BlendFunc::from_code(int_of(node.find("blend_src")).unwrap_or(5)),
        // 기본은 표준 알파 혼합(SrcAlpha/InvSrcAlpha)이다. 1(`Zero`)을 쓰면 그리지 않는 것과 같다.
        blend_dst: BlendFunc::from_code(int_of(node.find("blend_dst")).unwrap_or(6)),
        modules: read_modules(node.find("output_modules"), shared),
    };
    // `renderers/0`이 있으면 그쪽 텍스처·혼합이 우선이다(원본 `ReadParticleMaterial`).
    // 없는 값은 부모 값을 그대로 둔다(예전에는 `renderers/0`이 늘 덮어써 부모 설정을 잃었다).
    if let Some(renderer) = node
        .find("renderers")
        .and_then(|renderers| renderers.children.first())
    {
        if let Some(texture) = renderer
            .find("texture")
            .and_then(|node| sprite_ref_at(node, "renderers/0/texture"))
        {
            material.texture = Some(texture);
        }
        if let Some(code) = int_of(renderer.find("blend_src")) {
            material.blend_src = BlendFunc::from_code(code);
        }
        if let Some(code) = int_of(renderer.find("blend_dst")) {
            material.blend_dst = BlendFunc::from_code(code);
        }
        if renderer.find("output_modules").is_some() {
            material.modules = read_modules(renderer.find("output_modules"), shared);
        }
    }
    let longest = float_of(node.find("longest_lifetime"));
    let mut desc = ModularDesc {
        name,
        max_particles: float_of(node.find("max_particle_count")) as i32,
        burst_count: float_of(node.find("burst_count")),
        burst_rate: float_of(node.find("burst_rate")),
        emitter_life: float_of(node.find("emitter_life_time")),
        looped: flag_of(node.find("loop")),
        prewarm: flag_of(node.find("prewarm")),
        prewarm_time: float_of(node.find("prewarm_time")),
        longest_life: longest,
        initializers,
        updaters,
        material,
    };
    if desc.max_particles < 0 {
        desc.max_particles = 0;
    }
    if desc.longest_life <= 0.0 {
        // `life_time` 파라미터의 위·아래 값으로 최장 수명을 추정한다(원본과 같은 목적).
        for module in &desc.initializers {
            if let Some(life) = module.parameters.get("life_time") {
                desc.longest_life = desc.longest_life.max(life.lower[0]).max(life.upper[0]);
                for step in 0..=16 {
                    let time = step as f32 / 16.0;
                    desc.longest_life = desc
                        .longest_life
                        .max(life.curve(0, time, life.lower)[0])
                        .max(life.curve(1, time, life.upper)[0]);
                }
            }
        }
    }
    Ok(desc)
}

fn read_group(node: &WzNode) -> Result<Vec<GroupTrack>, String> {
    let mut tracks = Vec::new();
    for child in &node.children {
        if child.find("item").is_none() {
            continue;
        }
        let Some(item) = child.find("item") else {
            continue;
        };
        tracks.push(GroupTrack {
            leader: int_of(child.find("leader_emitter_index")).unwrap_or(-1),
            position: child
                .find("position")
                .map(ParticleParameter::from_node)
                .unwrap_or_default(),
            scale: child
                .find("scale")
                .map(ParticleParameter::from_node)
                .unwrap_or_default(),
            rotation: child
                .find("rotation")
                .map(ParticleParameter::from_node)
                .unwrap_or_default(),
            looped: flag_of(child.find("loop")),
            item: Box::new(ParticleDesc::from_node(item)?),
        });
    }
    Ok(tracks)
}

/// 모듈 목록을 읽는다. 자식이 문자열이면 `value_objects/<이름>`에서 파라미터를 가져온다.
fn read_modules(group: Option<&WzNode>, shared: Option<&WzNode>) -> Vec<ParticleModule> {
    let Some(group) = group else {
        return Vec::new();
    };
    let mut modules = Vec::new();
    for entry in &group.children {
        let name = if let wcr_wz::WzValue::String(name) = &entry.value {
            name.clone()
        } else {
            text_of(entry.find("module_name")).unwrap_or_else(|| entry.name.clone())
        };
        if name.is_empty() || name.parse::<f32>().is_ok() {
            continue;
        }
        let values = entry
            .find("value_objects")
            .or_else(|| shared.and_then(|shared| shared.find(&name)));
        let mut parameters = std::collections::BTreeMap::new();
        if let Some(values) = values {
            for value in &values.children {
                parameters.insert(value.name.clone(), ParticleParameter::from_node(value));
            }
        }
        modules.push(ParticleModule { name, parameters });
    }
    modules
}

/// 파티클 하나(그리는 데 필요한 값).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleInstance {
    /// 텍스처 참조.
    pub texture: SpriteRef,
    /// 월드 x.
    pub x: f32,
    /// 월드 y.
    pub y: f32,
    /// 그림 크기(px, 고전 방식 `startSize`/`endSize` 보간). 0이면 [`Self::scale`]을 쓴다.
    pub size: f32,
    /// 그림 배율(모듈 방식 `start_scale` × `scale_over_lifetime`).
    pub scale: f32,
    /// 회전(도).
    pub rotation: f32,
    /// 색(RGBA, 0~1).
    pub color: [f32; 4],
    /// 가산 혼합인가.
    pub additive: bool,
}

/// 결정적 난수(xorshift64\*).
#[derive(Debug, Clone)]
pub struct ParticleRandom {
    state: u64,
}

impl ParticleRandom {
    /// 시드로 만든다(0은 xorshift에서 못 쓰므로 고정값으로 바꾼다).
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut state = self.state;
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        self.state = state;
        state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// 0 이상 1 미만.
    #[must_use]
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / (1_u64 << 24) as f32
    }

    /// `min..max` 균등.
    #[must_use]
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        if !min.is_finite() || !max.is_finite() || max <= min {
            return min;
        }
        min + (max - min) * self.next_f32()
    }

    /// 원본 `NextVar(value, var)` — `value ± var`. 음수·비유한 분산은 0으로 본다.
    #[must_use]
    pub fn var(&mut self, value: f32, variance: f32) -> f32 {
        if !value.is_finite() {
            return 0.0;
        }
        if !variance.is_finite() || variance == 0.0 {
            return value;
        }
        let variance = variance.abs();
        self.range(value - variance, value + variance)
    }

    /// 원본 `NextVar(value, var, true)` — 음수가 되지 않게.
    #[must_use]
    pub fn var_positive(&mut self, value: f32, variance: f32) -> f32 {
        self.var(value, variance).max(0.0)
    }

    /// 확률 판정.
    #[must_use]
    pub fn chance(&mut self, probability: f32) -> bool {
        self.next_f32() < probability.clamp(0.0, 1.0)
    }
}

/// 살아 있는 파티클(내부 상태).
#[derive(Debug, Clone)]
struct LiveParticle {
    x: f32,
    y: f32,
    /// 이미터 원점(방사 가속 기준).
    origin_x: f32,
    origin_y: f32,
    dir_x: f32,
    dir_y: f32,
    angle: f32,
    start_color: [f32; 4],
    end_color: [f32; 4],
    start_size: f32,
    end_size: f32,
    start_spin: f32,
    end_spin: f32,
    life: f32,
    time: f32,
    radial_acc: f32,
    start_radius: f32,
    end_radius: f32,
    rotate_per_second: f32,
    alpha_points: Vec<([f32; 2], [f32; 2])>,
    texture: SpriteRef,
    additive: bool,
    /// 이 파티클만의 난수 하나 — 매 프레임 다시 뽑지 않도록 저장한다(떨림 방지).
    sample_seed: f32,
}

/// 고전 이미터 하나(배치 = 그룹).
#[derive(Debug, Clone, Default)]
struct LegacyGroup {
    x: f32,
    y: f32,
    time: f32,
    active: bool,
    emitted: f32,
}

/// 모듈 이미터 상태.
#[derive(Debug, Clone)]
struct ModularEmitter {
    desc: ModularDesc,
    elapsed: f32,
    spawn_accum: f32,
    particles: Vec<LiveParticle>,
    offset_x: f32,
    offset_y: f32,
    /// `start_hidden` 배치인가 — 숨김 배치는 발생하지 않는다.
    active: bool,
}

/// 파티클 시스템 하나(맵의 파티클 배치 하나에 대응).
#[derive(Debug, Clone)]
pub struct ParticleSystem {
    desc: ParticleDesc,
    random: ParticleRandom,
    legacy_groups: Vec<LegacyGroup>,
    modular: Vec<ModularEmitter>,
    legacy_particles: Vec<LiveParticle>,
    prewarmed: bool,
}

impl ParticleSystem {
    /// 설명과 시드로 만든다. 이미터는 [`Self::add_placement`]에서 배치마다 만든다.
    #[must_use]
    pub fn new(desc: ParticleDesc, seed: u64) -> Self {
        Self {
            desc,
            random: ParticleRandom::new(seed),
            legacy_groups: Vec::new(),
            modular: Vec::new(),
            legacy_particles: Vec::new(),
            prewarmed: false,
        }
    }

    /// 배치 하나를 더한다(고전 방식은 그룹, 모듈 방식은 이미터 오프셋).
    ///
    /// 같은 시스템에 여러 번 부르면 배치마다 이미터 한 벌이 생긴다. `start_hidden` 배치는
    /// 만들어 두되 발생시키지 않는다.
    pub fn add_placement(&mut self, x: f32, y: f32, start_hidden: bool) {
        match &self.desc {
            ParticleDesc::Legacy(_) => {
                self.legacy_groups.push(LegacyGroup {
                    x,
                    y,
                    time: 0.0,
                    active: !start_hidden,
                    emitted: 0.0,
                });
            }
            _ => {
                let mut emitters = Vec::new();
                collect_emitters(&self.desc, Some((x, y)), &mut self.random, &mut emitters);
                for emitter in &mut emitters {
                    emitter.active = !start_hidden;
                }
                self.modular.extend(emitters);
            }
        }
    }

    /// 설명.
    #[must_use]
    pub fn desc(&self) -> &ParticleDesc {
        &self.desc
    }

    /// 살아 있는 파티클 수.
    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.legacy_particles.len()
            + self
                .modular
                .iter()
                .map(|emitter| emitter.particles.len())
                .sum::<usize>()
    }

    /// 한 스텝 진행한다.
    pub fn step(&mut self, dt_seconds: f32) {
        if !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }
        if !self.prewarmed {
            self.prewarm();
            self.prewarmed = true;
        }
        let dt = dt_seconds.min(0.25);
        self.step_legacy(dt);
        self.step_modular(dt);
    }

    /// 지금 그릴 파티클들.
    #[must_use]
    pub fn particles(&self) -> Vec<ParticleInstance> {
        let mut out = Vec::with_capacity(self.particle_count());
        for particle in &self.legacy_particles {
            let normalized = if particle.life <= 0.0 {
                1.0
            } else {
                (particle.time / particle.life).clamp(0.0, 1.0)
            };
            if normalized >= 1.0 {
                continue;
            }
            out.push(legacy_instance(particle, normalized));
        }
        for emitter in &self.modular {
            for particle in &emitter.particles {
                let normalized = if particle.life <= 0.0 {
                    1.0
                } else {
                    (particle.time / particle.life).clamp(0.0, 1.0)
                };
                if normalized >= 1.0 {
                    continue;
                }
                out.push(modular_instance(emitter, particle, normalized));
            }
        }
        out
    }

    fn prewarm(&mut self) {
        let Self {
            modular, random, ..
        } = self;
        let step = 1.0 / 30.0;
        for emitter in modular.iter_mut() {
            if !emitter.desc.prewarm || !emitter.active {
                continue;
            }
            let longest = emitter
                .desc
                .prewarm_time
                .max(emitter.desc.emitter_life)
                .min(10.0);
            if !longest.is_finite() || longest <= 0.0 {
                continue;
            }
            let mut elapsed = 0.0;
            while elapsed < longest {
                step_emitter(emitter, step, random);
                elapsed += step;
            }
        }
    }

    fn step_legacy(&mut self, dt: f32) {
        let ParticleDesc::Legacy(desc) = &self.desc else {
            return;
        };
        let texture = match &desc.texture {
            Some(texture) => texture.clone(),
            None => return,
        };
        let additive = desc.blend_src.is_additive(desc.blend_dst);
        let total = desc.total_particle.max(0) as f32;
        let rate = if desc.duration > 0.0 {
            total / desc.duration.min(1.0)
        } else {
            total / desc.life.max(1.0)
        };
        // 손상된 값(`Inf`·`NaN`·음수)이 누적 루프를 무한히 돌지 않도록 막는다.
        let rate = if rate.is_finite() {
            rate.clamp(0.0, MAX_PARTICLES_PER_EMITTER as f32)
        } else {
            0.0
        };
        let max_particles = (desc.total_particle.max(0) as usize).min(MAX_PARTICLES_PER_EMITTER);
        for group_index in 0..self.legacy_groups.len() {
            let group = self.legacy_groups[group_index].clone();
            if !group.active && group.time <= 0.0 {
                continue;
            }
            // 발생 — `accum -= 1.0` 무한 루프 대신 이번 스텝에 만들 개수를 상한 안에서 계산한다.
            if group.active && self.legacy_particles.len() < max_particles {
                let accum = self.legacy_groups[group_index].emitted + rate * dt;
                let budget = max_particles - self.legacy_particles.len();
                let to_spawn = accum.floor().min(budget as f32) as usize;
                // 남은 잔여는 1 미만으로 자른다(예산에 막힌 몫은 버린다).
                self.legacy_groups[group_index].emitted =
                    (accum - to_spawn as f32).clamp(0.0, 0.999);
                for _ in 0..to_spawn {
                    if let Some(particle) =
                        emit_legacy(desc, &mut self.random, &group, &texture, additive)
                        && particle.life > 0.0
                    {
                        self.legacy_particles.push(particle);
                    }
                }
            }
            if desc.duration > 0.0 {
                self.legacy_groups[group_index].time += dt;
                if self.legacy_groups[group_index].time > desc.duration {
                    self.legacy_groups[group_index].active = false;
                }
            }
        }
        // 갱신.
        for particle in &mut self.legacy_particles {
            particle.time += dt;
            let normalized = if particle.life <= 0.0 {
                1.0
            } else {
                particle.time / particle.life
            };
            if normalized >= 1.0 {
                continue;
            }
            let (gravity_x, gravity_y) = desc.gravity.map_or((0.0, 0.0), |g| (g.x, g.y));
            let mut acc_x = gravity_x;
            let mut acc_y = gravity_y;
            // 방사 가속은 이미터 원점 기준이다(월드 원점이 아니다).
            let rel_x = particle.x - particle.origin_x;
            let rel_y = particle.y - particle.origin_y;
            let length = (rel_x * rel_x + rel_y * rel_y).sqrt();
            if length > 0.0 {
                let nx = rel_x / length;
                let ny = rel_y / length;
                acc_x += nx * particle.radial_acc;
                acc_y += ny * particle.radial_acc;
            }
            particle.dir_x += acc_x * dt;
            particle.dir_y += acc_y * dt;
            particle.x += particle.dir_x * dt;
            particle.y += particle.dir_y * dt;
            particle.angle += particle.rotate_per_second * dt;
            let radius = particle.start_radius
                + (particle.end_radius - particle.start_radius) * normalized.clamp(0.0, 1.0);
            if radius > 0.0 {
                let radian = particle.angle.to_radians();
                particle.x += radian.cos() * radius * dt;
                particle.y += radian.sin() * radius * dt;
            }
        }
        self.legacy_particles
            .retain(|particle| particle.life > 0.0 && particle.time / particle.life < 1.0);
    }

    fn step_modular(&mut self, dt: f32) {
        let Self {
            modular, random, ..
        } = self;
        for emitter in modular.iter_mut() {
            step_emitter(emitter, dt, random);
        }
    }
}

/// 모듈 이미터 하나를 한 스텝 진행한다(프리웜도 같은 함수를 쓴다).
fn step_emitter(emitter: &mut ModularEmitter, dt: f32, random: &mut ParticleRandom) {
    emitter.elapsed += dt;
    let desc = emitter.desc.clone();
    let max = (desc.max_particles.max(0) as usize).min(MAX_PARTICLES_PER_EMITTER);
    if max > 0 && emitter.particles.len() < max {
        let rate = emitter_spawn_rate(&desc, max);
        // 손상된 `burst_count`·`burst_rate`가 `Inf`/`NaN`이면 발생시키지 않는다.
        let rate = if rate.is_finite() {
            rate.clamp(0.0, MAX_PARTICLES_PER_EMITTER as f32)
        } else {
            0.0
        };
        if emitter.active
            && rate > 0.0
            && (desc.looped || emitter.elapsed <= desc.emitter_life.max(dt))
        {
            let accum = emitter.spawn_accum + rate * dt;
            let budget = max - emitter.particles.len();
            let to_spawn = accum.floor().min(budget as f32) as usize;
            emitter.spawn_accum = (accum - to_spawn as f32).clamp(0.0, 0.999);
            for _ in 0..to_spawn {
                let Some(particle) = emit_modular(&desc, random) else {
                    emitter.spawn_accum = 0.0;
                    break;
                };
                emitter.particles.push(particle);
            }
        }
    }
    update_particles(emitter, &desc, dt);
}

/// 살아 있는 파티클을 갱신하고 수명이 다한 것을 걷어낸다.
fn update_particles(emitter: &mut ModularEmitter, desc: &ModularDesc, dt: f32) {
    for particle in &mut emitter.particles {
        particle.time += dt;
        let normalized = if particle.life <= 0.0 {
            1.0
        } else {
            (particle.time / particle.life).clamp(0.0, 1.0)
        };
        if normalized >= 1.0 {
            continue;
        }
        // update_modules: move·rotate·gravity.
        let mut speed_scale = 1.0;
        let mut gravity = (0.0_f32, 0.0_f32);
        for module in &desc.updaters {
            match module.name.as_str() {
                "move" => {
                    if let Some(velocity) = module.parameters.get("velocity") {
                        // 파티클마다 고정된 난수로 표본한다(매 프레임 새 난수면 떨린다).
                        let value = velocity.sample(normalized, particle.sample_seed);
                        particle.dir_x = value[0];
                        particle.dir_y = value[1];
                    }
                }
                "gravity" => {
                    let value = module.sample("acceleration", normalized, 0.5, [0.0; 4]);
                    gravity = (value[0], value[1]);
                }
                "speed_over_lifetime" => {
                    let value = module.sample("speed", normalized, 0.5, [1.0; 4]);
                    speed_scale = value[0];
                }
                _ => {}
            }
        }
        particle.dir_x += gravity.0 * dt;
        particle.dir_y += gravity.1 * dt;
        particle.x += particle.dir_x * dt * speed_scale;
        particle.y += particle.dir_y * dt * speed_scale;
        particle.angle += particle.rotate_per_second * dt;
        let rotation = rotation_over_lifetime(desc, normalized, particle.sample_seed);
        if let Some(rotation) = rotation {
            particle.angle = rotation;
        }
    }
    emitter
        .particles
        .retain(|particle| particle.life > 0.0 && particle.time / particle.life < 1.0);
}

fn emitter_spawn_rate(desc: &ModularDesc, max: usize) -> f32 {
    if desc.burst_count > 0.0 && desc.burst_rate > 0.0 {
        return desc.burst_count * desc.burst_rate;
    }
    let life = desc.emitter_life.max(desc.longest_life).max(0.25);
    max as f32 / life
}

fn collect_emitters(
    desc: &ParticleDesc,
    offset: Option<(f32, f32)>,
    random: &mut ParticleRandom,
    out: &mut Vec<ModularEmitter>,
) {
    match desc {
        ParticleDesc::Legacy(_) => {}
        ParticleDesc::Modular(desc) => {
            let (offset_x, offset_y) = offset.unwrap_or((0.0, 0.0));
            out.push(ModularEmitter {
                desc: desc.clone(),
                elapsed: 0.0,
                spawn_accum: 0.0,
                particles: Vec::new(),
                offset_x,
                offset_y,
                active: true,
            });
        }
        ParticleDesc::Group(tracks) => {
            for track in tracks {
                let position = track.position.sample(0.0, random.next_f32());
                let group_offset = (
                    offset.map_or(0.0, |(x, _)| x) + position[0],
                    offset.map_or(0.0, |(_, y)| y) + position[1],
                );
                collect_emitters(&track.item, Some(group_offset), random, out);
            }
        }
    }
}

fn emit_legacy(
    desc: &LegacyDesc,
    random: &mut ParticleRandom,
    group: &LegacyGroup,
    texture: &SpriteRef,
    additive: bool,
) -> Option<LiveParticle> {
    if !desc.life.is_finite() || desc.life <= 0.0 {
        return None;
    }
    let life = random.var_positive(desc.life, desc.life_var);
    let angle = random.var(desc.angle, desc.angle_var);
    let speed = desc
        .gravity
        .map_or(0.0, |g| random.var(g.speed, g.speed_var));
    let radians = angle.to_radians();
    let start_radius = desc.radius.map_or(0.0, |r| {
        random.var_positive(r.start_radius, r.start_radius_var)
    });
    let end_radius = desc
        .radius
        .map_or(0.0, |r| random.var_positive(r.end_radius, r.end_radius_var));
    let rotate_per_second = desc.radius.map_or(0.0, |r| {
        random.var_positive(r.rotate_per_second, r.rotate_per_second_var)
    });
    let sample_seed = random.next_f32();
    let mut alpha_points = Vec::new();
    if desc.middle_point0 > 0 {
        alpha_points.push((
            [0.0, desc.middle_point0 as f32 / 100.0],
            [0.0, desc.middle_alpha0 as f32],
        ));
    }
    if desc.middle_point1 > 0 {
        alpha_points.push((
            [0.0, desc.middle_point1 as f32 / 100.0],
            [0.0, desc.middle_alpha1 as f32],
        ));
    }
    Some(LiveParticle {
        x: group.x + desc.pos_x + random.var(0.0, desc.pos_var_x),
        y: group.y + desc.pos_y + random.var(0.0, desc.pos_var_y),
        origin_x: group.x,
        origin_y: group.y,
        dir_x: radians.cos() * speed,
        dir_y: -radians.sin() * speed,
        angle,
        start_color: legacy_color(desc.start_color, desc.start_color_var, random),
        end_color: legacy_color(desc.end_color, desc.end_color_var, random),
        start_size: random.var_positive(desc.start_size, desc.start_size_var),
        end_size: random.var_positive(desc.end_size, desc.end_size_var),
        start_spin: random.var(desc.start_spin, desc.start_spin_var),
        end_spin: random.var(desc.end_spin, desc.end_spin_var),
        life,
        time: 0.0,
        radial_acc: desc
            .gravity
            .map_or(0.0, |g| random.var(g.radial_accel, g.radial_accel_var)),
        start_radius,
        end_radius,
        rotate_per_second,
        alpha_points,
        texture: texture.clone(),
        additive,
        sample_seed,
    })
}

fn legacy_color(color: [u8; 4], variance: [u8; 4], random: &mut ParticleRandom) -> [f32; 4] {
    let mut out = [0.0; 4];
    for channel in 0..4 {
        let base = f32::from(color[channel]);
        let var = f32::from(variance[channel]);
        out[channel] = random.range(base - var, base + var).clamp(0.0, 255.0) / 255.0;
    }
    out
}

fn emit_modular(desc: &ModularDesc, random: &mut ParticleRandom) -> Option<LiveParticle> {
    let texture = desc.material.texture.clone()?;
    let mut life = 1.0;
    let mut x = 0.0;
    let mut y = 0.0;
    let mut speed = 0.0;
    let mut direction = random.next_f32() * std::f32::consts::TAU;
    let mut size = 1.0;
    let mut color = [1.0; 4];
    let mut rotation = 0.0;
    let mut angular = 0.0;
    for module in &desc.initializers {
        match module.name.as_str() {
            "required" => {
                life = module.parameter("life_time").map_or(life, |parameter| {
                    parameter.sample(0.0, random.next_f32())[0]
                });
            }
            "start_scale" => {
                size = module.parameter("scale").map_or(size, |parameter| {
                    parameter.sample(0.0, random.next_f32())[0]
                });
            }
            "start_size" => {
                size = module.parameter("size").map_or(size, |parameter| {
                    parameter.sample(0.0, random.next_f32())[0]
                });
            }
            "start_color" => {
                if let Some(parameter) = module.parameter("color") {
                    color = parameter.sample(0.0, random.next_f32());
                }
            }
            "start_rotation" => {
                rotation = module.parameter("rotation").map_or(rotation, |parameter| {
                    parameter.sample(0.0, random.next_f32())[0]
                });
            }
            "start_angular_velocity" => {
                angular = module
                    .parameter("angular_velocity")
                    .map_or(angular, |parameter| {
                        parameter.sample(0.0, random.next_f32())[0]
                    });
            }
            "start_speed" => {
                speed = module.parameter("speed").map_or(speed, |parameter| {
                    parameter.sample(0.0, random.next_f32())[0]
                });
            }
            "start_velocity" => {
                if let Some(parameter) = module.parameter("velocity") {
                    let value = parameter.sample(0.0, random.next_f32());
                    speed = value[0];
                    direction = value[1].to_radians();
                }
            }
            "shape_rectangle" | "shape_rectangle_easy" => {
                if let Some(parameter) = module.parameter("rect") {
                    let value = parameter.sample(0.0, random.next_f32());
                    x = random.range(-value[0].abs(), value[0].abs()) * 0.5;
                    y = random.range(-value[1].abs(), value[1].abs()) * 0.5;
                }
            }
            "shape_circle" | "shape_circle_easy" => {
                if let Some(parameter) = module.parameter("radius") {
                    let radius = parameter.sample(0.0, random.next_f32())[0].abs();
                    let theta = random.next_f32() * std::f32::consts::TAU;
                    // 반지름 분포는 한 번만 뽑아 x·y에 같이 쓴다(따로 뽑으면 모서리가 두꺼워진다).
                    let distance = radius * random.next_f32().sqrt();
                    x = theta.cos() * distance;
                    y = theta.sin() * distance;
                }
            }
            _ => {}
        }
    }
    if !life.is_finite() || life <= 0.0 {
        return None;
    }
    let additive = desc.material.blend_src.is_additive(desc.material.blend_dst);
    let sample_seed = random.next_f32();
    Some(LiveParticle {
        x,
        y,
        origin_x: 0.0,
        origin_y: 0.0,
        dir_x: direction.cos() * speed,
        dir_y: direction.sin() * speed,
        angle: rotation,
        start_color: color,
        end_color: color,
        start_size: size,
        end_size: size,
        start_spin: rotation,
        end_spin: rotation,
        life,
        time: 0.0,
        radial_acc: 0.0,
        start_radius: 0.0,
        end_radius: 0.0,
        rotate_per_second: angular,
        alpha_points: Vec::new(),
        texture,
        additive,
        sample_seed,
    })
}

impl ParticleModule {
    /// 파라미터 하나.
    #[must_use]
    pub fn parameter(&self, key: &str) -> Option<&ParticleParameter> {
        self.parameters.get(key)
    }
}

fn rotation_over_lifetime(desc: &ModularDesc, normalized: f32, seed: f32) -> Option<f32> {
    for module in &desc.material.modules {
        if module.name == "rotation_over_lifetime"
            && let Some(parameter) = module.parameter("rotation")
        {
            return Some(parameter.sample(normalized, seed)[0]);
        }
    }
    None
}

fn modular_instance(
    emitter: &ModularEmitter,
    particle: &LiveParticle,
    normalized: f32,
) -> ParticleInstance {
    let mut size = particle.start_size + (particle.end_size - particle.start_size) * normalized;
    for module in &emitter.desc.material.modules {
        if module.name == "scale_over_lifetime"
            && let Some(parameter) = module.parameter("scale")
        {
            size *= parameter.sample(normalized, 0.5)[0];
        }
    }
    let mut color = particle.start_color;
    for module in &emitter.desc.material.modules {
        if module.name == "color_over_lifetime"
            && let Some(parameter) = module.parameter("color")
        {
            color = parameter.sample(normalized, 0.5);
        }
    }
    let rotation = particle.start_spin + (particle.end_spin - particle.start_spin) * normalized;
    ParticleInstance {
        texture: particle.texture.clone(),
        x: emitter.offset_x + particle.x,
        y: emitter.offset_y + particle.y,
        size: 0.0,
        scale: size.max(0.0),
        rotation: rotation + particle.angle - particle.start_spin,
        color,
        additive: particle.additive,
    }
}

fn legacy_instance(particle: &LiveParticle, normalized: f32) -> ParticleInstance {
    let color = [
        lerp(particle.start_color[0], particle.end_color[0], normalized),
        lerp(particle.start_color[1], particle.end_color[1], normalized),
        lerp(particle.start_color[2], particle.end_color[2], normalized),
        alpha_at(particle, normalized),
    ];
    ParticleInstance {
        texture: particle.texture.clone(),
        x: particle.x,
        y: particle.y,
        size: lerp(particle.start_size, particle.end_size, normalized),
        scale: 0.0,
        rotation: lerp(particle.start_spin, particle.end_spin, normalized),
        color,
        additive: particle.additive,
    }
}

fn alpha_at(particle: &LiveParticle, normalized: f32) -> f32 {
    if particle.alpha_points.is_empty() {
        return lerp(particle.start_color[3], particle.end_color[3], normalized);
    }
    // 중간점의 알파는 0~255 정수다(원본 `MiddlePointAlpha0`). 시작·끝 색은 0~1이므로
    // 여기서만 255로 나눈다(예전에는 90.017처럼 1을 넘는 값이 나왔다).
    let mut previous_time = 0.0;
    let mut previous_alpha = particle.start_color[3] * 255.0;
    for (time, alpha) in &particle.alpha_points {
        if normalized < time[1] {
            return lerp(
                previous_alpha,
                alpha[1],
                inverse_lerp(previous_time, time[1], normalized),
            ) / 255.0;
        }
        previous_time = time[1];
        previous_alpha = alpha[1];
    }
    lerp(
        previous_alpha,
        particle.end_color[3] * 255.0,
        inverse_lerp(previous_time, 1.0, normalized),
    ) / 255.0
}

fn inverse_lerp(from: f32, to: f32, value: f32) -> f32 {
    if (to - from).abs() <= f32::EPSILON {
        0.0
    } else {
        ((value - from) / (to - from)).clamp(0.0, 1.0)
    }
}

fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount.clamp(0.0, 1.0)
}

/// 캔버스 노드의 그림 위치 — `_outlink`/`_inlink`(없으면 같은 이미지 안 `fallback` 경로).
///
/// 링크가 없는 인라인 캔버스는 그 캔버스 자신을 가리켜야 한다. 빈 경로(`Inlink("")`)를
/// 돌려주면 이미지 루트(디렉터리)를 열어 그림이 사라진다.
fn sprite_ref_at(node: &WzNode, fallback: &str) -> Option<SpriteRef> {
    if let Some(link) = text_of(node.find("_outlink")) {
        return Some(SpriteRef::Outlink(link));
    }
    if let Some(link) = text_of(node.find("_inlink")) {
        return Some(SpriteRef::Inlink(link));
    }
    matches!(node.value, wcr_wz::WzValue::Canvas(_)).then(|| SpriteRef::Inlink(fallback.to_owned()))
}

fn float_of(node: Option<&WzNode>) -> f32 {
    let Some(node) = node else {
        return 0.0;
    };
    match &node.value {
        wcr_wz::WzValue::Float(value) => *value,
        wcr_wz::WzValue::Double(value) => *value as f32,
        wcr_wz::WzValue::Int(value) => *value as f32,
        wcr_wz::WzValue::Short(value) => f32::from(*value),
        wcr_wz::WzValue::Long(value) => *value as f32,
        wcr_wz::WzValue::String(text) => text.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn vector4(node: Option<&WzNode>) -> [f32; 4] {
    let Some(node) = node else {
        return [0.0; 4];
    };
    let mut out = [0.0; 4];
    for (slot, name) in out.iter_mut().zip(["x", "y", "z", "w"]) {
        *slot = float_of(node.find(name));
    }
    out
}

fn flag_of(node: Option<&WzNode>) -> bool {
    match node.map(|node| &node.value) {
        Some(wcr_wz::WzValue::Bool(value)) => *value,
        Some(wcr_wz::WzValue::Int(value)) => *value != 0,
        Some(wcr_wz::WzValue::Short(value)) => *value != 0,
        _ => false,
    }
}

/// ARGB 정수 하나를 RGBA로.
fn color_of(node: Option<&WzNode>) -> [u8; 4] {
    let Some(node) = node else {
        return [0, 0, 0, 0];
    };
    let packed = match &node.value {
        wcr_wz::WzValue::UInt(value) => *value,
        wcr_wz::WzValue::Int(value) => *value as u32,
        wcr_wz::WzValue::Long(value) => *value as u32,
        _ => return [0, 0, 0, 0],
    };
    [
        ((packed >> 16) & 0xff) as u8,
        ((packed >> 8) & 0xff) as u8,
        (packed & 0xff) as u8,
        ((packed >> 24) & 0xff) as u8,
    ]
}

/// 원본 `ParticleParameter.Hash` — 사인 해시(결정적).
#[must_use]
pub fn hash(seed: f32) -> f32 {
    let value = (f64::from(seed) * 12.9898 + 78.233).sin() * 43758.5453;
    (value - value.floor()) as f32
}

#[cfg(test)]
mod tests {
    use wcr_wz::{WzNode, WzValue};

    use super::{ParticleDesc, ParticleSystem};

    fn legacy_node() -> WzNode {
        let mut root = WzNode::directory("test");
        root.push(WzNode::int("totalParticle", 20));
        root.push(WzNode::new("angle", WzValue::Float(90.0)));
        root.push(WzNode::new("angleVar", WzValue::Float(0.0)));
        root.push(WzNode::new("duration", WzValue::Float(-1.0)));
        root.push(WzNode::int("blendFuncSrc", 5));
        root.push(WzNode::int("blendFuncDst", 2));
        root.push(WzNode::new("startColor", WzValue::UInt(0xffff_ffff)));
        root.push(WzNode::new("endColor", WzValue::UInt(0x00ff_ffff)));
        root.push(WzNode::new("life", WzValue::Float(1.0)));
        root.push(WzNode::new("lifeVar", WzValue::Float(0.0)));
        root.push(WzNode::new("startSize", WzValue::Float(4.0)));
        root.push(WzNode::new("endSize", WzValue::Float(8.0)));
        let mut gravity = WzNode::directory("GRAVITY");
        gravity.push(WzNode::new("y", WzValue::Float(100.0)));
        gravity.push(WzNode::new("speed", WzValue::Float(10.0)));
        root.push(gravity);
        let mut texture = WzNode::directory("texture");
        texture.push(WzNode::string(
            "_outlink",
            "Map/Particle/_Canvas/x.img/a/texture",
        ));
        root.push(texture);
        root
    }

    #[test]
    fn legacy_particles_are_deterministic() {
        let desc = ParticleDesc::from_node(&legacy_node()).expect("desc");
        let mut left = ParticleSystem::new(desc.clone(), 7);
        let mut right = ParticleSystem::new(desc, 7);
        left.add_placement(100.0, 200.0, false);
        right.add_placement(100.0, 200.0, false);
        for _ in 0..30 {
            left.step(1.0 / 30.0);
            right.step(1.0 / 30.0);
        }
        let a = left.particles();
        let b = right.particles();
        assert!(!a.is_empty());
        assert_eq!(a, b);
        assert!(a[0].additive);
        assert!(a[0].x.is_finite() && a[0].y.is_finite());
    }

    #[test]
    fn legacy_duration_stops_emission() {
        let mut node = legacy_node();
        if let Some(duration) = node.find_mut("duration") {
            duration.value = WzValue::Float(0.2);
        }
        let desc = ParticleDesc::from_node(&node).expect("desc");
        let mut system = ParticleSystem::new(desc, 3);
        system.add_placement(0.0, 0.0, false);
        for _ in 0..120 {
            system.step(1.0 / 30.0);
        }
        // 수명 1초 뒤에는 모두 사라진다.
        assert_eq!(system.particle_count(), 0);
    }

    #[test]
    fn start_hidden_placement_does_not_emit() {
        let desc = ParticleDesc::from_node(&legacy_node()).expect("desc");
        let mut system = ParticleSystem::new(desc, 1);
        system.add_placement(0.0, 0.0, true);
        for _ in 0..30 {
            system.step(1.0 / 30.0);
        }
        assert_eq!(system.particle_count(), 0);
    }

    #[test]
    fn parameter_sample_modes() {
        let mut node = WzNode::directory("p");
        node.push(WzNode::int("element_count", 1));
        node.push(WzNode::int("variable_type", 1));
        let mut lower = WzNode::directory("fvalue0");
        lower.push(WzNode::new("x", WzValue::Float(2.0)));
        node.push(lower);
        let mut upper = WzNode::directory("fvalue1");
        upper.push(WzNode::new("x", WzValue::Float(4.0)));
        node.push(upper);
        let parameter = super::ParticleParameter::from_node(&node);
        let samples: Vec<f32> = (0..4)
            .map(|index| parameter.sample(0.0, index as f32 * 0.25)[0])
            .collect();
        assert!(samples.iter().all(|value| (2.0..=4.0).contains(value)));
        assert_ne!(samples[0], samples[2]);
    }

    #[test]
    fn hostile_emission_rate_does_not_hang() {
        // `totalParticle = i32::MAX`이면 누적값이 2^24를 넘어 `accum -= 1.0`이 무효가 된다.
        // 상한·개수 기반 루프로 바꾼 뒤에는 몇 스텝 만에 돌아와야 한다.
        let mut node = legacy_node();
        if let Some(total) = node.find_mut("totalParticle") {
            total.value = WzValue::Int(i32::MAX);
        }
        let desc = ParticleDesc::from_node(&node).expect("desc");
        let mut system = ParticleSystem::new(desc, 5);
        system.add_placement(0.0, 0.0, false);
        for _ in 0..10 {
            system.step(1.0 / 30.0);
        }
        assert!(system.particle_count() <= super::MAX_PARTICLES_PER_EMITTER);
    }

    #[test]
    fn nan_life_does_not_spawn() {
        let mut node = legacy_node();
        if let Some(life) = node.find_mut("life") {
            value_f32(life, f32::NAN);
        }
        let desc = ParticleDesc::from_node(&node).expect("desc");
        let mut system = ParticleSystem::new(desc, 5);
        system.add_placement(0.0, 0.0, false);
        for _ in 0..10 {
            system.step(1.0 / 30.0);
        }
        assert_eq!(system.particle_count(), 0);
    }

    fn value_f32(node: &mut WzNode, value: f32) {
        node.value = WzValue::Float(value);
    }

    #[test]
    fn canvas_without_link_is_inlink() {
        let desc = ParticleDesc::from_node(&legacy_node()).expect("desc");
        let ParticleDesc::Legacy(desc) = desc else {
            panic!("legacy");
        };
        assert!(desc.texture.is_some());
    }
}
