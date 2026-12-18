//! 물·빛 셰이더 모델 (MAP-05).
//!
//! 원본은 프리컴파일 DXBC 23종(`Effects/Resources/Native`)을 쓴다. 소스가 없으므로 여기서는
//! **의미와 파라미터**를 재현한다(`Effects/ShaderMaterials.cs`가 정본).
//!
//! * [`shader_params`] — 셰이더별 파라미터 이름·형·기본값 표(문서·검증용).
//! * [`wgsl`] — 같은 파라미터로 쓸 WGSL 조각(빛 감쇠, 물 그라데이션, 갓레이).
//! * [`LightSettings`] — 맵의 `MapLight`를 CPU 라이트맵에 쓰는 값으로 바꾼다.
//! * [`WaterSettings`] — `waterBack`/`waterFront`의 기본값(원본이 `FrmMapRender2.SceneRendering.cs`에서
//!   넘기는 값)과 CPU 오버레이 계산.
//!
//! CPU 경로는 결정적이다(같은 입력 → 같은 픽셀). GPU 경로(wgpu 배치)는 아직 없다 — 이 크레이트는
//! `--no-default-features`에서도 빌드되어야 하므로, 모델·CPU 폴백만 두고 픽셀 셰이더는 WGSL 문자열로
//! 남긴다.

use wcr_core::map::{Light2D, MapLight};

/// 원본 `Effects/Resources/Native`의 셰이더 23종(이름 그대로).
pub const NATIVE_SHADERS: [&str; 23] = [
    "default",
    "alpha",
    "alphaMap",
    "alphaMaps",
    "blurRadial",
    "blurX",
    "blurY",
    "colorModulate",
    "glitch",
    "grayScale",
    "grayTintWorldMask",
    "lens",
    "light",
    "overlayBlend",
    "pointLight",
    "refract",
    "rope",
    "textureMask",
    "textureBinaryMask",
    "vs_position_color_texture",
    "waterBack",
    "waterFront",
    "wave",
];

/// 파라미터 값 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamType {
    /// 스칼라.
    Float,
    /// 2성분.
    Float2,
    /// 3성분.
    Float3,
    /// 4성분.
    Float4,
    /// 행렬.
    Matrix,
    /// 텍스처.
    Texture,
}

/// 셰이더 파라미터 하나.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShaderParam {
    /// 이름(HLSL 정본).
    pub name: &'static str,
    /// 형.
    pub kind: ParamType,
    /// 설명(원본의 쓰임).
    pub meaning: &'static str,
}

/// 셰이더 하나의 파라미터 표. 아직 의미를 옮기지 않은 셰이더는 빈 표다.
#[must_use]
pub fn shader_params(shader: &str) -> &'static [ShaderParam] {
    match shader {
        "light" => LIGHT_PARAMS,
        "waterBack" => WATER_BACK_PARAMS,
        "waterFront" => WATER_FRONT_PARAMS,
        _ => &[],
    }
}

/// `LightPixelShaderMaterial` 파라미터(원본 `ShaderMaterials.cs`).
pub const LIGHT_PARAMS: &[ShaderParam] = &[
    ShaderParam {
        name: "z",
        kind: ParamType::Float,
        meaning: "그리는 z(깊이)",
    },
    ShaderParam {
        name: "src_tex",
        kind: ParamType::Texture,
        meaning: "원본 그림(텍스처 첨부)",
    },
    ShaderParam {
        name: "player_pos",
        kind: ParamType::Float2,
        meaning: "플레이어(마우스) 월드 좌표",
    },
    ShaderParam {
        name: "light_inner_radius",
        kind: ParamType::Float,
        meaning: "플레이어 빛 안쪽 반경(50)",
    },
    ShaderParam {
        name: "light_outer_radius",
        kind: ParamType::Float,
        meaning: "플레이어 빛 바깥 반경(200)",
    },
    ShaderParam {
        name: "player_light_color",
        kind: ParamType::Float4,
        meaning: "플레이어 빛 색",
    },
    ShaderParam {
        name: "top_color",
        kind: ParamType::Float4,
        meaning: "위쪽 색",
    },
    ShaderParam {
        name: "bottom_color",
        kind: ParamType::Float4,
        meaning: "아래쪽 색(0.2,0.2,0.2,1)",
    },
    ShaderParam {
        name: "min_y",
        kind: ParamType::Float,
        meaning: "빛이 시작하는 y(4500)",
    },
    ShaderParam {
        name: "max_y",
        kind: ParamType::Float,
        meaning: "빛이 끝나는 y(19500)",
    },
];

