//! HTML 비교 리포트 (CMP-03) — 원본 `Comparer/EasyComparer.cs`의 `OutputFile`·`CompareImg`·
//! `OutputImg`·`OutputNodeValue`·`CreateStyleSheet` 이식.
//!
//! # 만드는 것
//!
//! ```text
//! <출력>/
//!   index.html               파일(종류)별 변경/추가/제거 수와 링크
//!   <종류>.html              머리말 표 + 목차(변경·추가·제거) + 이미지별 노드 차이 표
//!   style.css                색상표(기본값은 원본 `CustomCSSConfig.Default`)
//!   <종류>_files/            `-OutputPng`일 때 캔버스 PNG·사운드 MP3
//!     _Canvas/               이름에 `_Canvas`가 있는 캔버스
//! ```
//!
//! # 원본과 같은 것
//!
//! * 목차의 `a_{행}_{번호}`/`m_{행}_{번호}` 앵커와 "돌아가기" 링크.
//! * 이미지별 표: 이미지 경로·변경/추가/제거 수, 노드별 (경로, 신버전 값, 구버전 값).
//! * `-OutputPng` 파일 이름 규칙(경로의 구분자를 `.`로, `_new`/`_old` 접미사, `_Canvas` 하위 폴더),
//!   `HashPngFileName`(MD5 16진 32자), 255자를 넘는 이름은 해시.
//! * `-OutputAddedImg`/`-OutputRemovedImg`: 추가·제거된 이미지의 전체 노드 표.
//! * 값 표기(`PNG W*H (B)`, `(uol) …`, `오디오 Nms`, `(link) …`)와 색상표 CSS.
//!
//! # 원본과 다른 점 (의도)
//!
//! * 경로 구분자는 `/`다(원본은 `\`). 파일 이름에서만 `.`로 바꾼다.
//! * 파일을 직접 쓰지 않고 [`ReportFile`] 목록으로 돌려준다(디스크는 `wcr-app`이 쓴다).
//! * 같은 입력에 같은 HTML을 내도록 현재 시각·해시를 인자로 받는다.
//! * 문서 전체를 한 번에 비교한 결과를 받아 이미지별 표로 묶는다(원본은 이미지마다 다시 비교한다).

use super::tree::{CanvasValue, NodeValue, PngComparison, Side};
use super::{DiffResult, Difference, DifferenceKind};
use crate::export::md5;
use crate::export::png::encode_rgba8;

/// 보고서의 RGB 색 하나.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    /// 빨강.
    pub r: u8,
    /// 초록.
    pub g: u8,
    /// 파랑.
    pub b: u8,
}

impl Color {
    /// 16진 표기(`#RRGGBB`).
    #[must_use]
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

/// 원본 `ColorTable` 9색(순서가 곧 의미다).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorTable {
    /// 배경.
    pub background: Color,
    /// 본문 글자.
    pub text: Color,
    /// 변경 행 배경.
    pub changed_background: Color,
    /// 추가 행 배경.
    pub added_background: Color,
    /// 제거 행 배경.
    pub removed_background: Color,
    /// 변경 행 글자.
    pub changed_text: Color,
    /// 추가 행 글자.
    pub added_text: Color,
    /// 제거 행 글자.
    pub removed_text: Color,
    /// 링크.
    pub link: Color,
}

impl Default for ColorTable {
    /// 원본 `CustomCSSConfig.Default` 값 그대로.
    fn default() -> Self {
        Self {
            background: Color {
                r: 255,
                g: 255,
                b: 255,
            },
            text: Color { r: 0, g: 0, b: 0 },
            changed_background: Color {
                r: 255,
                g: 244,
                b: 196,
            },
            added_background: Color {
                r: 235,
                g: 242,
                b: 248,
            },
            removed_background: Color {
                r: 255,
                g: 255,
                b: 255,
            },
            changed_text: Color { r: 0, g: 0, b: 0 },
            added_text: Color { r: 0, g: 0, b: 0 },
            removed_text: Color { r: 0, g: 0, b: 0 },
            link: Color { r: 0, g: 0, b: 255 },
        }
    }
}

impl ColorTable {
    /// HTML `<style>`/`style.css` 본문(원본 `CreateStyleSheet`).
    #[must_use]
    pub fn stylesheet(&self) -> String {
        let mut css = String::new();
        css.push_str(&format!(
            "body {{ font-size:12px; background-color:{}; color:{}; }}\n",
            self.background.hex(),
            self.text.hex()
        ));
        css.push_str(&format!("a {{ color:{}; }}\n", self.link.hex()));
        css.push_str("p.wzf { }\n");
        css.push_str("table, tr, th, td { border:1px solid #ff8000; border-collapse:collapse; }\n");
        css.push_str("table { margin-bottom:16px; }\n");
        css.push_str("th { text-align:left; }\n");
        css.push_str("table.lst0 { }\n");
        css.push_str("table.lst1 { }\n");
        css.push_str("table.lst2 { }\n");
        css.push_str("table.img { }\n");
        css.push_str(&format!(
            "table.img tr.r0 {{ background-color:{}; color:{}; }}\n",
            self.changed_background.hex(),
            self.changed_text.hex()
        ));
        css.push_str(&format!(
            "table.img tr.r1 {{ background-color:{}; color:{}; }}\n",
            self.added_background.hex(),
            self.added_text.hex()
        ));
        css.push_str(&format!(
            "table.img tr.r2 {{ background-color:{}; color:{}; }}\n",
            self.removed_background.hex(),
            self.removed_text.hex()
        ));
        css.push_str("table.img.noChange { display:none; }\n");
        css
    }
}

