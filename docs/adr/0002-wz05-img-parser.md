# ADR 0002 — WZ-05 `.img` 파서와 zlib 해제

- 상태: 채택 (2026-12-03)
- 기능 ID: `WZ-05` (img 해제·체크섬·hashed offset), 부수적으로 `WZ-01` 보완(분할 WZ·다중 파일)
- 근거 원본: `WzComparerR2.WzLib/Wz_Image.cs`(`TryExtract`/`ExtractImg`/`ExtractValue`/`ExtractLua`/
  `CalcCheckSum`), `Utilities/WzBinaryReader.cs`(`ReadImageObjectTypeName`/`ReadImageString`),
  `Wz_Png.cs`(`UnsafeOpenRead`/`GetUncompressedDataSize`), `Wz_Sound.cs`, `Wz_Uol.cs`,
  `Wz_Convex.cs`, `Wz_RawData.cs`, `Wz_Video.cs`, `Utilities/ChunkedEncryptedInputStream.cs`,
  `Utilities/MathHelper.cs`(`SumBytes`), `Wz_Structure.cs`(`LoadWzFolder`),
  `Wz_File.cs`(`MergeWzFile`).

## 맥락

WZ-01까지는 디렉터리 트리와 이미지 **참조**(오프셋·크기·체크섬)만 읽었다. 실제 파일을 열어 보니
세 가지가 곧바로 막혔다.

1. 이미지 안을 하나도 못 읽으니 트리 덤프·비교·툴팁으로 갈 수 없다.
2. 사용자가 준 KMS 세트가 **분할 WZ**(`Base.wz` + `Base_000.wz` + `Base.ini`)라서, 엔트리 파일에는
   이미지가 없고 이미지는 `_000` 파일에 있다. 이미지마다 **어느 파일에서 읽을지**를 노드가 알아야 한다.
3. `.img`의 `Canvas` 픽셀은 zlib 스트림인데, `wcr-wz`는 의존성 금지라 `flate2`를 쓸 수 없다.

실제 데이터(사용자 제공 KMS 779 세트 4종, 이미지 19,084개)에서 얻은 사실은 다음과 같다.

| 세트 | 머리말 | 이미지 | 확인한 태그 |
|---|---|---|---|
| `Base.wz`+`Base_000.wz` | PKG1, encver `0x22` → wz 779, BMS 키 | 2 | `Property` |
| `Quest.wz`+`Quest_000.wz` | 같음 | 5 | `Property`, `Canvas`, `Shape2D#Vector2D` |
| `QuestData.wz`+`QuestData_000.wz` | 같음 | 19,076 | `Property` |
| `_Canvas.wz`+`_Canvas_000.wz` | 같음 | 1 | `Property`, `Canvas`(ARGB8888 22개) |
| `String.wz`, `Morph.wz`, `_Canvas`(대형 분할) | **PKG2 랜덤 헤더 383바이트 = KMST1208** | — | 읽기 불가(WZ-04) |

추가로 실제 캔버스에서 **마지막 블록·adler 트레일러가 생략된 zlib 스트림**을 확인했다
(1x1 투명 캔버스: `78 9c 62 60 00 00`). `.NET` `DeflateStream`은 이 경우 지금까지 만든 바이트를
돌려주고 예외를 던지지 않으므로, 원본은 정상 동작한다.

## 결정

### D1. 이미지는 "참조 → 바이트 → 노드" 3단계로 나눈다

`WzImageRef`(컨테이너가 아는 것) → `WzImage::parse(name, offset, checksum, data, key)`(순수 함수) →
`WzNode` 트리. `WzPackage::open_image(&node)`가 파일 읽기와 키 선택을 맡고, `parse`는 바이트만 받는다.
이렇게 하면 (a) 골든/단위 테스트가 파일 없이 돌고 (b) img 블록을 다른 경로(스캐너·패치 결과)에서
가져와도 같은 파서를 쓴다.