/// `WaterBackPixelShaderMaterial` 파라미터 — 색/레벨 10단.
pub const WATER_BACK_PARAMS: &[ShaderParam] = &[
    ShaderParam {
        name: "min_y",
        kind: ParamType::Float,
        meaning: "물이 시작하는 y",
    },
    ShaderParam {
        name: "max_y",
        kind: ParamType::Float,
        meaning: "물이 끝나는 y",
    },
    ShaderParam {
        name: "color0..color9",
        kind: ParamType::Float3,
        meaning: "깊이 단계별 색",
    },
    ShaderParam {
        name: "level0..level9",
        kind: ParamType::Float,
        meaning: "색이 바뀌는 y 비율(0~1)",
    },
];
/// `WaterFrontPixelShaderMaterial` 파라미터.
pub const WATER_FRONT_PARAMS: &[ShaderParam] = &[
    ShaderParam {
        name: "vp",
        kind: ParamType::Matrix,
        meaning: "뷰·투영 행렬",
    },
    ShaderParam {
        name: "vp_inv",
        kind: ParamType::Matrix,
        meaning: "역행렬(화면 → 월드)",
    },
    ShaderParam {
        name: "resolution_time",
        kind: ParamType::Float4,
        meaning: "화면 폭·높이·시각·?",
    },
    ShaderParam {
        name: "value",
        kind: ParamType::Float2,
        meaning: "물결 값(파라미터)",
    },
    ShaderParam {
        name: "cgrad",
        kind: ParamType::Float2,
        meaning: "물결 기울기",
    },
    ShaderParam {
        name: "octave",
        kind: ParamType::Float2,
        meaning: "노이즈 옥타브",
    },
    ShaderParam {
        name: "strength",
        kind: ParamType::Float,
        meaning: "굴절 강도",
    },
    ShaderParam {
        name: "edge",
        kind: ParamType::Float,
        meaning: "가장자리",
    },
    ShaderParam {
        name: "godray_min_y",
        kind: ParamType::Float,
        meaning: "갓레이 시작 y",
    },
    ShaderParam {
        name: "godray_max_y",
        kind: ParamType::Float,
        meaning: "갓레이 끝 y",
    },
    ShaderParam {
        name: "godray_move",
        kind: ParamType::Float,
        meaning: "갓레이 흐름",
    },
    ShaderParam {
        name: "godray_bright",
        kind: ParamType::Float,
        meaning: "갓레이 밝기(0.6)",
    },
    ShaderParam {
        name: "godray_color",
        kind: ParamType::Float3,
        meaning: "갓레이 색",
    },
    ShaderParam {
        name: "godray_uv_rot",
        kind: ParamType::Float,
        meaning: "갓레이 UV 회전",
    },
    ShaderParam {
        name: "godray_uv_scale",
        kind: ParamType::Float2,
        meaning: "갓레이 UV 배율",
    },
    ShaderParam {
        name: "aberration",
        kind: ParamType::Float,
        meaning: "색수차(0.02)",
    },
    ShaderParam {
        name: "dist_strength",
        kind: ParamType::Float,
        meaning: "왜곡 강도",
    },
    ShaderParam {
        name: "diffuse",
        kind: ParamType::Float3,
        meaning: "확산 색",
    },
    ShaderParam {
        name: "screen_min_y",
        kind: ParamType::Float,
        meaning: "화면 물빛 시작 y",
    },
    ShaderParam {
        name: "screen_max_y",
        kind: ParamType::Float,
        meaning: "화면 물빛 끝 y",
    },
    ShaderParam {
        name: "screen_color",
        kind: ParamType::Float3,
        meaning: "화면 물빛 색",
    },
    ShaderParam {
        name: "noise_tex",
        kind: ParamType::Texture,
        meaning: "노이즈 텍스처",
    },
    ShaderParam {
        name: "godray_noise_tex",
        kind: ParamType::Texture,
        meaning: "갓레이 노이즈",
    },
    ShaderParam {
        name: "bg_tex",
        kind: ParamType::Texture,
        meaning: "배경 캡처(굴절 원본)",
    },
    ShaderParam {
        name: "player_pos",
        kind: ParamType::Float2,
        meaning: "플레이어 좌표",
    },
    ShaderParam {
        name: "distance_factor1",
        kind: ParamType::Float,
        meaning: "거리 감쇠 1(1)",
    },
    ShaderParam {
        name: "min_y",
        kind: ParamType::Float,
        meaning: "물 시작 y(4500)",
    },
    ShaderParam {
        name: "max_y",
        kind: ParamType::Float,
        meaning: "물 끝 y(19500)",
    },
    ShaderParam {
        name: "dist_center_pos",
        kind: ParamType::Float2,
        meaning: "왜곡 중심",
    },
    ShaderParam {
        name: "distance_factor2",
        kind: ParamType::Float,
        meaning: "거리 감쇠 2",
    },
];

