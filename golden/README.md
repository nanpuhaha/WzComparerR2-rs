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

## 주의

* `golden/`에는 **게임 자산 원본(WZ/MS)** 을 넣지 않습니다. 파생 산출물도 배포 가능 여부를
  먼저 확인하세요(`LICENSE` 말미, `docs/feature-map.md` §10).
* 체크섬(FNV-1a 64)은 "조용히 바뀌었는지"만 봅니다. 암호학적 무결성이 필요하면 CI에서
  별도 해시를 쓰세요.
* 골든을 갱신했다면 **diff를 PR에 첨부**합니다. 체크섬만 바꾸는 커밋은 리뷰에서 반려됩니다.