/// 보고서 머리말(파일 정보 표).
#[derive(Debug, Clone, Default)]
pub struct ReportHeader {
    /// 문서 이름(`index.html` 제목·페이지 이름).
    pub title: String,
    /// 신버전 파일 이름.
    pub new_file_name: String,
    /// 신버전 파일 크기(바이트).
    pub new_size: u64,
    /// 신버전 병합 버전 문자열.
    pub new_version: String,
    /// 구버전 파일 이름.
    pub old_file_name: String,
    /// 구버전 파일 크기(바이트).
    pub old_size: u64,
    /// 구버전 병합 버전 문자열.
    pub old_version: String,
    /// 만든 시각 문자열(`YYYY-MM-DD HH:MM:SS`).
    pub timestamp: String,
}

impl ReportHeader {
    /// `123,456` 같은 천 단위 표기(원본 `ToString("N0")`).
    #[must_use]
    pub fn grouped_size(size: u64) -> String {
        group_thousands(size)
    }
}

/// `color_hex(r, g, b)` — 소문자 없이 `#RRGGBB`.
#[must_use]
pub fn color_hex(r: u8, g: u8, b: u8) -> String {
    Color { r, g, b }.hex()
}

/// `1234567` → `1,234,567`.
#[must_use]
pub fn group_thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// PNG 파일 이름 규칙.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AssetPolicy {
    /// 경로를 그대로 파일 이름으로 쓴다(구분자만 `.`).
    #[default]
    Path,
    /// MD5 16진 이름으로 바꾼다(원본 `HashPngFileName`).
    Hash,
}

/// 리포트 옵션.
#[derive(Debug, Clone)]
pub struct ReportOptions {
    /// 캔버스 PNG·사운드 MP3를 파일로 쓴다(원본 `OutputPng`).
    pub output_png: bool,
    /// 추가된 이미지의 전체 노드를 표로 쓴다(원본 `OutputAddedImg`).
    pub output_added_img: bool,
    /// 제거된 이미지의 전체 노드를 표로 쓴다(원본 `OutputRemovedImg`).
    pub output_removed_img: bool,
    /// 파일 이름 정책.
    pub asset_policy: AssetPolicy,
    /// 원본 `CustomCSS`(style.css 뒤에 붙는다).
    pub custom_css: Option<String>,
    /// 색상표.
    pub colors: ColorTable,
    /// 머리말 "옵션" 줄에 적을 PNG 비교 단계.
    pub png: PngComparison,
    /// 머리말 "옵션" 줄에 적을 링크 해석 여부.
    pub resolve_png_link: bool,
}

impl Default for ReportOptions {
    fn default() -> Self {
        Self {
            output_png: true,
            output_added_img: false,
            output_removed_img: false,
            asset_policy: AssetPolicy::Path,
            custom_css: None,
            colors: ColorTable::default(),
            png: PngComparison::SizeAndDataLength,
            resolve_png_link: true,
        }
    }
}

/// 리포트가 만든 파일 하나(경로는 출력 폴더 기준).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportFile {
    /// `/` 구분 상대 경로.
    pub path: String,
    /// 내용.
    pub bytes: Vec<u8>,
}

impl ReportFile {
    /// 텍스트 파일이면 UTF-8 본문.
    ///
    /// # Errors
    ///
    /// UTF-8이 아닌 파일(이미지·사운드).
    pub fn text(&self) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(&self.bytes)
    }
}

/// 리포트 결과.
#[derive(Debug, Clone, Default)]
pub struct ReportOutcome {
    /// 만든 파일(`index.html`이 첫 번째).
    pub files: Vec<ReportFile>,
    /// 값 표시에서 난 오류·경고.
    pub warnings: Vec<String>,
    /// 변경 수.
    pub changed: usize,
    /// 추가 수.
    pub added: usize,
    /// 제거 수.
    pub removed: usize,
    /// 취소로 중간에 멈췄는가.
    pub cancelled: bool,
}

impl ReportOutcome {
    /// 파일 하나를 찾는다.
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&ReportFile> {
        self.files.iter().find(|file| file.path == path)
    }
}

/// 리포트가 문서에서 읽을 노드의 위치.
///
/// `path`는 사람이 읽는 이름 경로(`name/name`)이고, `indices`는 세그먼트별 **중복 이름 발생
/// 순번**이다. WZ에는 같은 부모 아래 같은 이름의 노드가 드물게 있고(합성 픽스처·원본의
/// `TODO: Group duplicate node names`), 이름만으로 찾으면 언제나 첫 번째 것을 집는다.
pub struct NodeAddress {
    /// `/` 구분 이름 경로.
    pub path: String,
    /// 세그먼트별 중복 이름 발생 순번(0부터).
    pub indices: Vec<usize>,
}

impl NodeAddress {
    /// 루트.
    #[must_use]
    pub fn root() -> Self {
        Self {
            path: String::new(),
            indices: Vec::new(),
        }
    }

    /// 차이 레코드가 가리키는 노드.
    #[must_use]
    pub fn from_difference(difference: &Difference) -> Self {
        Self {
            path: difference.path.clone(),
            indices: difference.indices.clone(),
        }
    }

    /// 자식 하나.
    #[must_use]
    pub fn child(&self, name: &str, occurrence: usize) -> Self {
        let path = if self.path.is_empty() {
            name.to_owned()
        } else {
            format!("{}/{name}", self.path)
        };
        let mut indices = self.indices.clone();
        indices.push(occurrence);
        Self { path, indices }
    }
}

