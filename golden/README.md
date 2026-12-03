# golden/ — 골든 산출물

`cargo xtask verify-golden`이 보는 디렉터리입니다.

## 무엇을 넣나

`docs/feature-map.md` §9의 정합 등급에 따라, **원본 C#으로 만든 산출물**을 넣습니다.

| 파일 | 정합 등급 | 만드는 법(원본) |
|---|---|---|
| `wz/*.xml` | L1 (노드/값 완전 일치) | `MainForm` DumpAsXml |
| `tooltip/*.png` | L2/L3 (픽셀) | 툴팁 저장 메뉴 |
| `map/*.png` | L3 | 맵 스크린샷 |
| `report/*.html` | L1 (구조) | EasyComparer |

## 쓰는 법

```bash
# 1) 원본 산출물을 이 디렉터리에 놓는다(자산 자체는 커밋 금지 — 산출물만, 그것도 라이선스 확인 후)
# 2) 체크섬 기록
cargo xtask verify-golden --update

# 3) 이후 gate에서 자동 비교
cargo xtask gate
```

## WZ-01 합성 픽스처 (`wz/`)

게임 자산 대신 **테스트가 만든 합성 PKG1 바이너리**를 씁니다(저작권 문제 없음).

| 파일 | 내용 |
|---|---|
| `wz/pkg1_synthetic.bin` | 디렉터리 4단계·ASCII/UTF-16 이름·문자열 풀(0x02) 이미지·KMS 키 |
| `wz/pkg1_synthetic.tree.txt` | 파서가 만든 결정적 트리 덤프(기대값) |
| `wz/base_synthetic.bin` + `wz/map2_synthetic.bin` | `base.wz` + `Map2.wz` 병합 기준선 |
| `wz/base_merged.tree.txt` | 병합 후 덤프 |

## WZ-05 합성 `.img` 픽스처 (`img/`)

| 파일 | 내용 |
|---|---|
| `img/synthetic.bin` | 태그 8종·값 타입 10종·문자열 풀 참조·Canvas(저장 블록 zlib)·Sound(PCM)을 담은 합성 `.img` |
| `img/synthetic.tree.txt` | 파서가 만든 결정적 덤프(캔버스 해제 바이트 수·사운드 판정 포함) |

## WZ-04 합성 PKG2 KMST1208 픽스처 (`wz/`)

게임 자산 대신 **테스트가 만든 합성 PKG2 바이너리**를 씁니다. 디렉터리 암호화(엔트리 수·노드 타입·
이름·길이/체크섬)와 오프셋 역순 짝맞춤을 원본 알고리즘의 역으로 계산해 넣습니다.

| 파일 | 내용 |
|---|---|
| `wz/pkg2_kmst1208_synthetic.bin` | 383바이트 난수 헤더(`hash1` 고정·`hash2` 계산)·중첩 디렉터리·UTF-16 이름·이미지 4개 |
| `wz/pkg2_kmst1208_synthetic.tree.txt` | 파서가 만든 결정적 트리 덤프(복호된 이름·오프셋·체크섬) |
| `wz/pkg2_split_entry.bin` + `wz/pkg2_split_part.bin` | 분할 세트(엔트리 이미지 0 + `_000` 조각 이미지 2), `.ini`는 `LastWzIndex|0` |
| `wz/pkg2_split_merged.tree.txt` | 병합 후 덤프(조각 이미지의 `file_index`가 1) |

## WZ-07 합성 캔버스 디코드 리포트 (`texture/`)

실제 게임 자산 대신 **코드로 만든 결정적 픽셀 바이트**(`crates/wcr-wz/src/fixture_tex.rs`)를
포맷별로 디코드한 리포트입니다.

| 파일 | 내용 |
|---|---|
| `texture/decoded_report.txt` | 캔버스 14종(ARGB4444/8888/1555, RGB565, RGB565+scale16, DXT1/3/5, BC7 모드 0~7, RGBA1010102, R16, A8, RGBA32Float, 2페이지)의 디코드 치수·RGBA8 FNV-1a64·첫/끝 픽셀 |

원본 C#과의 픽셀 일치는 이 골든이 아니라 실데이터 검증이 담당합니다
(`WCR_REAL_WZ_DIR=... cargo test -p wcr-wz --test real_wz`): 실제 캔버스 전량 디코드(오류 0건)와
외부 디코더 대조(BC7·DXT)는 `docs/adr/0004-wz07-texture-decode.md`에 적었습니다.

`.bin` 확장자를 쓰는 이유는 `.gitignore`의 `*.wz`(게임 자산 금지) 규칙과 충돌하지 않게 하기 위해서입니다.
다시 만들 때는 `WCR_UPDATE_GOLDEN=1 cargo test -p wcr-wz regenerate_golden` 후
`cargo xtask verify-golden --update`를 실행하고 diff를 리뷰에 붙입니다.

## 주의

* `golden/`에는 **게임 자산 원본(WZ/MS)** 을 넣지 않습니다. 파생 산출물도 배포 가능 여부를
  먼저 확인하세요(`LICENSE` 말미, `docs/feature-map.md` §10).
* 체크섬(FNV-1a 64)은 "조용히 바뀌었는지"만 봅니다. 암호학적 무결성이 필요하면 CI에서
  별도 해시를 쓰세요.
* 골든을 갱신했다면 **diff를 PR에 첨부**합니다. 체크섬만 바꾸는 커밋은 리뷰에서 반려됩니다.
