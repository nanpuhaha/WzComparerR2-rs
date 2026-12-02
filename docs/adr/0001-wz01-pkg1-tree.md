# ADR 0001 — WZ-01 PKG1 트리 열기 첫 수직 슬라이스

- 상태: 채택 (2026-12-03)
- 기능 ID: `WZ-01` (WZ 트리 열기 · base.wz 병합 · ext wz 자동탐지)
- 근거 원본: `WzComparerR2.WzLib/Wz_File.cs`(`GetHeader`/`GetDirTree`/`ReadDirTree`),
  `Wz_Directory.cs`, `Wz_Header.cs`, `Wz_Crypto.cs`(`Wz_CryptoKey`),
  `Utilities/WzBinaryReader.cs`, `Utilities/MathHelper.cs`(문자열 마스크),
  `Utilities/PartialStream.cs`, `Compatibility/WzOffsetCalc.cs`(`Pkg1OffsetCalc`),
  `Compatibility/WzVersionVerifier.cs`(`Pkg1VersionIterator`, `ValidateOffsets`),
  `Wz_Structure.cs`(`LoadFile`/`LoadWzFolder`).

## 맥락

스타터의 `wcr-wz`는 머리말 일부만 읽었고, 그마저도 원본과 달랐다
(원본은 `dataSize i64 | headerSize i32 | copyright`, encver 2바이트 추정 포함).
"트리를 연다"는 첫 기능을 실제로 동작시키려면 다음이 한 줄기로 필요하다.

1. 원본과 같은 머리말 해석(PKG1/PKG2, `EncverMissing`).
2. 디렉터리 문자열 키(BMS/KMS/GMS) 판별과 노드 이름 복호.
3. wz 버전 → 해시 버전 → 이미지 오프셋 계산 및 **검증**.
4. 재귀 디렉터리 트리 구성, `base.wz` 병합과 확장 WZ 자동탐지.
5. 회귀를 막을 골든 기준선(게임 자산 없이).

## 결정

### D1. PKG1을 먼저 완성하고 PKG2는 명시적으로 막는다

`WzHeader`는 두 형식의 머리말을 모두 읽지만, 디렉터리 트리는 PKG1만 구현한다.
PKG2는 해시 기반 버전 프로파일(`Compatibility/*`, WZ-04)이 있어야 하는데, 이는
별도 기능이고 WZ-01에 섞으면 "어느 쪽이 틀렸는지"를 골든으로 분리할 수 없다.
PKG2를 열면 빈 트리를 돌려주는 대신 `WzError::Unsupported`로 실패한다
(조용히 틀린 값을 돌려주지 않는다는 스타터 규칙 유지).

### D2. 문자열 복호는 AES-256 키 스트림을 직접 구현한다

원본 `Wz_CryptoKey`는 AES-256 ECB로 IV(4바이트 반복)부터 연쇄 암호화한 블록을
키 스트림으로 쓰고, 문자열마다 오프셋 0부터 XOR한다. `wcr-wz`는 의존성이 없어야 하므로
AES-256을 직접 구현하고 FIPS-197 벡터로 고정한다. KMS/GMS IV와 AES 키 상수는
원본(MIT)에서 옮겼다.

### D3. 키 판별은 "첫 문자열 → 후보 키 → 이름 규칙"으로 한다

원본 `WzFormatProfile.DetectPkg1CryptoKeyType`과 같은 순서(BMS → KMS → GMS)로,
복호한 이름이 노드 이름 규칙(출력 가능 ASCII, `.img`/`.lua` 예외)을 만족하는 첫 키를 쓴다.
파일 전체를 여러 키로 재파싱하는 방식보다 빠르고, 원본과 판정이 같다.

### D4. 버전은 encver와 오프셋 검증으로 고른다