impl std::fmt::Debug for NodeAddress {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NodeAddress")
            .field("path", &self.path)
            .field("indices", &self.indices)
            .finish()
    }
}

/// 리포트가 문서에서 읽어야 하는 것.
///
/// `image`는 바뀐 이미지의 경로(루트 기준), `at`은 그 이미지 **안** 노드 위치다.
/// 컨테이너 수준(이미지 밖) 값은 `image = None`으로 읽는다.
pub trait ReportContent {
    /// 이미지 두 벌을 비교한다(경로는 이미지 루트의 자식부터, `/` 구분).
    ///
    /// # Errors
    ///
    /// 이미지를 열지 못했을 때.
    fn compare_image(&mut self, image_path: &str) -> Result<DiffResult, String>;

    /// 노드 값(없으면 `None`).
    fn node_value(&self, image: Option<&str>, side: Side, at: &NodeAddress) -> Option<NodeValue>;

    /// 노드의 자식 이름 목록.
    fn node_children(&self, image: Option<&str>, side: Side, at: &NodeAddress) -> Vec<String>;

    /// 캔버스를 PNG로 인코드한 바이트(그릴 수 없으면 `None`).
    fn canvas_png(&mut self, image: Option<&str>, side: Side, at: &NodeAddress) -> Option<Vec<u8>>;

    /// 사운드 원본 바이트.
    fn sound_bytes(&mut self, image: Option<&str>, side: Side, at: &NodeAddress)
    -> Option<Vec<u8>>;

    /// `_inlink`/`_outlink`를 따라간 값(원본 `GetLinkedSourceNode(recursive:false)`).
    ///
    /// 돌려주는 것은 (링크 원문, 대상 값, 대상 캔버스 PNG)이다. 링크가 없으면 `None`.
    fn linked_value(
        &mut self,
        _image: Option<&str>,
        _side: Side,
        _at: &NodeAddress,
    ) -> Option<(String, NodeValue, Option<Vec<u8>>)> {
        None
    }

    /// 취소 요청을 봤는가(긴 리포트를 중간에 멈춘다).
    fn cancelled(&self) -> bool {
        false
    }
}

/// 리포트 전체를 만든다.
///
/// `differences`는 컨테이너 수준의 비교 결과([`super::tree::diff`])다.
pub fn build_report(
    content: &mut dyn ReportContent,
    header: &ReportHeader,
    options: &ReportOptions,
    differences: &[Difference],
) -> ReportOutcome {
    let mut outcome = ReportOutcome::default();

    // 1) 페이지 나누기 — 최상위 `*.wz` 파일마다 한 장, 아니면 문서 한 장.
    let mut pages: Vec<(String, Vec<&Difference>)> = Vec::new();
    for difference in differences {
        let page = page_name(&difference.path, &header.title);
        match pages.iter_mut().find(|(name, _)| *name == page) {
            Some((_, list)) => list.push(difference),
            None => pages.push((page, vec![difference])),
        }
    }
    if pages.is_empty() {
        pages.push((header.title.clone(), Vec::new()));
    }

    outcome.files.push(ReportFile {
        path: "style.css".to_owned(),
        bytes: style_bytes(options),
    });
    outcome.files.push(ReportFile {
        path: "index.html".to_owned(),
        bytes: index_html(header, options, &pages).into_bytes(),
    });

    for (page, page_diffs) in &pages {
        let counts = counts_of(page_diffs);
        let mut assets = Assets::default();
        let html = page_html(
            content,
            header,
            options,
            page,
            page_diffs,
            counts,
            &mut assets,
            &mut outcome.warnings,
        );
        outcome.files.push(ReportFile {
            path: format!("{page}.html"),
            bytes: html.into_bytes(),
        });
        outcome.files.extend(assets.files);
        if content.cancelled() {
            outcome.cancelled = true;
        }
    }

    let totals = counts_of(&differences.iter().collect::<Vec<_>>());
    outcome.changed = totals[0];
    outcome.added = totals[1];
    outcome.removed = totals[2];
    outcome
}

fn counts_of(differences: &[&Difference]) -> [usize; 3] {
    let mut counts = [0_usize; 3];
    for difference in differences {
        counts[difference.kind.row()] += 1;
    }
    counts
}

/// 페이지 이름(파일 이름이 된다) — 출력 폴더 밖으로 나가지 않게 다듬는다.
///
/// 문서 제목은 사용자가 고른 폴더 이름이나 파일 이름에서 온다. 그대로 `{page}.html`
/// 경로를 만들면 제목이 `../x`일 때 출력 폴더 밖에 파일을 쓴다.
fn page_name(path: &str, title: &str) -> String {
    let first = path.split('/').next().unwrap_or(path);
    let raw = if first.to_ascii_lowercase().ends_with(".wz") && first.len() > 3 {
        first[..first.len() - 3].to_owned()
    } else {
        title.to_owned()
    };
    sanitize_page_name(&raw)
}

/// 페이지 이름 하나를 안전한 파일 이름으로 만든다(`.`·`..`·빈 이름은 기본값).
fn sanitize_page_name(name: &str) -> String {
    let cleaned = sanitize_file_name(name);
    let cleaned = cleaned.trim().trim_matches('.').to_owned();
    if cleaned.is_empty() {
        "report".to_owned()
    } else {
        cleaned
    }
}

fn style_bytes(options: &ReportOptions) -> Vec<u8> {
    let mut css = options.colors.stylesheet();
    if let Some(extra) = &options.custom_css {
        css.push('\n');
        css.push_str(extra);
        css.push('\n');
    }
    css.into_bytes()
}

