# ADR 0005 — 폴더 레이아웃 로더(`loadWzAsFolder`)

- 상태: 채택 (2026-12-03)
- 기능 ID: `WZ-01` 확장(폴더 단위 로더). 새 ID를 만들지 않고 WZ-01의 "분할 WZ 병합"과 같은
  파일에 둔다(같은 `LoadWzFolder` 계열 규칙이다).
- 근거 원본: `Wz_Structure.cs`(`LoadWzFolder`/`LoadFile`/`LoadKMST1125DataWz`),
  `Wz_File.cs`(`GetDirTree(loadWzAsFolder)`)

## 맥락

클라이언트는 세트마다 폴더다. `Data/Quest/Quest.wz`는 `_Canvas`라는 **빈 디렉터리**만 갖고,
실제 그림은 `Data/Quest/_Canvas/_Canvas.wz`(+`_Canvas.ini`+`_Canvas_000.wz`…)에 있다.
원본은 `GetDirTree(loadWzAsFolder: true)`가 빈 디렉터리를 만나면 같은 이름의 하위 폴더를
`LoadWzFolder`로 열어 그 노드에 붙인다.

WZ-01은 분할 WZ(`X.ini`+`X_000.wz`) 병합까지 구현했지만 이 연결이 없어서, `Quest`·`Morph`의
`_Canvas`가 빈 채로 남았다.

## 결정

### D1. 규칙은 "최상위 빈 디렉터리 → 같은 이름 하위 폴더 세트"다

`WzPackage::open_folder(folder, FolderOptions)`:

1. `<folder>/<폴더 이름>.wz`를 연다(분할 세트면 `.ini`의 `LastWzIndex`까지 병합).
2. 트리의 **최상위 디렉터리 중 자식이 없는 것**만 `<folder>/<디렉터리 이름>/<디렉터리 이름>.wz`로
   채운다.
3. 그렇게 연 하위 세트도 같은 규칙을 자기 폴더 기준으로 다시 적용한다(원본은 자식 레벨 재귀에
   `loadWzAsFolder: false`를 넘기고 대신 폴더마다 `LoadWzFolder`를 부르므로, 결과적으로
   **폴더 깊이만큼** 이어진다. 노드 깊이 전체를 훑지 않는다).

### D2. `Base.wz`만 부모 폴더의 형제 세트를 본다

원본 `willLoadBaseWz`: 엔트리 파일 이름이 `base.wz`면 빈 디렉터리를
`Data/<디렉터리 이름>/`(세트 폴더의 **부모** 바로 아래)에서 찾는다. 실제 배포본이
`Data/Base/Base.wz` + `Data/String/String.wz` + `Data/Quest/Quest.wz` 구조이기 때문이다.
`FolderOptions::base_siblings`로 끌 수 있다(기본 켜짐).

폴더 모드에서는 `Base.wz`의 확장 WZ 자동탐지(`Map2.wz`…)를 끈다. 원본도
`loadWzAsFolder`가 켜져 있으면 그 분기를 타지 않는다(폴더 연결이 그 역할을 대신한다).

### D3. 폴더 이름과 `.wz` 이름이 달라도 `.ini` 짝이 하나뿐이면 받아들인다

원본은 폴더 이름과 엔트리 `.wz` 이름이 같아야 한다. 그런데 검증용 세트는 `_Canvas` 세트를
`CanvasPkg1`/`CanvasKmst1208`처럼 **구분용 폴더 이름**으로 보관한다(같은 클라이언트에 두 세대가
섞일 수 없어서다). 그래서 `<폴더 이름>.wz`가 없으면

1. `.ini`가 짝인 `.wz`가 **하나뿐**이면 그것을 엔트리로 쓰고,
2. 후보가 여럿이면 조용히 고르지 않고 `Format` 오류로 돌려준다.

이 규칙 덕분에 실제 클라이언트 배치(이름 일치)를 그대로 따르면서도 테스트 세트를 열 수 있다.
실데이터 검증은 임시 폴더에 심볼릭 링크로 **실제 클라이언트 배치**를 재현해 수행한다
(`tests/real_wz.rs::real_folder_layout_links_canvas_sets`).

### D4. 하위 세트는 별도 `WzPackage`로 열어 파일 색인만 옮겨 붙인다

`open_sub_folder`가 하위 폴더를 `WzPackage::open_with`로 완전히 연 뒤(분할 병합 포함),
트리의 이미지 `file_index`를 부모 색인 공간으로 밀고(`rebase_file_indices`) 자식과 파일 목록을
이어 붙인다. 분할·확장 병합 로직을 한 곳(`container`)에 두고 폴더 로더는 "여러 패키지를 한
트리로 합치는 일"만 한다. 덕분에 `open_image_ref`는 폴더로 합친 뒤에도 원래 파일에서 바이트를
읽는다.

### D5. 실패는 경고, 순환은 상한

원본은 하위 폴더를 읽다 실패하면 예외를 조용히 삼킨다. 여기서는 트리를 그대로 두되
`WzPackage::warnings`에 이유를 남긴다(같은 결과 + 진단). 심볼릭 링크 순환을 막으려고 폴더
중첩은 16단계에서 `Format` 오류로 끊는다.

### D6. 원본의 손상 트리 폴백은 이번 범위가 아니다

`IsImageScanFallback`/`WzImageScanner`(시그니처 스캔 + `LoadScannedImages`, WZ-12)는 옮기지
않았다. 폴더 구조가 깨진 배포본은 아직 열리지 않는다(모듈 문서에 명시).

## 검토한 대안

| 대안 | 버린 이유 |
|---|---|
| `WzNode`에 "이 노드는 Wz_File" 값을 추가 | 모든 `WzValue` 소비자가 새 변형을 알아야 한다. 자식만 붙이면 되는 용도다. |
| 폴더를 하나의 `WzPackage`로 계속 파싱(파일 색인 공유) | 분할 병합·키 판별을 폴더 로더가 다시 구현하게 된다. |
| 폴더 이름을 반드시 `.wz` 이름과 일치시킴 | 검증 세트(`CanvasPkg1`/`CanvasKmst1208`)를 열 수 없다. |
| 하위 세트를 열지 못하면 오류 | 원본과 결과가 달라진다(작은 폴더 하나 때문에 전체를 못 연다). |
| 트리 전체 깊이에서 폴더 연결 | 원본은 폴더 단위로만 잇는다. 깊이 전체를 훑으면 같은 폴더를 여러 번 읽는다. |

## 결과

- `WzPackage::open_folder` + `FolderOptions`로 세트 폴더 하나를 연다.
- 실데이터 검증(`Quest`+`CanvasPkg1`, `Morph`+`CanvasKmst1208`):
  - `Quest`: `_Canvas`가 `CanvasPkg1`의 `QuestCategory.img`(1개 이미지, 캔버스 22개, ARGB8888)로 채워짐.
  - `Morph`: `_Canvas`가 `CanvasKmst1208`의 306개 이미지로 채워짐(패키지 전체 이미지 620개).
    `.ini`가 `LastWzIndex|0`이라 경고가 남는다(원본과 같은 병합 결과).
  - 두 경우 모두 `_Canvas` 안 캔버스를 실제로 열어 디코드까지 확인했다.
- 남은 위험:
  - 손상 트리 폴백(WZ-12) 미구현.
  - 폴더 이름이 `.wz` 이름과 다른 배포본은 `.ini` 짝이 하나일 때만 연다(모호하면 오류).