/// 셰이더 하나의 WGSL 조각. 의미를 옮긴 셰이더만 돌려준다.
///
/// 이 문자열은 아직 렌더 파이프라인에 연결되어 있지 않다(CPU 폴백이 정본). 파라미터 이름은
/// [`shader_params`]와 같다.
#[must_use]
pub fn wgsl(shader: &str) -> Option<&'static str> {
    match shader {
        "light" => Some(LIGHT_WGSL),
        "waterBack" => Some(WATER_BACK_WGSL),
        "waterFront" => Some(WATER_FRONT_WGSL),
        _ => None,
    }
}

/// `light` — 플레이어 빛 원형 감쇠 + 위/아래 색.
const LIGHT_WGSL: &str = r"
struct LightParams {
    player_pos: vec2<f32>,
    light_inner_radius: f32,
    light_outer_radius: f32,
    player_light_color: vec4<f32>,
    top_color: vec4<f32>,
    bottom_color: vec4<f32>,
    min_y: f32,
    max_y: f32,
};
@group(0) @binding(0) var<uniform> light: LightParams;
@fragment
fn fs_light(@location(0) uv: vec2<f32>, @location(1) world: vec2<f32>) -> @location(0) vec4<f32> {
    let distance = length(world - light.player_pos);
    let falloff = 1.0 - clamp((distance - light.light_inner_radius)
        / max(light.light_outer_radius - light.light_inner_radius, 0.001), 0.0, 1.0);
    let height = clamp((world.y - light.min_y) / max(light.max_y - light.min_y, 0.001), 0.0, 1.0);
    // y는 아래로 증가하므로 `min_y`가 위다 — height 0이 위쪽 색이어야 한다.
    let base = mix(light.top_color, light.bottom_color, height);
    // 플레이어 빛은 어둠을 더하는 것이 아니라 밝힌다.
    let lit = base.rgb + light.player_light_color.rgb * (light.player_light_color.a * falloff);
    return vec4<f32>(lit, base.a);
}
";

/// `waterBack` — 깊이 띠 그라데이션.
///
/// WGSL의 uniform 배열 원소는 16바이트 스트라이드를 갖는다. `array<vec3<f32>, 10>`은
/// vec3 정렬(16) 위반이고 `array<f32, 10>`도 스트라이드 위반이라 검증에서 거부된다.
/// 색은 `vec4`(rgb + 여유), 레벨은 3개의 `vec4`(10개 중 2칸 여유)로 패킹한다.
const WATER_BACK_WGSL: &str = r"
struct WaterBackParams {
    min_y: f32,
    max_y: f32,
    _pad0: f32,
    _pad1: f32,
    color: array<vec4<f32>, 10>,
    level: array<vec4<f32>, 3>,
};
@group(0) @binding(0) var<uniform> water: WaterBackParams;
fn water_level(index: u32) -> f32 {
    return water.level[index / 4u][index % 4u];
}
fn water_color(t: f32) -> vec3<f32> {
    var color = water.color[0].rgb;
    for (var i = 1u; i < 10u; i = i + 1u) {
        if (t >= water_level(i - 1u)) {
            let span = max(water_level(i) - water_level(i - 1u), 0.0001);
            color = mix(water.color[i - 1u].rgb, water.color[i].rgb, clamp((t - water_level(i - 1u)) / span, 0.0, 1.0));
        }
    }
    return color;
}
@fragment
fn fs_water_back(@location(0) world: vec2<f32>) -> @location(0) vec4<f32> {
    let t = clamp((world.y - water.min_y) / max(water.max_y - water.min_y, 0.001), 0.0, 1.0);
    return vec4<f32>(water_color(t), 1.0);
}
";