fn html_head(title: &str) -> String {
    format!(
        "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \
         \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\">\n\
         <html>\n<head>\n\
         <meta http-equiv=\"content-type\" content=\"text/html;charset=utf-8\">\n\
         <title>{}</title>\n\
         <link type=\"text/css\" rel=\"stylesheet\" href=\"style.css\" />\n\
         </head>\n<body>\n",
        escape(title)
    )
}

fn index_html(
    header: &ReportHeader,
    options: &ReportOptions,
    pages: &[(String, Vec<&Difference>)],
) -> String {
    let mut html = html_head(&format!(
        "Index {}←{}",
        header.new_version, header.old_version
    ));
    html.push_str("<p class=\"wzf\">\n<table>\n");
    html.push_str(
        "<tr><th>파일명</th><th>신버전 용량</th><th>구버전 용량</th><th>변경</th><th>추가</th><th>제거</th></tr>\n",
    );
    for (page, diffs) in pages {
        let counts = counts_of(diffs);
        // 페이지 이름에 공백·`#`이 있어도 링크가 끊기지 않게 URL 인코딩한다.
        let href = escape(&url_encode_path(&format!("{page}.html")));
        html.push_str(&format!(
            "<tr><td><a href=\"{href}\">{0}.wz</a></td><td>{1}</td><td>{2}</td>\
             <td><a href=\"{href}#m_0\">{3}</a></td>\
             <td><a href=\"{href}#m_1\">{4}</a></td>\
             <td><a href=\"{href}#m_2\">{5}</a></td></tr>\n",
            escape(page),
            group_thousands(header.new_size),
            group_thousands(header.old_size),
            counts[0],
            counts[1],
            counts[2]
        ));
    }
    html.push_str("</table>\n</p>\n");
    if options.output_png {
        html.push_str("<p class=\"wzf\">이미지 파일을 함께 만들었다(-OutputPng).</p>\n");
    }
    html.push_str("</body>\n</html>\n");
    html
}

fn options_line(options: &ReportOptions) -> String {
    let mut parts: Vec<String> = Vec::new();
    if options.output_png {
        parts.push("-OutputPng".to_owned());
    }
    if options.output_added_img {
        parts.push("-OutputAddedImg".to_owned());
    }
    if options.output_removed_img {
        parts.push("-OutputRemovedImg".to_owned());
    }
    parts.push(format!("-PngComparison {:?}", options.png));
    if options.resolve_png_link {
        parts.push("-ResolvePngLink".to_owned());
    }
    parts.join("<br/>")
}

#[derive(Debug, Default)]
struct Assets {
    files: Vec<ReportFile>,
    /// 같은 이름이 두 번 나오면 뒤에 숫자를 붙인다(원본은 덮어썼다 — 여기서는 잃지 않는다).
    used: std::collections::HashSet<String>,
}

impl Assets {
    fn push(&mut self, path: String, bytes: Vec<u8>) -> String {
        let mut candidate = path.clone();
        let mut index = 2;
        while !self.used.insert(candidate.clone()) {
            let (stem, ext) = match path.rsplit_once('.') {
                Some((stem, ext)) => (stem.to_owned(), format!(".{ext}")),
                None => (path.clone(), String::new()),
            };
            candidate = format!("{stem}-{index}{ext}");
            index += 1;
        }
        self.files.push(ReportFile {
            path: candidate.clone(),
            bytes,
        });
        candidate
    }
}