`encver`(1바이트)와 일치하는 wz 버전 후보를 오름차순으로 시도하고, 각 후보의
해시 버전으로 모든 이미지·디렉터리 오프셋을 계산해
① 디렉터리 영역/파일 범위 ② 이미지끼리의 비겹침을 만족하는 첫 후보를 채택한다
(원본 `WzFormatDetector.ValidateOffsets`). `EncverMissing`이면 wz 777 고정.

### D5. 트리는 소유 노드로, 이미지는 참조만 담는다

`WzNode` 소유 트리를 유지한다(arena 전환은 WZ-11). 이미지 내용 해제는 WZ-05이므로,
디렉터리 엔트리는 `WzValue::Image(WzImageRef)`로 위치·크기·체크섬·해시 오프셋만 담는다.
디렉터리 메타데이터(오프셋)는 트리 구성에만 쓰여 저장하지 않는다.

### D6. 파일은 스트리밍 커서로 읽는다

`File` 위의 상대 위치 커서(`DirCursor`)로 디렉터리 블록만 읽는다. 파일 전체를
메모리에 올리지 않으므로 2GB 초과 WZ와 대형 이미지 페이로드에도 영향이 없다.
문자열 길이·엔트리 수·재귀 깊이에 상한을 두어 손상 파일이 할당 폭주/스택 오버플로를
일으키지 않게 한다(원본에는 없는 방어).

### D7. base.wz 병합과 ext 자동탐지는 로더 정책으로 분리

`LoadOptions { use_base_wz, auto_detect_ext_files }`. `base.wz`의 영문 디렉터리 이름에 대해
`Name2.wz`…, `Name001.wz`…를 찾아 하위 트리로 붙인다(원본 `GetDirTree` 1차 규칙과
KMST1058 규칙). 확장 파일 로드 실패는 전체 실패가 아니라 `warnings`에 남긴다
(원본의 try/catch와 같은 동작이되 진단을 보존).

### D8. 골든은 합성 바이너리 + 기대 덤프

게임 자산을 커밋할 수 없으므로, 테스트가 생성기를 공유하는 **합성 PKG1 파일**을
`golden/wz/*.bin`에 두고, 파서가 만든 결정적 트리 덤프를 `.tree.txt`로 고정한다.
체크섬은 `cargo xtask verify-golden --update`로 기록하고, 별도 테스트가 덤프를 비교한다.
합성 파일은 `.wz` 확장자를 쓰지 않아 `.gitignore`의 자산 금지 규칙과 충돌하지 않는다.

## 검토한 대안

| 대안 | 버린 이유 |
|---|---|
| 원본 `Compatibility/` 프로파일 전체를 먼저 이식 | PKG2 8종 프로파일까지 끌어와 WZ-01 슬라이스가 WZ-04와 뒤섞인다. PKG1 검증만 떼어내는 편이 골든으로 분리된다. |
| 파일 전체를 `Vec<u8>`로 읽고 파싱 | 2GB WZ에서 메모리 사용이 폭발한다(P-31). |
| 키 후보별로 전체 트리를 재파싱 | 느리고, 첫 문자열 판정과 결과가 달라질 수 있다. |
| 디렉터리까지 arena로 전환 | WZ-11 범위. 지금은 소유 트리로 충분하고 API를 `&self` 위주로 유지했다. |
| 실제 `.wz` 샘플을 골든으로 커밋 | Nexon 자산이라 배포 불가(AGENTS §2.5). |

## 결과

- `cargo test -p wcr-wz`가 헤더·키·문자열·오프셋·병합·손상 케이스를 검증한다.
- `golden/wz/`의 합성 픽스처로 트리 출력 회귀를 잡는다.
- PKG2(WZ-04), img 해제(WZ-05), `List.wz`(WZ-02)는 명시적 `Unsupported` 지점으로 남는다.
- 남은 위험: 실제 KMS 파일의 encver 충돌/비정상 오프셋은 사용자 PC의 실제 `.wz`로만
  확인할 수 있다. 이 환경에는 게임 자산이 없다.