/// `waterFront` — 굴절 + 갓레이(노이즈 텍스처 두 장).
const WATER_FRONT_WGSL: &str = r"
struct WaterFrontParams {
    resolution_time: vec4<f32>,
    godray_min_y: f32,
    godray_max_y: f32,
    godray_move: f32,
    godray_bright: f32,
    godray_color: vec3<f32>,
    godray_uv_scale: vec2<f32>,
    aberration: f32,
    dist_strength: f32,
    diffuse: vec3<f32>,
    screen_min_y: f32,
    screen_max_y: f32,
    screen_color: vec3<f32>,
    strength: f32,
    edge: f32,
};
@group(0) @binding(0) var<uniform> water: WaterFrontParams;
@group(0) @binding(1) var noise_tex: texture_2d<f32>;
@group(0) @binding(2) var noise_sampler: sampler;
@fragment
fn fs_water_front(@location(0) uv: vec2<f32>, @location(1) world: vec2<f32>) -> @location(0) vec4<f32> {
    let resolution = water.resolution_time.xy;
    let time = water.resolution_time.z;
    let noise = textureSample(noise_tex, noise_sampler, (uv * resolution + vec2<f32>(time * 7.0, 0.0)) * water.godray_uv_scale).r;
    let depth = clamp((world.y - water.godray_min_y) / max(water.godray_max_y - water.godray_min_y, 0.001), 0.0, 1.0);
    let ray = pow(1.0 - depth, 2.0) * (0.5 + 0.5 * noise) * water.godray_bright;
    let screen = clamp((world.y - water.screen_min_y) / max(water.screen_max_y - water.screen_min_y, 0.001), 0.0, 1.0);
    let color = water.diffuse + water.godray_color * ray + water.screen_color * screen;
    return vec4<f32>(color, water.strength * screen);
}
";

/// 맵 조명을 CPU 라이트맵에 쓰는 값.
#[derive(Debug, Clone, PartialEq)]
pub struct LightSettings {
    /// `back_color` — 라이트맵을 채우는 색(원본 `GraphicsDevice.Clear`).
    pub back_color: [f32; 4],
    /// `ambient_color`.
    pub ambient: [f32; 4],
    /// `directional_light_color`.
    pub directional: [f32; 4],
    /// `luminance_limit`.
    pub luminance_limit: f32,
    /// 조명들.
    pub lights: Vec<SpotLight>,
}

/// 스포트 라이트 하나(원본 `Light2D`).
#[derive(Debug, Clone, PartialEq)]
pub struct SpotLight {
    /// 월드 x.
    pub x: f32,
    /// 월드 y.
    pub y: f32,
    /// 색(RGBA, 0~1).
    pub color: [f32; 4],
    /// 안쪽 반경.
    pub inner_radius: f32,
    /// 바깥 반경.
    pub outer_radius: f32,
    /// 안쪽 각(도, 0이면 원).
    pub inner_angle: f32,
    /// 바깥 각(도).
    pub outer_angle: f32,
    /// 방향(도).
    pub direction_angle: f32,
}

impl LightSettings {
    /// 맵 조명에서 만든다. 조명이 없으면 `None`.
    #[must_use]
    pub fn from_map(light: &MapLight) -> Option<Self> {
        let back = light
            .back_color
            .map_or([0.0, 0.0, 0.0, 1.0], |color| rgba(&color));
        Some(Self {
            back_color: back,
            ambient: light
                .ambient_color
                .map_or([1.0, 1.0, 1.0, 1.0], |color| rgba(&color)),
            directional: light
                .directional_light_color
                .map_or([1.0, 1.0, 1.0, 1.0], |color| rgba(&color)),
            luminance_limit: light.luminance_limit,
            lights: light.lights.iter().map(spot_from).collect(),
        })
    }

    /// 라이트맵이 실제로 어두워지는가(검은 back_color면 곱셈에서 화면이 꺼진다).
    #[must_use]
    pub fn darkens(&self) -> bool {
        self.back_color[0] < 0.999 || self.back_color[1] < 0.999 || self.back_color[2] < 0.999
    }
}

fn spot_from(light: &Light2D) -> SpotLight {
    SpotLight {
        x: light.x as f32,
        y: light.y as f32,
        color: light.color.map_or([1.0; 4], |color| rgba(&color)),
        inner_radius: light.inner_radius.max(0.0),
        outer_radius: light.outer_radius.max(light.inner_radius.max(0.0)),
        inner_angle: light.inner_angle,
        outer_angle: light.outer_angle,
        direction_angle: light.direction_angle,
    }
}

fn rgba(color: &wcr_core::Color) -> [f32; 4] {
    [
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    ]
}