#[allow(clippy::too_many_arguments)]
fn page_html(
    content: &mut dyn ReportContent,
    header: &ReportHeader,
    options: &ReportOptions,
    page: &str,
    diffs: &[&Difference],
    counts: [usize; 3],
    assets: &mut Assets,
    warnings: &mut Vec<String>,
) -> String {
    let mut html = html_head(&format!(
        "{} {}←{}",
        page, header.new_version, header.old_version
    ));
    html.push_str("<p class=\"wzf\">\n<table>\n");
    html.push_str("<tr><th>&nbsp;</th><th>파일명</th><th>용량</th><th>버전</th></tr>\n");
    html.push_str(&format!(
        "<tr><td>신버전</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
        escape(&header.new_file_name),
        group_thousands(header.new_size),
        escape(&header.new_version)
    ));
    html.push_str(&format!(
        "<tr><td>구버전</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
        escape(&header.old_file_name),
        group_thousands(header.old_size),
        escape(&header.old_version)
    ));
    html.push_str(&format!(
        "<tr><td>현재시각</td><td colspan='3'>{}</td></tr>\n",
        escape(&header.timestamp)
    ));
    html.push_str(&format!(
        "<tr><td>옵션</td><td colspan='3'>{}</td></tr>\n",
        options_line(options)
    ));
    html.push_str("</table>\n</p>\n");

    // 목차 — 원본과 같은 앵커(`m_{행}_{번호}`).
    // 앵커 번호는 **본문에 실제로 표가 나오는 항목**만 센다. 이미지가 아닌 항목(폴더)까지
    // 세면 목차 링크가 본문과 어긋나 엉뚱한 표로 뛰거나 끊어진 링크가 된다.
    let mut toc = [String::new(), String::new(), String::new()];
    let mut counters = [0_usize; 3];
    for difference in diffs {
        let row = difference.kind.row();
        let linkable = difference.image
            && match difference.kind {
                DifferenceKind::Changed => true,
                DifferenceKind::Added => options.output_added_img,
                DifferenceKind::Removed => options.output_removed_img,
            };
        let label = escape(&difference.path);
        if linkable {
            toc[row].push_str(&format!(
                "<tr><td><a name=\"m_{row}_{n}\" href=\"#a_{row}_{n}\">{label}</a></td></tr>\n",
                n = counters[row]
            ));
            counters[row] += 1;
        } else {
            toc[row].push_str(&format!("<tr><td>{label}</td></tr>\n"));
        }
    }
    for row in 0..3 {
        let label = ["변경", "추가", "제거"][row];
        html.push_str(&format!(
            "<table class=\"lst{row}\">\n<tr><th><a name=\"m_{row}\">{label}:{}</a></th></tr>\n",
            counts[row]
        ));
        html.push_str(&toc[row]);
        html.push_str("</table>\n");
    }

    // 본문 — 변경된 이미지, (옵션) 추가·제거 이미지.
    let mut index = [0_usize; 3];
    for difference in diffs {
        if content.cancelled() {
            warnings.push("사용자가 리포트 생성을 취소했다".to_owned());
            break;
        }
        match difference.kind {
            DifferenceKind::Changed if difference.image => {
                let anchor = format!("a_0_{}", index[0]);
                let menu = format!("m_0_{}", index[0]);
                index[0] += 1;
                match content.compare_image(&difference.path) {
                    Ok(result) => {
                        warnings.extend(result.errors.iter().cloned());
                        write_image_diff_table(
                            &mut html,
                            content,
                            options,
                            page,
                            &difference.path,
                            &anchor,
                            &menu,
                            &result.differences,
                            assets,
                            warnings,
                        );
                    }
                    Err(error) => {
                        warnings.push(format!("{}: {error}", difference.path));
                        html.push_str(&format!(
                            "<table class=\"img\"><tr><th><a name=\"{anchor}\">{}</a></th></tr>\
                             <tr><td>이미지를 열지 못했다: {}</td></tr></table>\n",
                            escape(&difference.path),
                            escape(&error)
                        ));
                    }
                }
            }
            DifferenceKind::Added if options.output_added_img && difference.image => {
                let anchor = format!("a_1_{}", index[1]);
                let menu = format!("m_1_{}", index[1]);
                index[1] += 1;
                write_image_dump_table(
                    &mut html,
                    content,
                    options,
                    page,
                    &difference.path,
                    &anchor,
                    &menu,
                    Side::New,
                    assets,
                    warnings,
                );
            }
            DifferenceKind::Removed if options.output_removed_img && difference.image => {
                let anchor = format!("a_2_{}", index[2]);
                let menu = format!("m_2_{}", index[2]);
                index[2] += 1;
                write_image_dump_table(
                    &mut html,
                    content,
                    options,
                    page,
                    &difference.path,
                    &anchor,
                    &menu,
                    Side::Old,
                    assets,
                    warnings,
                );
            }
            _ => {}
        }
    }

    html.push_str("</body>\n</html>\n");
    html
}

#[allow(clippy::too_many_arguments)]
fn write_image_diff_table(
    html: &mut String,
    content: &mut dyn ReportContent,
    options: &ReportOptions,
    page: &str,
    image: &str,
    anchor: &str,
    menu: &str,
    diffs: &[Difference],
    assets: &mut Assets,
    warnings: &mut Vec<String>,
) {
    let mut counts = [0_usize; 3];
    let mut body = String::new();
    for difference in diffs {
        let row = difference.kind.row();
        counts[row] += 1;
        let at = NodeAddress::from_difference(difference);
        let new_html = match difference.kind {
            DifferenceKind::Removed => " ".to_owned(),
            _ => node_html(
                content,
                options,
                page,
                Some(image),
                Side::New,
                &at,
                "new",
                assets,
                warnings,
            ),
        };
        let old_html = match difference.kind {
            DifferenceKind::Added => " ".to_owned(),
            _ => node_html(
                content,
                options,
                page,
                Some(image),
                Side::Old,
                &at,
                "old",
                assets,
                warnings,
            ),
        };
        body.push_str(&format!(
            "<tr class=\"r{row}\"><td>{}</td><td>{new_html}</td><td>{old_html}</td></tr>\n",
            escape(&difference.path)
        ));
    }
    let no_change = if diffs.is_empty() { " noChange" } else { "" };
    html.push_str(&format!(
        "<table class=\"img{no_change}\">\n\
         <tr><th colspan=\"3\"><a name=\"{anchor}\">{}</a> 변경:{} 추가:{} 제거:{}</th></tr>\n",
        escape(image),
        counts[0],
        counts[1],
        counts[2]
    ));
    html.push_str(&body);
    html.push_str(&format!(
        "<tr><td colspan=\"3\"><a href=\"#{menu}\">돌아가기</a></td></tr>\n</table>\n"
    ));
}

#[allow(clippy::too_many_arguments)]
fn write_image_dump_table(
    html: &mut String,
    content: &mut dyn ReportContent,
    options: &ReportOptions,
    page: &str,
    image: &str,
    anchor: &str,
    menu: &str,
    side: Side,
    assets: &mut Assets,
    warnings: &mut Vec<String>,
) {
    let row = match side {
        Side::New => 1,
        Side::Old => 2,
    };
    let mut body = String::new();
    let mut stack: Vec<NodeAddress> = push_children(
        content.node_children(Some(image), side, &NodeAddress::root()),
        &NodeAddress::root(),
    );
    let mut guard = 0_usize;
    while let Some(at) = stack.pop() {
        guard += 1;
        if guard > 2_000_000 {
            warnings.push(format!("{image}: 노드 표 상한(200만)에 닿아 잘랐다"));
            break;
        }
        if content.cancelled() {
            break;
        }
        let value = node_html(
            content,
            options,
            page,
            Some(image),
            side,
            &at,
            if row == 1 { "new" } else { "old" },
            assets,
            warnings,
        );
        body.push_str(&format!(
            "<tr class=\"r{row}\"><td>{}</td><td>{value}</td></tr>\n",
            escape(&at.path)
        ));
        let children = content.node_children(Some(image), side, &at);
        stack.extend(push_children(children, &at));
    }
    html.push_str(&format!(
        "<table class=\"img\">\n<tr><th colspan=\"2\"><a name=\"{anchor}\">{}</a></th></tr>\n",
        escape(image)
    ));
    html.push_str(&body);
    html.push_str(&format!(
        "<tr><td colspan=\"2\"><a href=\"#{menu}\">돌아가기</a></td></tr>\n</table>\n"
    ));
}