### D2. 분할 WZ를 병합하고, 이미지에 원본 파일 색인을 새긴다

`WzPackage.files: Vec<WzSourceFile>`를 두고 `WzImageRef.file_index`가 그 색인을 가리킨다.
분할 병합(`<이름>.ini`의 `LastWzIndex`, 없으면 `_000.wz`… 존재 추정)과 `base.wz` 확장 병합은
노드를 루트로 옮기되 `file_index`는 그대로 두므로, 오프셋만으로 다른 파일을 읽는 사고가 없다.
병합 조건은 원본 `IsKMST1125WzFormat`과 같다: **엔트리 파일에 이미지 엔트리가 없고 `.ini`가 있을 때**.

### D3. zlib 인플레이터를 직접 구현하고 두 가지 모드를 둔다

`inflate.rs`에 RFC 1951(저장/고정/동적 허프만)과 RFC 1950 래퍼를 직접 구현했다. 출력 상한을
필수 인자로 받아 압축 폭탄을 막는다. 해제 모드는 둘이다.

- `decompress_zlib` — 마지막 블록까지 읽혀야 성공(스트림 자체 검증·테스트용).
- `decompress_zlib_partial` — 입력이 끝나면 멈추고 `complete=false`를 돌려준다.

캔버스 픽셀은 **부분 해제 + 기대 크기 검증**을 쓴다. 근거는 위에서 관찰한 실제 스트림이다.
기대 크기는 `TextureFormat::uncompressed_data_size(format, scale, width, height) × pages`로 계산하고,
다르면 오류로 본다(원본 `GetRawData`의 크기 검사와 같은 역할).

### D4. 캔버스 픽셀·사운드 데이터는 지연 추출

`Wz_Node.Value`에 픽셀을 넣지 않는다. `WzValue::Canvas(WzCanvas)`는 메타데이터와 img 안 오프셋만
들고, `WzImage::canvas_pixels(&canvas)`가 필요할 때 zlib을 푼다(원본도 `Wz_Png`가 오프셋만 보관).
`RawData`/`Sound`/`Video`도 같은 방식(`raw_data_bytes`/`sound_bytes`/`video_bytes`).

### D5. 값 타입은 원본 `Wz_Node.Value` 집합을 그대로 늘린다

`Bool`(0x0B), `UInt`(0x13), `Convex`, `Canvas`, `Sound`, `RawData`, `Video`, `Lua`를 추가했다.
`Float`는 원본처럼 압축 int32의 **비트 패턴**을 그대로 해석한다(`ReadCompressedSingle`).
`0x09`(확장 객체)는 길이를 읽고, 파싱 후 위치가 길이와 다르면 오류다(원본과 같은 검사).

### D6. 문자열 참조는 오프셋 캐시로 푼다

태그는 `0x73`(직접)/`0x1B`(오프셋), 이름은 `0x00`/`0x01`(오프셋)/`0x04`(빈 이름)을 모두 지원한다.
오프셋 참조는 img 안 절대 위치이므로 `HashMap<offset, String>`으로 캐시한다(원본 `IWzStringPool` 대응).
QuestData 한 세트에서 노드 102만 개를 읽을 때 참조가 대부분이라 캐시가 없으면 체감이 크다.

### D7. 손상은 `Result`로, 텍스트 img는 명시적으로 `Unsupported`

모든 읽기는 경계 검사를 하고 오류에 img 이름과 위치를 남긴다. 재귀 깊이(64)·노드 수(400만)·
문자열 길이(4MiB)·자식 수(남은 바이트/2)에 상한을 둔다. 텍스트 img(`#Property` V1, `Root` V2, `.txt`)는
바이너리로 오인하면 쓰레기 트리가 나오므로 **WZ-06 미구현**임을 밝히고 실패한다.
`.lua` 이미지는 본문을 복호해 `WzValue::Lua`로 담는다(원본 `ExtractLua`).