/// 물 오버레이 설정 — `waterBack`/`waterFront`의 기본값(원본 `SceneRendering.cs`가 넘기는 값).
#[derive(Debug, Clone, PartialEq)]
pub struct WaterSettings {
    /// 물 시작 y(월드).
    pub min_y: f32,
    /// 물 끝 y.
    pub max_y: f32,
    /// 깊이 단계 색(10개).
    pub colors: [[f32; 3]; 10],
    /// 깊이 단계 위치(0~1, 10개).
    pub levels: [f32; 10],
    /// 갓레이 밝기.
    pub godray_bright: f32,
    /// 갓레이 색.
    pub godray_color: [f32; 3],
    /// 확산 색.
    pub diffuse: [f32; 3],
    /// 화면 물빛 색.
    pub screen_color: [f32; 3],
    /// 굴절 강도.
    pub strength: f32,
}

impl Default for WaterSettings {
    fn default() -> Self {
        Self {
            min_y: 4500.0,
            max_y: 19500.0,
            colors: [
                [0.10, 0.35, 0.60],
                [0.12, 0.40, 0.68],
                [0.15, 0.46, 0.74],
                [0.18, 0.52, 0.80],
                [0.22, 0.58, 0.85],
                [0.26, 0.64, 0.90],
                [0.30, 0.70, 0.94],
                [0.35, 0.76, 0.97],
                [0.41, 0.82, 1.00],
                [0.48, 0.88, 1.00],
            ],
            levels: [0.0, 0.11, 0.22, 0.33, 0.44, 0.55, 0.66, 0.77, 0.88, 1.0],
            godray_bright: 0.6,
            godray_color: [0.55, 0.80, 1.0],
            diffuse: [0.10, 0.30, 0.45],
            screen_color: [0.0, 0.10, 0.20],
            strength: 0.55,
        }
    }
}

impl WaterSettings {
    /// 깊이(0~1)의 색 — `waterBack`의 10단 보간.
    #[must_use]
    pub fn color_at(&self, depth: f32) -> [f32; 3] {
        let depth = depth.clamp(0.0, 1.0);
        let mut color = self.colors[0];
        for index in 1..10 {
            if depth >= self.levels[index - 1] {
                let span = (self.levels[index] - self.levels[index - 1]).max(0.0001);
                let amount = ((depth - self.levels[index - 1]) / span).clamp(0.0, 1.0);
                let from = &self.colors[index - 1];
                let to = &self.colors[index];
                for ((slot, &lo), &hi) in color.iter_mut().zip(from).zip(to) {
                    *slot = lo + (hi - lo) * amount;
                }
            }
        }
        color
    }

    /// 화면 y에서의 물빛 색·알파(CPU 폴백).
    #[must_use]
    pub fn pixel(&self, world_y: f32, time_ms: u32, screen_y: f32, screen_height: f32) -> [f32; 4] {
        let depth = ((world_y - self.min_y) / (self.max_y - self.min_y).max(0.001)).clamp(0.0, 1.0);
        let base = self.color_at(depth);
        // 갓레이: 위쪽에서 내려오는 줄기. 결정적(시간·x의 사인)이라 골든에 쓸 수 있다.
        let time = time_ms as f32 / 1000.0;
        let shift = (screen_y / screen_height.max(1.0)).clamp(0.0, 1.0);
        let ray = (1.0 - shift).powi(2)
            * (0.5 + 0.5 * ((time * 1.7 + screen_y * 0.03).sin() * 0.5 + 0.5));
        let alpha = self.strength * depth;
        [
            base[0] + self.godray_color[0] * ray * self.godray_bright,
            base[1] + self.godray_color[1] * ray * self.godray_bright,
            base[2] + self.godray_color[2] * ray * self.godray_bright,
            alpha,
        ]
    }
}

