# 기능 지도 (verify-wzcomparerr2-rs)

`verify-wzcomparerr2-rs`가 구동하는 사용자 기능 목록이다. 기능을 하나 골라 파일을 읽고,
`SKILL.md`의 Launch → Doctor → Drive → Evidence → Cleanup 순서로 증명한다.
각 파일은 같은 네 제목(`Sub-features`, `How to get to it (user POV)`,
`Driving it with egui_kittest`, `Gotchas`)을 쓴다.

| 파일 | 기능 | 대표 테스트 |
|---|---|---|
| [open-documents-settings.md](open-documents-settings.md) | .wz/.ms/폴더 열기, 최근 문서, 설정 저장 | `opening_document_from_path_field_replaces_start_screen`, `settings_are_saved_and_restored_across_restarts` |
| [wz-tree-browser.md](wz-tree-browser.md) | 트리 펼치기·검색·중복 이름·가상화 | `expanding_image_node_reveals_inner_nodes`, `collapsing_through_the_tree_tab_hides_child_rows` |
| [image-search-wq.md](image-search-wq.md) | 열지 않은 이미지 내부 검색, 점프, 조건 저장 | `search_tab_finds_nodes_inside_unopened_images`, `search_tab_exports_results_and_saves_conditions` |
| [media-viewer-export.md](media-viewer-export.md) | 캔버스 미리보기, PNG 내보내기, UOL 해석 | `canvas_selection_builds_texture_and_shows_dimensions`, `png_export_writes_a_valid_file_from_the_viewer` |
| [audio-playback.md](audio-playback.md) | 사운드 메타·재생/일시정지/정지·내보내기 | `sound_play_pause_stop_changes_engine_state`, `sound_node_exports_file_from_viewer` |

여정 하나가 실패하면 그 이유를 해당 파일의 `Gotchas`에 적는다. 여정을 약화시켜 통과시키지 않는다.

전체 명령(빌드·Doctor·증거 규칙)은 [`../SKILL.md`](../SKILL.md)에 있다.