/// 자식 이름 목록을 자식 주소 목록으로(같은 이름의 N번째를 구분하고, 스택에 넣기 쉽게 역순).
fn push_children(names: Vec<String>, parent: &NodeAddress) -> Vec<NodeAddress> {
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut children: Vec<NodeAddress> = Vec::with_capacity(names.len());
    for name in names {
        let occurrence = {
            let count = seen.entry(name.clone()).or_insert(0);
            let index = *count;
            *count += 1;
            index
        };
        children.push(parent.child(&name, occurrence));
    }
    children.reverse();
    children
}

/// 노드 값 하나를 원본 `OutputNodeValue`처럼 HTML로 쓴다.
#[allow(clippy::too_many_arguments)]
fn node_html(
    content: &mut dyn ReportContent,
    options: &ReportOptions,
    page: &str,
    image: Option<&str>,
    side: Side,
    at: &NodeAddress,
    column: &str,
    assets: &mut Assets,
    warnings: &mut Vec<String>,
) -> String {
    if let Some((url, linked, linked_png)) = content.linked_value(image, side, at) {
        let inner = render_value(
            content, options, page, image, side, at, column, &linked, linked_png, assets, warnings,
        );
        return format!(
            "(link) {} <span title=\"{}\">({})</span>",
            inner,
            escape(&url),
            escape(&url)
        );
    }
    let Some(value) = content.node_value(image, side, at) else {
        return " ".to_owned();
    };
    let png = if matches!(value, NodeValue::Canvas(_)) && options.output_png {
        content.canvas_png(image, side, at)
    } else {
        None
    };
    render_value(
        content, options, page, image, side, at, column, &value, png, assets, warnings,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_value(
    content: &mut dyn ReportContent,
    options: &ReportOptions,
    page: &str,
    image: Option<&str>,
    side: Side,
    at: &NodeAddress,
    column: &str,
    value: &NodeValue,
    png: Option<Vec<u8>>,
    assets: &mut Assets,
    warnings: &mut Vec<String>,
) -> String {
    match value {
        NodeValue::Canvas(canvas) => {
            if !options.output_png {
                return escape(&canvas.summary());
            }
            let Some(bytes) = png else {
                warnings.push(format!("{}: 캔버스 PNG를 만들지 못했다", at.path));
                return escape(&canvas.summary());
            };
            let file = asset_name(options, image, &at.path, column, "png");
            let relative = asset_relative(page, image, &at.path, &file);
            let written = assets.push(relative, bytes);
            format!("<img src=\"{}\" />", escape(&url_encode_path(&written)))
        }
        NodeValue::Sound { ms, .. } => {
            if !options.output_png {
                return format!("오디오 {ms}ms");
            }
            let file = asset_name(options, image, &at.path, column, "mp3");
            let relative = format!("{page}_files/{file}");
            match content.sound_bytes(image, side, at) {
                Some(bytes) => {
                    let written = assets.push(relative, bytes);
                    format!(
                        "<audio controls src=\"{}\" type=\"audio/mpeg\">오디오 {ms}ms\n</audio>",
                        escape(&url_encode_path(&written))
                    )
                }
                None => format!("오디오 {ms}ms (내보내지 못했다)"),
            }
        }
        NodeValue::Uol(url) => format!("(uol) {}", escape(url)),
        NodeValue::Vector { x, y } => escape(&format!("({x}, {y})")),
        NodeValue::Convex(points) => escape(&format!(
            "convex {}",
            points
                .iter()
                .map(|(x, y)| format!("({x},{y})"))
                .collect::<Vec<_>>()
                .join(" ")
        )),
        NodeValue::RawData(length) => format!("rawdata {length} bytes"),
        NodeValue::Video(length) => format!("video {length} bytes"),
        NodeValue::Image { .. } | NodeValue::MsImage { .. } => "(img)".to_owned(),
        // 원시 `<dir>`/`<null>`은 브라우저가 미지의 태그로 삼켜 빈 칸이 된다 — 이스케이프한다.
        NodeValue::Dir => escape("<dir>"),
        NodeValue::Null => escape("<null>"),
        other => format!(
            "<span title=\"{}\">{}</span>",
            clr_type_name(other),
            escape(&plain_text(other))
        ),
    }
}

fn clr_type_name(value: &NodeValue) -> &'static str {
    match value {
        NodeValue::Short(_) => "Int16",
        NodeValue::Int(_) => "Int32",
        NodeValue::UInt(_) => "UInt32",
        NodeValue::Long(_) => "Int64",
        NodeValue::Bool(_) => "Boolean",
        NodeValue::Float(_) => "Single",
        NodeValue::Double(_) => "Double",
        NodeValue::String(_) => "String",
        NodeValue::Lua(_) => "String",
        NodeValue::Raw(_) => "Byte[]",
        NodeValue::File { .. } => "Wz_File",
        _ => "",
    }
}

fn plain_text(value: &NodeValue) -> String {
    match value {
        // 원본 `Convert.ToString(string)`은 따옴표를 붙이지 않는다.
        NodeValue::String(text) | NodeValue::Uol(text) => text.clone(),
        NodeValue::Bool(v) => if *v { "True" } else { "False" }.to_owned(),
        NodeValue::Float(v) => format_general(*v as f64, 7),
        NodeValue::Double(v) => format_general(*v, 15),
        other => other.summary(),
    }
}

/// .NET `ToString()`(G 포맷)에 가까운 부동소수 표기.
///
/// .NET Framework의 기본값은 `Single` 7자리, `Double` 15자리 유효숫자다.
#[must_use]
pub fn format_general(value: f64, digits: usize) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Infinity"
        } else {
            "Infinity"
        }
        .to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    // .NET `G` 포맷: 지수가 -4 미만이거나 `digits` 이상이면 지수 표기다
    // (G7의 `1e-5` → `1E-05`, G7의 `1e-4` → `0.0001`).
    let exponent = value.abs().log10().floor() as i32;
    if exponent < -4 || exponent >= digits as i32 {
        // `1.000000e-5` → `1E-05` — 가수 끝의 0을 지우고 지수를 두 자리로 맞춘다.
        let formatted = format!("{value:.*e}", digits.saturating_sub(1));
        return match formatted.split_once('e') {
            Some((mantissa, exponent)) => {
                let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
                let exponent: i32 = exponent.parse().unwrap_or(0);
                let sign = if exponent < 0 { '-' } else { '+' };
                format!("{mantissa}E{sign}{:02}", exponent.abs())
            }
            None => formatted,
        };
    }
    let decimals = (digits as i32 - 1 - exponent).max(0) as usize;
    let mut text = format!("{value:.decimals$}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

/// 페이지 에셋의 상대 경로 — `_Canvas`는 이미지 경로 쪽에 있다
/// (`Character/Cap/_Canvas/01000000.img/info/icon`).
fn asset_relative(page: &str, image: Option<&str>, path: &str, file: &str) -> String {
    let is_canvas =
        image.is_some_and(|image| image.contains("_Canvas")) || path.contains("_Canvas");
    if is_canvas {
        format!("{page}_files/_Canvas/{file}")
    } else {
        format!("{page}_files/{file}")
    }
}

/// 에셋 파일 이름 — **이미지 경로까지 포함한 전체 경로**를 쓴다(원본 `fullPath`).
///
/// 이미지 내부 경로(`info/icon`)만 쓰면 서로 다른 이미지의 같은 이름이 모두 충돌해 `-2`, `-3`이
/// 붙고(MD5 정책에서는 같은 해시), `_Canvas` 하위 폴더 분기도 판단할 수 없다.
fn asset_name(
    options: &ReportOptions,
    image: Option<&str>,
    path: &str,
    column: &str,
    extension: &str,
) -> String {
    let base = match image {
        Some(image) if !image.is_empty() && !path.is_empty() => format!("{image}/{path}"),
        Some(image) => image.to_owned(),
        None => path.to_owned(),
    }
    .replace('/', ".");
    let suffix = format!("_{column}.{extension}");
    let hashed = |name: &str| format!("{}{suffix}", md5::hex(name.as_bytes()));
    match options.asset_policy {
        AssetPolicy::Hash => hashed(&base),
        AssetPolicy::Path => {
            let sanitized = sanitize_file_name(&base);
            if sanitized.len() + suffix.len() > 255 {
                hashed(&base)
            } else {
                format!("{sanitized}{suffix}")
            }
        }
    }
}

fn sanitize_file_name(name: &str) -> String {
    name.chars()
        .map(|ch| match ch {
            // 원본 `Path.GetInvalidFileNameChars()`와 같은 집합 — 제어 문자(C0)까지 바꾼다.
            // 빠뜨리면 `fs::write`가 실패해 리포트 전체가 중간에 서 버린다. `/`는 경로 구분자라
            // 파일 이름에 남기면 하위 폴더·상위 경로가 된다.
            '\u{0}'..='\u{1F}' | '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            other => other,
        })
        .collect()
}

/// URL 경로 하나를 퍼센트 인코딩한다(`#`, `%`, 공백이 `href`/`src`에서 잘리지 않게).
///
/// `/`는 구분자로 남긴다. HTML 속성 이스케이프는 따로 `escape`가 한다.
#[must_use]
pub fn url_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// HTML 텍스트·속성 이스케이프.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// 캔버스 RGBA8을 PNG로 인코드한다(리포트 `ReportContent` 구현 도우미).
///
/// # Errors
///
/// [`encode_rgba8`]와 같은 이유로 실패한다.
pub fn canvas_png_bytes(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, crate::PngError> {
    encode_rgba8(width, height, rgba)
}

/// 캔버스 값 요약(테스트·앱 표시용).
#[must_use]
pub fn canvas_summary(canvas: &CanvasValue) -> String {
    canvas.summary()
}

#[cfg(test)]
mod tests {
    use super::{
        AssetPolicy, ColorTable, ReportHeader, ReportOptions, color_hex, escape, format_general,
        group_thousands, sanitize_file_name,
    };

    #[test]
    fn thousands_grouping_matches_dotnet_n0() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(1000), "1,000");
        assert_eq!(group_thousands(1_234_567), "1,234,567");
        assert_eq!(ReportHeader::grouped_size(305), "305");
    }

    #[test]
    fn html_escape_covers_markup_characters() {
        assert_eq!(
            escape("a<b&\"c\"'d'>"),
            "a&lt;b&amp;&quot;c&quot;&#39;d&#39;&gt;"
        );
    }

    #[test]
    fn file_names_drop_registry_invalid_characters() {
        assert_eq!(
            sanitize_file_name("a:b*c?d\"e<f>g|h\\i"),
            "a_b_c_d_e_f_g_h_i"
        );
        // `/`는 경로 구분자라 파일 이름에 남기지 않는다(하위 폴더·상위 경로가 된다).
        assert_eq!(
            sanitize_file_name("Cap_files/icon_new.png"),
            "Cap_files_icon_new.png"
        );
        // 제어 문자(C0)도 원본 `GetInvalidFileNameChars()`처럼 바꾼다 — 남기면 파일 쓰기가 실패한다.
        assert_eq!(
            sanitize_file_name("a\u{1}b\u{1F}c\u{7F}d\te"),
            "a_b_c\u{7F}d_e"
        );
    }

    #[test]
    fn hash_policy_md5_names_are_32_hex_characters() {
        let options = ReportOptions {
            asset_policy: AssetPolicy::Hash,
            ..ReportOptions::default()
        };
        let name = super::asset_name(&options, None, "info/icon", "new", "png");
        assert_eq!(name.len(), 32 + "_new.png".len());
        assert!(name.ends_with("_new.png"));
        assert!(name[..32].chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    #[test]
    fn long_paths_fall_back_to_hashed_names() {
        let options = ReportOptions::default();
        let long = "a".repeat(300);
        let name = super::asset_name(&options, None, &long, "old", "png");
        assert_eq!(name.len(), 32 + "_old.png".len());
    }

    #[test]
    fn asset_names_include_the_image_path_and_percent_encode_urls() {
        let options = ReportOptions::default();
        let a = super::asset_name(
            &options,
            Some("Character/Cap/_Canvas/01000000.img"),
            "info/icon",
            "new",
            "png",
        );
        let b = super::asset_name(
            &options,
            Some("Character/Cap/_Canvas/01000001.img"),
            "info/icon",
            "new",
            "png",
        );
        // 두 이미지의 같은 내부 경로가 하나의 이름으로 부딪히지 않는다.
        assert_ne!(a, b, "이미지 경로가 파일 이름에 들어가야 한다");
        assert!(a.contains("01000000.img"), "{a}");
        // 해시 정책에서도 이미지가 다르면 해시가 다르다.
        let hashed = ReportOptions {
            asset_policy: AssetPolicy::Hash,
            ..ReportOptions::default()
        };
        assert_ne!(
            super::asset_name(&hashed, Some("A/x.img"), "info/icon", "new", "png"),
            super::asset_name(&hashed, Some("B/x.img"), "info/icon", "new", "png")
        );
        // `_Canvas` 하위 폴더 분기는 이미지 경로로 판단한다.
        assert!(
            super::asset_relative(
                "Cap",
                Some("Character/Cap/_Canvas/01000000.img"),
                "info/icon",
                &a
            )
            .starts_with("Cap_files/_Canvas/")
        );
        // `#`·공백은 URL에서 프래그먼트/문자가 끊긴다 — 퍼센트 인코딩.
        assert_eq!(
            super::url_encode_path("Cap_files/info.a#1_new.png"),
            "Cap_files/info.a%231_new.png"
        );
        assert_eq!(
            super::url_encode_path("Cap_files/a b.png"),
            "Cap_files/a%20b.png"
        );
    }

    #[test]
    fn page_names_cannot_escape_the_output_folder() {
        for title in ["../escaped_page", "..", ".", "a/b", "a\\b", ""] {
            // `.wz`가 없는 경로면 제목이 페이지 이름이 된다.
            let name = super::page_name("", title);
            assert!(
                !name.contains('/') && !name.contains('\\'),
                "{title} → {name}"
            );
            assert!(name != "." && name != "..", "{title} → {name}");
            assert!(!name.is_empty(), "{title} → {name}");
        }
        assert_eq!(super::page_name("Character.wz/x.img", "무시"), "Character");
        assert_eq!(super::page_name("", ".."), "report");
    }

    #[test]
    fn stylesheet_uses_the_nine_configured_colors() {
        let css = ColorTable::default().stylesheet();
        assert!(css.contains("background-color:#FFFFFF"));
        assert!(css.contains("table.img tr.r0 { background-color:#FFF4C4"));
        assert!(css.contains("table.img tr.r1 { background-color:#EBF2F8"));
        assert!(css.contains("table.img.noChange { display:none; }"));
        assert_eq!(color_hex(0, 0, 255), "#0000FF");
    }

    #[test]
    fn general_float_formatting_follows_dotnet() {
        assert_eq!(format_general(1.5, 7), "1.5");
        assert_eq!(format_general(0.1, 7), "0.1");
        assert_eq!(format_general(2.0, 7), "2");
        assert_eq!(format_general(0.0, 7), "0");
        assert_eq!(format_general(-0.0, 7), "-0");
        assert_eq!(format_general(f64::NAN, 7), "NaN");
        assert_eq!(format_general(f64::INFINITY, 7), "Infinity");
        // 지수 표기(`1.5E+20`).
        assert_eq!(format_general(1.5e20, 7), "1.5E+20");
        // .NET G7은 지수가 -4 미만이면 지수 표기다(`1e-5` → `1E-05`, `1e-4` → `0.0001`).
        assert_eq!(format_general(1e-5, 7), "1E-05");
        assert_eq!(format_general(1e-4, 7), "0.0001");
        assert_eq!(format_general(123456789.0, 7), "1.234568E+08");
    }
}
