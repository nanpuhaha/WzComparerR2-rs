# 물·빛 셰이더 파라미터 (MAP-05)

원본 `WzComparerR2.MapRender`은 `Effects/Resources/Native`의 **프리컴파일 DXBC 23종**을 쓴다.
소스가 없으므로 이 저장소는 `Effects/ShaderMaterials.cs`의 바인딩을 정본으로 삼아 **이름·형·
의미**를 옮기고, `wcr-render::shader`에 표(코드)·WGSL 원문·CPU 폴백을 둔다. 이 문서는 그 표를
사람이 읽는 형태로 옮긴 것이고, 코드와 어긋나면 코드(`cargo test -p wcr-render shader::`)가 정본이다.

## 1. 셰이더 23종

`default, alpha, alphaMap, alphaMaps, blurRadial, blurX, blurY, colorModulate, glitch, grayScale,
grayTintWorldMask, lens, light, overlayBlend, pointLight, refract, rope, textureMask,
textureBinaryMask, vs_position_color_texture, waterBack, waterFront, wave`

이 중 슬라이스 4에서 의미를 옮긴 것은 **`light`·`waterBack`·`waterFront`** 세 가지다. 나머지는
이름만 등록하고(후속 슬라이스에서 채운다) 표가 비어 있다.

## 2. `light` (`LightPixelShaderMaterial`)

| 이름 | 형 | 의미 | 원본이 넘기는 값 |
|---|---|---|---|
| `z` | float | 그리는 z | 프레임 z |
| `src_tex` | texture | 그림 | 오브젝트/배경 캔버스 |
| `player_pos` | float2 | 플레이어(마우스) 월드 좌표 | `Camera.CameraToWorld(MousePosition)` |
| `light_inner_radius` | float | 안쪽 반경 | `50` |
| `light_outer_radius` | float | 바깥 반경 | `200` |
| `player_light_color` | float4 | 플레이어 빛 색 | `White` |
| `top_color` | float4 | 위쪽 색 | `White` |
| `bottom_color` | float4 | 아래쪽 색 | `(0.2, 0.2, 0.2, 1)` |
| `min_y` | float | 빛 시작 y | `4500` |
| `max_y` | float | 빛 끝 y | `19500` |

CPU 폴백은 맵의 `light`(조명)를 쓴다 — 플레이어 빛은 없다(입력이 필요하다). `MapLight`의
`back_color`로 라이트맵을 채우고, `Light2D`(type·x·y·color·inner/outer radius·inner/outer angle·
direction_angle)를 원본 `LightRenderer.DrawSpotLight`의 원형/부채꼴 규칙으로 더한 뒤 화면에
**곱한다**(`ApplyLightMap`과 같은 `BlendStateMultiplyRGB`). `light=1` 오브젝트 그림은
`DrawTextureLight`처럼 가산으로 라이트맵에 더한다.

## 3. `waterBack` (`WaterBackPixelShaderMaterial`)

| 이름 | 형 | 의미 |
|---|---|---|
| `min_y` | float | 물이 시작하는 월드 y |
| `max_y` | float | 물이 끝나는 월드 y |
| `color0..color9` | float3 | 깊이 10단 색 |
| `level0..level9` | float | 색 경계(0~1) |

CPU 폴백은 `WaterSettings::color_at(depth)`가 10단을 선형 보간해 띠를 만든다.

## 4. `waterFront` (`WaterFrontPixelShaderMaterial`)

| 이름 | 형 | 의미 | 원본이 넘기는 값 |
|---|---|---|---|
| `vp` / `vp_inv` | matrix | 뷰·투영과 역행렬 | 카메라 |
| `resolution_time` | float4 | 화면 폭·높이·시각 | 뷰포트/시계 |
| `value` | float2 | 물결 값 | 셰이더 상수 |
| `cgrad` | float2 | 물결 기울기 | 셰이더 상수 |
| `octave` | float2 | 노이즈 옥타브 | 셰이더 상수 |
| `strength` | float | 굴절 강도 | 셰이더 상수 |
| `edge` | float | 가장자리 | 셰이더 상수 |
| `godray_min_y` / `godray_max_y` | float | 갓레이 구간 | 셰이더 상수 |
| `godray_move` | float | 갓레이 흐름 | 셰이더 상수 |
| `godray_bright` | float | 갓레이 밝기 | `0.6` |
| `godray_color` | float3 | 갓레이 색 | 셰이더 상수 |
| `godray_uv_rot` / `godray_uv_scale` | float/float2 | 갓레이 UV | 셰이더 상수 |
| `aberration` | float | 색수차 | `0.02` |
| `dist_strength` | float | 왜곡 강도 | 셰이더 상수 |
| `diffuse` | float3 | 확산 색 | 셰이더 상수 |
| `screen_min_y` / `screen_max_y` | float | 화면 물빛 구간 | 셰이더 상수 |
| `screen_color` | float3 | 화면 물빛 색 | 셰이더 상수 |
| `noise_tex` / `godray_noise_tex` | texture | 노이즈 | 셰이더 상수 |
| `bg_tex` | texture | 배경 캡처(굴절 원본) | 프레임 캡처 |
| `player_pos` | float2 | 플레이어 좌표 | 마우스 |
| `distance_factor1` / `distance_factor2` | float | 거리 감쇠 | `1` / 셰이더 상수 |
| `min_y` / `max_y` | float | 물 구간 | `4500` / `19500` |
| `dist_center_pos` | float2 | 왜곡 중심 | 플레이어 |

CPU 폴백 `WaterSettings::pixel`은 깊이 색 + 위에서 내려오는 결정적 갓레이(시간·화면 y의 사인)를
알파로 얹는다. 굴절/색수차는 넣지 않는다(배경 캡처가 필요한데 CPU 경로는 장면을 이미 그린 뒤다).

## 5. 검증

* `cargo test -p wcr-render --no-default-features shader::` — 23종 목록·파라미터 이름·부채꼴 감쇠·
  물 10단 보간·라이트맵 설정 변환.
* `cargo test -p wcr-app --test maprender_slice4 lightmap_and_water_change_the_frame_deterministically`
  — 라이트맵이 픽셀을 바꾸고, 같은 입력이면 같은 픽셀이 나온다.
* `cargo test -p wcr-app --test maprender_slice4 golden_slice4_map_report` — 프레임 FNV-1a.