/// 스포트 라이트의 감쇠(원본 `LightRenderer.DrawSpotLight`의 원형·각도 규칙).
///
/// 월드 점이 빛 안에 있으면 0~1 감쇠를 돌려준다. 원형 광원(`inner_angle == outer_angle`)은
/// 반경만 본다. 각도가 있으면 `direction_angle` 기준 부채꼴이고, 안쪽 각이 바깥보다 작으면
/// 360을 더해 감싸는 부채꼴로 만든다(원본과 같다).
#[must_use]
pub fn spot_falloff(light: &SpotLight, x: f32, y: f32) -> f32 {
    // NaN/무한 입력은 빛 없음으로 처리한다(예전에는 `minNum`을 거쳐 최대 밝기로 튀었다).
    if !(x.is_finite()
        && y.is_finite()
        && light.x.is_finite()
        && light.y.is_finite()
        && light.inner_radius.is_finite()
        && light.outer_radius.is_finite()
        && light.inner_angle.is_finite()
        && light.outer_angle.is_finite()
        && light.direction_angle.is_finite())
    {
        return 0.0;
    }
    let dx = x - light.x;
    let dy = y - light.y;
    let distance = (dx * dx + dy * dy).sqrt();
    if distance > light.outer_radius {
        return 0.0;
    }
    // 안쪽 반경이 0이면 중심부터 바깥까지 부드럽게 준이어야 한다.
    let inner_radius = light.inner_radius.max(0.0);
    let radial = if distance <= inner_radius {
        1.0
    } else {
        1.0 - (distance - inner_radius) / (light.outer_radius - inner_radius).max(0.001)
    };
    let is_circle = (light.inner_angle - light.outer_angle).abs() < f32::EPSILON;
    if is_circle {
        return radial.clamp(0.0, 1.0);
    }
    let mut inner = light.inner_angle;
    if inner <= light.outer_angle {
        inner += 360.0;
    }
    // 각도: 위=0, 오른=90, 아래=180, 왼=-90.
    let mut angle = dx.atan2(-dy).to_degrees() - light.direction_angle;
    angle = angle.rem_euclid(360.0);
    let start = light.outer_angle.rem_euclid(360.0);
    // 360° 부채(inner - outer == 360)는 `rem_euclid`가 0이 되어 전부 꾼다.
    let raw_span = inner - light.outer_angle;
    let span = if raw_span >= 360.0 {
        360.0
    } else {
        raw_span.rem_euclid(360.0)
    };
    let relative = (angle - start).rem_euclid(360.0);
    if span <= 0.0 || relative > span {
        return 0.0;
    }
    radial.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::{
        LightSettings, NATIVE_SHADERS, SpotLight, WaterSettings, shader_params, spot_falloff, wgsl,
    };
    use wcr_core::map::MapLight;

    #[test]
    fn native_shader_list_has_23_and_light_parameters() {
        assert_eq!(NATIVE_SHADERS.len(), 23);
        assert!(NATIVE_SHADERS.contains(&"waterFront"));
        assert!(
            shader_params("light")
                .iter()
                .any(|param| param.name == "player_pos")
        );
        assert!(wgsl("waterBack").is_some_and(|source| source.contains("water_color")));
        assert!(shader_params("default").is_empty());
    }

    #[test]
    fn spot_falloff_is_radial_and_conic() {
        let light = SpotLight {
            x: 0.0,
            y: 0.0,
            color: [1.0; 4],
            inner_radius: 50.0,
            outer_radius: 200.0,
            inner_angle: 30.0,
            outer_angle: 0.0,
            direction_angle: 0.0,
        };
        assert!((spot_falloff(&light, 0.0, -10.0) - 1.0).abs() < 1e-6);
        assert_eq!(spot_falloff(&light, 0.0, 210.0), 0.0);
        // 위쪽(0도)은 부채꼴 안, 오른쪽(90도)은 밖.
        assert!(spot_falloff(&light, 0.0, -100.0) > 0.5);
        assert_eq!(spot_falloff(&light, 100.0, 0.0), 0.0);
    }

    #[test]
    fn light_settings_convert_map_light() {
        let light = MapLight {
            back_color: Some(wcr_core::Color {
                r: 10,
                g: 20,
                b: 30,
                a: 255,
            }),
            ..MapLight::default()
        };
        let settings = LightSettings::from_map(&light).expect("light");
        assert!(settings.darkens());
        assert!((settings.back_color[0] - 10.0 / 255.0).abs() < 1e-6);
        assert!(
            LightSettings::from_map(&MapLight {
                back_color: Some(wcr_core::Color {
                    r: 255,
                    g: 255,
                    b: 255,
                    a: 255
                }),
                ..MapLight::default()
            })
            .is_some_and(|settings| !settings.darkens())
        );
    }

    #[test]
    fn water_color_interpolates_levels() {
        let water = WaterSettings::default();
        let top = water.color_at(0.0);
        assert!((top[0] - 0.10).abs() < 1e-6);
        let middle = water.color_at(0.5);
        assert!(middle[0] > top[0]);
        let pixel = water.pixel(12000.0, 1000, 100.0, 600.0);
        assert!(pixel[3] > 0.0 && pixel[3] <= 1.0);
    }
}