### D8. 사운드 메타데이터와 WAVEFORMATEX 키 재시도

`Sound_DX8`은 `AM_MEDIA_TYPE`(GUID 3개)와 `soundDecl==2`일 때의 `WAVEFORMATEX`를 읽는다.
원본은 GMS v256부터 노드 이름과 WAVEFORMATEX가 **다른 키**로 암호화되는 경우가 있어
BMS→KMS→GMS 키로 차례로 복호해 구조가 말이 되는 것을 고른다(길이 = `cbSize+18` 또는
KMST1185 우회 조건). 판정 결과는 `WzSoundType`(Mp3/Pcm/Binary/Unknown)으로 노출한다.

### D9. 골든은 합성 img + 기대 덤프

`fixture_img.rs`가 원본과 같은 순서(평문 → 마스크 → 키 스트림)로 `.img`를 쓰고, `golden/img/`에
`synthetic.bin`과 파서가 만든 `synthetic.tree.txt`를 둔다. 캔버스 픽셀은 압축기 없이 **저장 블록**
zlib으로 감싸 결정적이다. 골든은 모든 태그·값 종류와 캔버스 해제 크기·사운드 판정까지 포함한다.

## 검토한 대안

| 대안 | 버린 이유 |
|---|---|
| `flate2`/`miniz_oxide` 의존 | `wcr-wz`는 의존성 0이 규칙이고 `verify-arch`가 강제한다. 인플레이터는 400줄 규모이고 테스트로 고정 가능하다. |
| 캔버스 픽셀을 파싱 시점에 전부 해제 | 19,076개 이미지를 한 번에 열면 메모리가 폭발한다. 원본도 지연 해제다. |
| 분할 WZ를 열 때 이미지를 루트로 "복사"만 하고 파일 정보를 버림 | 이미지 오프셋은 파일별 상대값이라 다른 파일에서 읽으면 쓰레기가 나온다. |
| 잘린 zlib을 항상 오류로 처리 | 실제 캔버스가 마지막 블록 없이 끝나는 경우가 흔해 원본과 동작이 달라진다(1x1 캔버스). |
| 텍스트 img를 바이너리 파서로 시도 | 태그가 `#Property`/`Root`라 즉시 실패하지만, 오류 메시지가 "알 수 없는 태그"로 오해를 만든다. |
| PKG2 랜덤 헤더를 "알 수 없는 식별자"로만 보고 | 사용자가 준 String/Morph 세트가 왜 안 열리는지 설명할 수 없다. 프로파일 이름과 필요한 기능(WZ-04)을 알려 준다. |

## 결과

- `cargo test -p wcr-wz` 83개 + 실제 데이터 검증 1개가 통과한다.
- 실제 KMS 779 세트 4종에서 **이미지 19,084개 / 노드 1,025,602개 / 캔버스 55개(71,874바이트)** 를
  오류 없이 파싱했고, 모든 이미지의 체크섬이 디렉터리 기록과 일치했다.
- `String`/`Morph`/대형 `_Canvas` 세트는 **PKG2 KMST1208**(383바이트 랜덤 헤더, dataSize 마스크 검증 통과)로
  판별되고 `Unsupported`로 실패한다 → WZ-04에서 다룬다.
- 남은 위험:
  - 텍스트 img(WZ-06)와 PKG2(WZ-04)는 미구현이라 해당 세트는 열리지 않는다.
  - 픽셀 **포맷 변환**(WZ-07)은 범위 밖이라 `canvas_pixels`가 원시 바이트까지만 준다.
  - 실제 데이터에 `Sound_DX8`/`Canvas#Video`/`Convex`는 없었다. 해당 경로는 합성 픽스처로만 검증했다.
  - 인플레이터는 테스트 벡터(고정·동적·저장 블록)와 실제 캔버스 55개로 검증했지만,
    아주 큰 스트림(수백 MB)은 이 환경에서 시험하지 않았다.
