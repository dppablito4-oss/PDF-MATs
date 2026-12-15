use super::error::PrintError;
use super::imposition::decoded_contents;
use super::settings::{
    Binding, BookletSubset, Layout, MAX_BOOKLET_GUTTER, MAX_GRID, MAX_GRID_GAP, MAX_POSTER_SHEETS, Orientation, PAPERS, PageOrder, PosterSizing,
    Settings, SizeMode,
};
use super::{DecodeBudget, Dict, Document, Matrix, Object};

mod composition;

/// The CUPS job option that keeps landscape sheets landscape (`orientation-requested` 4).
///
/// The print-ready PDF's sheets are already laid out on their paper, but the paper is named
/// portrait (`Letter`), and without this option CUPS leaves a landscape sheet unrotated and
/// shrinks it into the portrait paper instead of turning it to fill it (#2713). It is a property
/// of the whole job, so it is given only when *every* sheet is landscape; a job that mixes
/// orientations is left to the spooler, as portrait sheets would be turned wrongly.
pub fn cups_orientation(sheets: &[Sheet]) -> Option<(String, String)> {
    let landscape = !sheets.is_empty() && sheets.iter().all(|s| s.size.0 > s.size.1);
    landscape.then(|| ("orientation-requested".to_string(), "4".to_string()))
}

/// Add [`cups_orientation`] to a CUPS job's `options`, for the Print dialog's jobs and
/// `doc_print`'s alike, unless they already name an orientation (a driver choice, or one a
/// caller passed, in any case: CUPS reads option names without regard to case): `lp` must not be
/// given the option twice. Nothing on Windows, whose print ticket sets each sheet's orientation
/// itself.
pub fn add_cups_orientation(options: &mut Vec<(String, String)>, sheets: &[Sheet]) {
    if cfg!(windows) || options.iter().any(|(k, _)| k.eq_ignore_ascii_case("orientation-requested")) {
        return;
    }
    options.extend(cups_orientation(sheets));
}

/// Whether most of page `index`'s text runs bottom-to-top as the page displays (a label laid
/// sideways on a letter or A4 sheet), counting each text-showing operator once; form XObjects
/// are followed a few levels deep.
pub fn text_reads_up(doc: &Document, index: usize) -> bool {
    texts_read_up(doc, &[index]).first().copied().unwrap_or(false)
}

/// [`text_reads_up`] for each of `indices`, reading the page tree once: once per page, the
/// whole tree would be walked for every page asked about.
pub fn texts_read_up(doc: &Document, indices: &[usize]) -> Vec<bool> {
    let pages = pdfcraft_model::pages(doc);
    indices.iter().map(|&i| pages.get(i).is_some_and(|page| page_reads_up(doc, page))).collect()
}

fn page_reads_up(doc: &Document, page: &pdfcraft_model::Page) -> bool {
    let to_display = Matrix(page.view_matrix(doc)).invert().unwrap_or_default();
    let res = page.dict.get(b"Resources").and_then(|r| doc.resolve(r).as_dict().cloned()).unwrap_or_default();
    let mut score = 0i64;
    let mut budget = DecodeBudget::page();
    // Content past the budget is left out: the answer is a guess from the text read so far.
    let data = decoded_contents(doc, &page.dict, &mut budget).unwrap_or_default();
    text_direction(doc, &data, &res, to_display, 0, &mut score, &mut budget);
    score > 0
}

pub(crate) fn text_direction(doc: &Document, data: &[u8], res: &Dict, base: Matrix, depth: usize, score: &mut i64, budget: &mut DecodeBudget) {
    let (mut ctm, mut tm, mut stack) = (base, Matrix::IDENTITY, Vec::new());
    // One operator at a time: only the running score is kept, never the stream's operators.
    for op in pdfcraft_content::ops(data) {
        match op.op.as_slice() {
            // Bounded like the renderer's graphics-state stack: deeper saves are ignored.
            b"q" if stack.len() < 256 => stack.push(ctm),
            b"Q" => ctm = stack.pop().unwrap_or(base),
            b"cm" => ctm = Matrix::from_operands(&op.operands).unwrap_or_default().then(&ctm),
            b"BT" => tm = Matrix::IDENTITY,
            b"Tm" => tm = Matrix::from_operands(&op.operands).unwrap_or_default(),
            b"Tj" | b"TJ" | b"'" | b"\"" => {
                let [a, b, ..] = tm.then(&ctm).0;
                *score += i64::from(b > a.abs()) - i64::from(-b > a.abs());
            }
            b"Do" if depth < 4 => {
                let Some(name) = op.name(0) else { continue };
                let Some(xobj) = res.get(b"XObject").and_then(|x| doc.resolve(x).as_dict().and_then(|x| x.get(name).cloned())) else { continue };
                let Object::Stream(form) = &*doc.resolve(&xobj) else { continue };
                if form.dict.get(b"Subtype").and_then(|s| doc.resolve(s).as_name().map(<[u8]>::to_vec)).as_deref() != Some(b"Form".as_slice()) {
                    continue;
                }
                // The visit is paid for before anything else is read, and the form's resources
                // (or the inherited ones) are borrowed, not copied for each invocation.
                if !budget.enter_form() {
                    continue;
                }
                let m = form.dict.get(b"Matrix").and_then(|m| doc.resolve(m).as_array().and_then(|a| Matrix::from_operands(a))).unwrap_or_default();
                let own = form.dict.get(b"Resources").map(|r| doc.resolve(r));
                let inner = own.as_deref().and_then(Object::as_dict).unwrap_or(res);
                if let Ok(body) = budget.decode(form) {
                    text_direction(doc, &body, inner, m.then(&ctm), depth + 1, score, budget);
                }
            }
            _ => {}
        }
    }
}

/// Margin kept around a label: thermal heads miss the very edge, and many 4×6 drivers feed
/// 100 × 150 mm (283 × 425 pt), a little short of the 288 × 432 pt sheet.
pub const LABEL_MARGIN: f64 = 8.0;

/// Place `crop` (display space) of `page` centred in `cell`, scaled by `s` and turned by
/// `quarter` quarter turns counter-clockwise (0–3).
fn place_crop(page: usize, crop: [f64; 4], cell: [f64; 4], s: f64, quarter: u8) -> Placement {
    let (w, h) = (crop[2] - crop[0], crop[3] - crop[1]);
    let (pw, ph) = if quarter % 2 == 1 { (h * s, w * s) } else { (w * s, h * s) };
    let (x, y) = (cell[0] + (cell[2] - cell[0] - pw) / 2.0, cell[1] + (cell[3] - cell[1] - ph) / 2.0);
    let [a, b, c, d, e, f] = match quarter % 4 {
        0 => [s, 0.0, 0.0, s, x, y],
        1 => [0.0, s, -s, 0.0, x + pw, y],
        2 => [-s, 0.0, 0.0, -s, x + pw, y + ph],
        _ => [0.0, -s, s, 0.0, x, y + ph],
    };
    // Move the crop's corner to the origin first.
    Placement { page, matrix: Matrix([a, b, c, d, e - a * crop[0] - c * crop[1], f - b * crop[0] - d * crop[1]]), clip: crop }
}

/// Match a displayed PDF page to a standard sheet, independent of orientation.
/// Half a point allows rounded metric PDF dimensions without confusing distinct sizes.
pub fn matching_paper(size: (f64, f64)) -> Option<usize> {
    if !size.0.is_finite() || !size.1.is_finite() {
        return None;
    }
    let size = (size.0.min(size.1), size.0.max(size.1));
    PAPERS.iter().position(|(_, p)| (p.0 - size.0).abs() <= 0.5 && (p.1 - size.1).abs() <= 0.5)
}

/// The unprintable margin assumed around the sheet for Fit, Multiple and Booklet.
pub const MARGIN: f64 = 18.0;

/// One page as placed on a sheet: the source page, the matrix from its *display space* to the
/// sheet, and the visible part of it in display space (clipping).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub page: usize,
    pub matrix: Matrix,
    pub clip: [f64; 4],
}

/// Where a Poster sheet sits in its source page's tile grid, derived from the same `layout`
/// geometry as the tile's placement so preview overview and output always agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PosterTile {
    /// Source page index (0-based) this poster belongs to.
    pub page: usize,
    /// 0-based tile column and row (left to right, top to bottom).
    pub col: usize,
    pub row: usize,
    /// Total columns and rows in this source page's poster grid.
    pub cols: usize,
    pub rows: usize,
    /// Total printable mosaic area `(width, height)` in points.
    pub mosaic_size: (f64, f64),
    /// Printable area `(width, height)` of one tile sheet, in points.
    pub tile_size: (f64, f64),
    /// Shared overlap between adjacent tiles, in points.
    pub overlap: f64,
    /// Placed poster bounds `[x0, y0, x1, y1]` inside mosaic space (origin at bottom-left, y up).
    pub content_rect: [f64; 4],
    /// Whether the entire poster was rotated 90° counter-clockwise.
    pub rotated: bool,
}

/// One output sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub size: (f64, f64),
    pub placed: Vec<Placement>,
    /// Page borders (Multiple) and cut marks (Poster), in sheet space: rectangles and lines.
    pub borders: Vec<[f64; 4]>,
    pub lines: Vec<[f64; 4]>,
    /// Poster grid position and mosaic geometry when this sheet comes from [`Layout::Poster`].
    pub poster: Option<PosterTile>,
}

fn oriented(paper: (f64, f64), o: Orientation, landscape_wanted: bool) -> (f64, f64) {
    let (w, h) = (paper.0.min(paper.1), paper.0.max(paper.1));
    match o {
        Orientation::Portrait => (w, h),
        Orientation::Landscape => (h, w),
        Orientation::Auto => {
            if landscape_wanted {
                (h, w)
            } else {
                (w, h)
            }
        }
    }
}

/// Place a page of display size `(dw, dh)` inside `cell` (sheet space), scaled by `s`
/// (centred), optionally rotated 90° (counter-clockwise).
fn place_in(page: usize, (dw, dh): (f64, f64), cell: [f64; 4], s: f64, rotate: bool) -> Placement {
    let (cw, ch) = (cell[2] - cell[0], cell[3] - cell[1]);
    let (pw, ph) = if rotate { (dh * s, dw * s) } else { (dw * s, dh * s) };
    let (x, y) = (cell[0] + (cw - pw) / 2.0, cell[1] + (ch - ph) / 2.0);
    let matrix = if rotate { Matrix([0.0, s, -s, 0.0, x + pw, y]) } else { Matrix([s, 0.0, 0.0, s, x, y]) };
    Placement { page, matrix, clip: [0.0, 0.0, dw, dh] }
}

/// The most creep per sheet, in points. Paper adds a fraction of a point per sheet; more is a mistake.
pub const MAX_CREEP: f64 = 10.0;

/// `placed` moved `shift` points across the sheet (positive is rightward) and clipped at the fold
/// at `fold`, so a page moved toward it never prints on the facing page.
fn creep_toward_fold(mut placed: Placement, shift: f64, fold: f64, s: f64, rotated: bool) -> Placement {
    if shift == 0.0 || s <= 0.0 {
        return placed;
    }
    placed.matrix.0[4] += shift;
    let e = placed.matrix.0[4];
    if rotated {
        // Rotated 90° CCW: sheet x = e - s * y.
        let at_fold = (e - fold) / s;
        if shift > 0.0 {
            placed.clip[1] = placed.clip[1].max(at_fold);
        } else {
            placed.clip[3] = placed.clip[3].min(at_fold);
        }
    } else {
        let at_fold = (fold - e) / s;
        if shift > 0.0 {
            placed.clip[2] = placed.clip[2].min(at_fold);
        } else {
            placed.clip[0] = placed.clip[0].max(at_fold);
        }
    }
    placed
}

fn fit_scale((dw, dh): (f64, f64), (cw, ch): (f64, f64)) -> f64 {
    if dw <= 0.0 || dh <= 0.0 { 1.0 } else { (cw / dw).min(ch / dh) }
}

/// Whether turning a page of display size `(dw, dh)` by 90° strictly improves how much of its
/// assigned box `(cw, ch)` it fills while preserving aspect ratio.
fn should_auto_rotate((dw, dh): (f64, f64), (cw, ch): (f64, f64)) -> bool {
    if !(dw.is_finite() && dh.is_finite() && cw.is_finite() && ch.is_finite() && dw > 0.0 && dh > 0.0 && cw > 0.0 && ch > 0.0) {
        return false;
    }
    if (dw - dh).abs() <= 1.0 || (cw - ch).abs() <= 1.0 {
        return false;
    }
    fit_scale((dh, dw), (cw, ch)) > fit_scale((dw, dh), (cw, ch)) * (1.0 + 1e-6)
}

/// A selected area: one page, within it, printed as if it were a page of that size.
fn selected_area(sizes: &[(f64, f64)], pages: &[usize], settings: &Settings) -> Result<Option<[f64; 4]>, PrintError> {
    let Some(a) = settings.area else { return Ok(None) };
    if !matches!(settings.layout, Layout::Size { .. }) {
        return Err(PrintError::Invalid("an area prints with Fit, Actual size, Shrink or a custom scale".into()));
    }
    let refused = || PrintError::Invalid("the selected area is empty or not on one page".into());
    let [p] = pages else { return Err(refused()) };
    let d = sizes.get(*p).copied().ok_or_else(refused)?;
    // `min` and `max` pass over NaN, which would make an all-NaN area the whole page.
    if a.iter().any(|v| !v.is_finite()) {
        return Err(refused());
    }
    // Cut to the page; what is left must be a point wide.
    let [x0, y0, x1, y1] = [a[0].min(a[2]).max(0.0), a[1].min(a[3]).max(0.0), a[0].max(a[2]).min(d.0), a[1].max(a[3]).min(d.1)];
    if !(x1 - x0 >= 1.0 && y1 - y0 >= 1.0) {
        return Err(refused());
    }
    Ok(Some([x0, y0, x1, y1]))
}

/// One sheet per page (or per selected area), scaled by `mode`.
fn layout_size(
    sizes: &[(f64, f64)],
    pages: &[usize],
    settings: &Settings,
    mode: SizeMode,
    auto_rotate: bool,
    area: Option<[f64; 4]>,
) -> Result<Vec<Sheet>, PrintError> {
    let mut sheets = Vec::new();
    for &p in pages {
        let d = area.map_or(sizes[p], |a| (a[2] - a[0], a[3] - a[1]));
        let size = oriented(settings.paper, settings.orientation, d.0 > d.1);
        let box_size = (size.0 - 2.0 * MARGIN, size.1 - 2.0 * MARGIN);
        let rotate = auto_rotate && should_auto_rotate(d, box_size);
        let fit = fit_scale(if rotate { (d.1, d.0) } else { d }, box_size);
        let s = match mode {
            SizeMode::Fit => fit,
            SizeMode::Actual => 1.0,
            SizeMode::Shrink => fit.min(1.0),
            SizeMode::Custom(pct) if pct.is_finite() && pct > 0.0 => pct / 100.0,
            SizeMode::Custom(_) => return Err(PrintError::Invalid("the scale must be more than 0%".into())),
        };
        let sheet = [0.0, 0.0, size.0, size.1];
        // An area is placed as a page of its size would be, and clipped to it.
        let placed = match area {
            Some(a) => place_crop(p, a, sheet, s, u8::from(rotate)),
            None => place_in(p, d, sheet, s, rotate),
        };
        sheets.push(Sheet { size, placed: vec![placed], ..Sheet::default() });
    }
    Ok(sheets)
}

fn poster_tile_count(span: f64, step: f64, overlap: f64) -> Option<usize> {
    let raw = ((span - overlap) / step).ceil().max(1.0);
    if !raw.is_finite() || raw > MAX_POSTER_SHEETS as f64 {
        return None;
    }
    Some(raw as usize)
}

fn poster_mosaic_area(nx: usize, ny: usize, tw: f64, th: f64, stepx: f64, stepy: f64) -> f64 {
    let w = (nx.saturating_sub(1) as f64) * stepx + tw;
    let h = (ny.saturating_sub(1) as f64) * stepy + th;
    w * h
}

/// Lay out the sheets for `settings` given each source page's display size.
pub fn layout(sizes: &[(f64, f64)], settings: &Settings) -> Result<Vec<Sheet>, PrintError> {
    let pages: Vec<usize> = settings.pages.iter().copied().filter(|p| *p < sizes.len()).collect();
    if pages.is_empty() {
        return Err(PrintError::NoPages);
    }
    let paper = settings.paper;
    if !(paper.0 >= 72.0 && paper.1 >= 72.0 && paper.0.is_finite() && paper.1.is_finite()) {
        return Err(PrintError::Invalid("invalid paper size".into()));
    }
    let area = selected_area(sizes, &pages, settings)?;
    match settings.layout {
        Layout::Size { mode, auto_rotate } => layout_size(sizes, &pages, settings, mode, auto_rotate, area),
        Layout::Label { flip } => {
            if pages.iter().any(|&p| {
                let (w, h) = sizes[p];
                !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0
            }) {
                return Err(PrintError::Invalid("A source page has an invalid size.".into()));
            }
            Ok(layout_labels(sizes, &pages, paper, settings.orientation, settings, flip))
        }
        Layout::IdCard { enlarged, swap_faces } => {
            // ID cards always lay out on a vertical sheet even when coming from landscape modes.
            let size = oriented(paper, Orientation::Portrait, false);
            composition::id_cards(sizes, &pages, size, enlarged, swap_faces)
        }
        Layout::Repeat { width, height, copies } => {
            let size = oriented(paper, settings.orientation, false);
            composition::repeat(sizes, &pages, size, (width, height), copies)
        }
        Layout::Multiple { cols, rows, per_sheet, order, border, auto_rotate, custom, gap } => {
            layout_multiple(sizes, &pages, settings, MultipleSpec { cols, rows, per_sheet, order, border, auto_rotate, custom, gap })
        }
        Layout::Booklet { subset, binding, creep, gutter, auto_rotate } => {
            layout_booklet(sizes, &pages, paper, BookletSpec { subset, binding, creep, gutter, auto_rotate })
        }
        Layout::Poster { sizing, overlap, cut_marks, auto_rotate } => {
            layout_poster(sizes, &pages, settings, PosterSpec { sizing, overlap, cut_marks, auto_rotate })
        }
    }
}

struct MultipleSpec {
    cols: usize,
    rows: usize,
    per_sheet: usize,
    order: PageOrder,
    border: bool,
    auto_rotate: bool,
    custom: bool,
    gap: f64,
}

fn layout_multiple(sizes: &[(f64, f64)], pages: &[usize], settings: &Settings, spec: MultipleSpec) -> Result<Vec<Sheet>, PrintError> {
    let MultipleSpec { cols, rows, per_sheet, order, border, auto_rotate, custom, gap } = spec;
    let (paper, orientation) = (settings.paper, settings.orientation);
    if !(gap.is_finite() && (0.0..=MAX_GRID_GAP).contains(&gap)) {
        return Err(PrintError::Invalid("invalid page grid spacing".into()));
    }
    // A predefined count has at most 16 × 16 cells; a custom grid up to 99 each way.
    let fits = if custom { cols <= MAX_GRID && rows <= MAX_GRID } else { cols.checked_mul(rows).is_some_and(|n| n <= 256) };
    let cells = cols.checked_mul(rows).filter(|&n| n > 0 && fits);
    let Some(cells) = cells else {
        return Err(PrintError::Invalid("invalid number of pages per sheet".into()));
    };
    // The grid can have more cells than the pages asked for on each sheet; the rest stay blank.
    let per_sheet = per_sheet.min(cells);
    if per_sheet == 0 {
        return Err(PrintError::Invalid("invalid number of pages per sheet".into()));
    }
    // A grid with more columns than rows wants a landscape sheet, and the reverse.
    let first = pages.first().and_then(|&p| sizes.get(p)).copied().ok_or(PrintError::NoPages)?;
    let page_landscape = first.0 > first.1;
    let (gc, gr, sheet_landscape) = if custom {
        // A custom grid is laid out as given, on the sheet as chosen (Auto: portrait).
        (cols, rows, false)
    } else if cols == rows {
        (cols, rows, page_landscape)
    } else if orientation == Orientation::Landscape || (orientation == Orientation::Auto && cols < rows) {
        // 2 per sheet (1 × 2 on portrait) prints side by side on landscape paper.
        (rows, cols, true)
    } else {
        (cols, rows, false)
    };
    let size = oriented(paper, orientation, sheet_landscape);
    let (aw, ah) = (size.0 - 2.0 * MARGIN, size.1 - 2.0 * MARGIN);
    let (cw, ch) = ((aw - gap * (gc - 1) as f64) / gc as f64, (ah - gap * (gr - 1) as f64) / gr as f64);
    if !(cw.is_finite() && ch.is_finite() && cw >= 1.0 && ch >= 1.0) {
        return Err(PrintError::Invalid("the page grid does not fit on the paper".into()));
    }
    let sheet_count = pages.len().div_ceil(per_sheet);
    let mut sheets = Vec::with_capacity(sheet_count);
    for sheet_index in 0..sheet_count {
        let mut sheet = Sheet { size, ..Sheet::default() };
        if order == PageOrder::CutStack {
            // Marks align across every sheet, including unoccupied cells. Cut in the
            // middle of each gutter; marks stay in the printable area, clear of cells.
            for col in 1..gc {
                let x = MARGIN + col as f64 * (cw + gap) - gap / 2.0;
                sheet.lines.extend([[x, MARGIN, x, MARGIN + 8.0], [x, size.1 - MARGIN - 8.0, x, size.1 - MARGIN]]);
            }
            for row in 1..gr {
                let y = size.1 - MARGIN - row as f64 * (ch + gap) + gap / 2.0;
                sheet.lines.extend([[MARGIN, y, MARGIN + 8.0, y], [size.0 - MARGIN - 8.0, y, size.0 - MARGIN, y]]);
            }
        }
        for k in 0..per_sheet {
            // A cell's pile gets consecutive pages. Missing pages leave blank cells,
            // rather than shifting later piles left on the final sheets.
            let index = if order == PageOrder::CutStack {
                k.checked_mul(sheet_count).and_then(|n| n.checked_add(sheet_index))
            } else {
                sheet_index.checked_mul(per_sheet).and_then(|n| n.checked_add(k))
            };
            let Some(p) = index.and_then(|i| pages.get(i)).copied() else { continue };

            let (col, row) = match order {
                PageOrder::Horizontal | PageOrder::CutStack => (k % gc, k / gc),
                PageOrder::HorizontalReversed => (gc - 1 - k % gc, k / gc),
                PageOrder::Vertical => (k / gr, k % gr),
                PageOrder::VerticalReversed => (gc - 1 - k / gr, k % gr),
            };
            let x0 = MARGIN + col as f64 * (cw + gap);
            let y1 = size.1 - MARGIN - row as f64 * (ch + gap);
            let cell = [x0, y1 - ch, x0 + cw, y1];
            let d = sizes.get(p).copied().ok_or_else(|| PrintError::Invalid("page size is missing".into()))?;
            if !(d.0.is_finite() && d.1.is_finite() && d.0 > 0.0 && d.1 > 0.0) {
                return Err(PrintError::Invalid("invalid page size".into()));
            }
            let rotate = auto_rotate && should_auto_rotate(d, (cw, ch));
            let s = fit_scale(if rotate { (d.1, d.0) } else { d }, (cw, ch));
            if !s.is_finite() || s <= 0.0 {
                return Err(PrintError::Invalid("page size cannot be scaled to the grid".into()));
            }
            let pl = place_in(p, d, cell, s, rotate);
            if border {
                let b = pl.matrix.bbox(pl.clip);
                sheet.borders.push(b);
            }
            sheet.placed.push(pl);
        }
        sheets.push(sheet);
    }
    Ok(sheets)
}

struct BookletSpec {
    subset: BookletSubset,
    binding: Binding,
    creep: f64,
    gutter: f64,
    auto_rotate: bool,
}

fn layout_booklet(sizes: &[(f64, f64)], pages: &[usize], paper: (f64, f64), spec: BookletSpec) -> Result<Vec<Sheet>, PrintError> {
    let BookletSpec { subset, binding, creep, gutter, auto_rotate } = spec;
    if !(gutter.is_finite() && (0.0..=MAX_BOOKLET_GUTTER).contains(&gutter)) {
        return Err(PrintError::Invalid("invalid booklet gutter".into()));
    }
    // Pad to a multiple of 4 with blank pages (None).
    let n4 = pages.len().div_ceil(4) * 4;
    let at = |i: usize| pages.get(i).copied();
    let size = oriented(paper, Orientation::Landscape, true);
    let fold = size.0 / 2.0;
    let half = (size.0 - 2.0 * MARGIN - gutter) / 2.0;
    if !(half.is_finite() && half >= 1.0) {
        return Err(PrintError::Invalid("the booklet gutter is too wide for the paper".into()));
    }
    // The innermost sheet moves furthest; it must stay within half its cell. `pages` is not
    // empty (checked above), so there is at least one sheet.
    let innermost = creep * (n4 / 4 - 1) as f64;
    if !((0.0..=MAX_CREEP).contains(&creep) && innermost < half / 2.0) {
        return Err(PrintError::InvalidBookletCreep);
    }
    let mut sheets = Vec::new();
    // Reserve room for the shift before fitting pages when a gutter is requested.
    let reserved_per_sheet = if gutter > 0.0 { creep } else { 0.0 };
    for k in 0..n4 / 4 {
        let inset = gutter / 2.0 + k as f64 * reserved_per_sheet;
        let cells = [[MARGIN, MARGIN, fold - inset, size.1 - MARGIN], [fold + inset, MARGIN, size.0 - MARGIN, size.1 - MARGIN]];
        let front = (at(n4 - 1 - 2 * k), at(2 * k));
        let back = (at(2 * k + 1), at(n4 - 2 - 2 * k));
        let mut sides = Vec::new();
        if subset != BookletSubset::BackOnly {
            sides.push(front);
        }
        if subset != BookletSubset::FrontOnly {
            sides.push(back);
        }
        for (l, r) in sides {
            let (l, r) = if binding == Binding::Right { (r, l) } else { (l, r) };
            let mut sheet = Sheet { size, ..Sheet::default() };
            for (p, cell, toward) in [(l, cells[0], 1.0), (r, cells[1], -1.0)] {
                if let Some(p) = p {
                    let d = sizes[p];
                    if !(d.0.is_finite() && d.1.is_finite() && d.0 > 0.0 && d.1 > 0.0) {
                        return Err(PrintError::Invalid("invalid page size".into()));
                    }
                    let cell_size = (cell[2] - cell[0], cell[3] - cell[1]);
                    let rotate = auto_rotate && should_auto_rotate(d, cell_size);
                    let s = fit_scale(if rotate { (d.1, d.0) } else { d }, cell_size);
                    let placed = place_in(p, d, cell, s, rotate);
                    sheet.placed.push(creep_toward_fold(placed, toward * creep * k as f64, fold, s, rotate));
                }
            }
            sheets.push(sheet);
        }
    }
    Ok(sheets)
}

struct PosterSpec {
    sizing: PosterSizing,
    overlap: f64,
    cut_marks: bool,
    auto_rotate: bool,
}

fn layout_poster(sizes: &[(f64, f64)], pages: &[usize], settings: &Settings, spec: PosterSpec) -> Result<Vec<Sheet>, PrintError> {
    let PosterSpec { sizing, overlap, cut_marks, auto_rotate } = spec;
    let (paper, orientation) = (settings.paper, settings.orientation);
    if !(overlap.is_finite() && overlap >= 0.0) {
        return Err(PrintError::Invalid("invalid tile scale or overlap".into()));
    }
    match sizing {
        PosterSizing::Scale(scale) if scale.is_finite() && scale > 0.0 => {}
        PosterSizing::Scale(_) => return Err(PrintError::Invalid("invalid tile scale or overlap".into())),
        PosterSizing::Grid { cols, rows } => {
            if !(1..=MAX_GRID).contains(&cols) || !(1..=MAX_GRID).contains(&rows) {
                return Err(PrintError::Invalid("invalid poster grid".into()));
            }
            if cols.checked_mul(rows).is_none_or(|n| n > MAX_POSTER_SHEETS) {
                return Err(PrintError::Invalid("the poster would need more than 1024 sheets".into()));
            }
        }
    }
    let mut sheets = Vec::new();
    let mut total_sheets = 0usize;
    for &p in pages {
        let d = sizes[p];
        if !(d.0.is_finite() && d.1.is_finite() && d.0 > 0.0 && d.1 > 0.0) {
            return Err(PrintError::Invalid("invalid page size".into()));
        }
        let size = oriented(paper, orientation, d.0 > d.1);
        let (tw, th) = (size.0 - 2.0 * MARGIN, size.1 - 2.0 * MARGIN);
        if overlap * 2.0 >= tw.min(th) {
            return Err(PrintError::Invalid("the overlap is larger than the tile".into()));
        }
        let (stepx, stepy) = (tw - overlap, th - overlap);
        let plan = plan_poster_page(d, (tw, th), (stepx, stepy), overlap, sizing, auto_rotate)?;
        total_sheets = total_sheets
            .checked_add(plan.nx * plan.ny)
            .filter(|&n| n <= MAX_POSTER_SHEETS)
            .ok_or_else(|| PrintError::Invalid("the poster would need more than 1024 sheets".into()))?;
        let src_to_poster =
            if plan.rotate { Matrix([0.0, plan.s, -plan.s, 0.0, d.1 * plan.s, 0.0]) } else { Matrix([plan.s, 0.0, 0.0, plan.s, 0.0, 0.0]) };
        let content_rect = [plan.off_x, plan.off_y, plan.off_x + plan.sw, plan.off_y + plan.sh];
        for ty in 0..plan.ny {
            for tx in 0..plan.nx {
                let mx0 = tx as f64 * stepx;
                let my1 = plan.total_h - ty as f64 * stepy;
                let wx0 = mx0 - plan.off_x;
                let wy1 = my1 - plan.off_y;
                let wy0 = wy1 - th;
                let wx1 = wx0 + tw;
                let px0 = wx0.max(0.0);
                let py0 = wy0.max(0.0);
                let px1 = wx1.min(plan.sw);
                let py1 = wy1.min(plan.sh);
                let placed = if px1 > px0 + 1e-6 && py1 > py0 + 1e-6 {
                    let poster_to_sheet = Matrix([1.0, 0.0, 0.0, 1.0, MARGIN - wx0, size.1 - MARGIN - wy1]);
                    let matrix = src_to_poster.then(&poster_to_sheet);
                    let clip = if plan.rotate {
                        [py0 / plan.s, (d.1 - px1 / plan.s).max(0.0), (py1 / plan.s).min(d.0), (d.1 - px0 / plan.s).min(d.1)]
                    } else {
                        [px0 / plan.s, py0 / plan.s, (px1 / plan.s).min(d.0), (py1 / plan.s).min(d.1)]
                    };
                    vec![Placement { page: p, matrix, clip }]
                } else {
                    Vec::new()
                };
                let poster = Some(PosterTile {
                    page: p,
                    col: tx,
                    row: ty,
                    cols: plan.nx,
                    rows: plan.ny,
                    mosaic_size: (plan.total_w, plan.total_h),
                    tile_size: (tw, th),
                    overlap,
                    content_rect,
                    rotated: plan.rotate,
                });
                let mut sheet = Sheet { size, placed, poster, ..Sheet::default() };
                if cut_marks {
                    let (x0, y0, x1, y1) = (MARGIN, MARGIN, size.0 - MARGIN, size.1 - MARGIN);
                    for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                        let dx = if x == x0 { -1.0 } else { 1.0 };
                        let dy = if y == y0 { -1.0 } else { 1.0 };
                        sheet.lines.push([x + dx * 2.0, y, x + dx * (MARGIN - 2.0), y]);
                        sheet.lines.push([x, y + dy * 2.0, x, y + dy * (MARGIN - 2.0)]);
                    }
                }
                sheets.push(sheet);
            }
        }
    }
    Ok(sheets)
}

struct PosterPlan {
    nx: usize,
    ny: usize,
    s: f64,
    rotate: bool,
    off_x: f64,
    off_y: f64,
    total_w: f64,
    total_h: f64,
    sw: f64,
    sh: f64,
}

fn plan_poster_page(
    d: (f64, f64),
    (tw, th): (f64, f64),
    (stepx, stepy): (f64, f64),
    overlap: f64,
    sizing: PosterSizing,
    auto_rotate: bool,
) -> Result<PosterPlan, PrintError> {
    match sizing {
        PosterSizing::Grid { cols, rows } => {
            let total_w = (cols - 1) as f64 * stepx + tw;
            let total_h = (rows - 1) as f64 * stepy + th;
            let rotate = auto_rotate && should_auto_rotate(d, (total_w, total_h));
            let (pw, ph) = if rotate { (d.1, d.0) } else { d };
            let s = fit_scale((pw, ph), (total_w, total_h));
            if !(s.is_finite() && s > 0.0) {
                return Err(PrintError::Invalid("page size cannot be scaled to the poster grid".into()));
            }
            let (sw, sh) = (pw * s, ph * s);
            Ok(PosterPlan { nx: cols, ny: rows, s, rotate, off_x: (total_w - sw) / 2.0, off_y: (total_h - sh) / 2.0, total_w, total_h, sw, sh })
        }
        PosterSizing::Scale(scale) => {
            let s = scale / 100.0;
            let normal = poster_tile_count(d.0 * s, stepx, overlap)
                .zip(poster_tile_count(d.1 * s, stepy, overlap))
                .and_then(|(x, y)| x.checked_mul(y).filter(|&n| n <= MAX_POSTER_SHEETS).map(|n| (x, y, n)));
            let rotated = if auto_rotate && (d.0 - d.1).abs() > 1.0 {
                poster_tile_count(d.1 * s, stepx, overlap)
                    .zip(poster_tile_count(d.0 * s, stepy, overlap))
                    .and_then(|(x, y)| x.checked_mul(y).filter(|&n| n <= MAX_POSTER_SHEETS).map(|n| (x, y, n)))
            } else {
                None
            };
            let (nx, ny, rotate) = match (normal, rotated) {
                (Some((nx0, ny0, n0)), Some((nx1, ny1, n1))) => {
                    let better_count = n1 < n0;
                    let better_area = n1 == n0
                        && poster_mosaic_area(nx1, ny1, tw, th, stepx, stepy) < poster_mosaic_area(nx0, ny0, tw, th, stepx, stepy) * (1.0 - 1e-6);
                    if better_count || better_area { (nx1, ny1, true) } else { (nx0, ny0, false) }
                }
                (Some((nx0, ny0, _)), None) => (nx0, ny0, false),
                (None, Some((nx1, ny1, _))) => (nx1, ny1, true),
                (None, None) => return Err(PrintError::Invalid("the poster would need more than 1024 sheets".into())),
            };
            let total_w = (nx - 1) as f64 * stepx + tw;
            let total_h = (ny - 1) as f64 * stepy + th;
            let (pw, ph) = if rotate { (d.1, d.0) } else { d };
            let (sw, sh) = (pw * s, ph * s);
            Ok(PosterPlan { nx, ny, s, rotate, off_x: 0.0, off_y: total_h - sh, total_w, total_h, sw, sh })
        }
    }
}

fn layout_labels(sizes: &[(f64, f64)], pages: &[usize], paper: (f64, f64), orientation: Orientation, settings: &Settings, flip: bool) -> Vec<Sheet> {
    let size = oriented(paper, orientation, false);
    let cell = [LABEL_MARGIN, LABEL_MARGIN, size.0 - LABEL_MARGIN, size.1 - LABEL_MARGIN];
    pages
        .iter()
        .map(|&p| {
            let d = sizes[p];
            let crop = settings.crops.get(p).copied().flatten();
            let rect = crop
                .map(|c| [c.rect[0].max(0.0), c.rect[1].max(0.0), c.rect[2].min(d.0), c.rect[3].min(d.1)])
                .filter(|r| r[2] - r[0] > 1.0 && r[3] - r[1] > 1.0)
                .unwrap_or([0.0, 0.0, d.0, d.1]);
            let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
            let turn = (w > h) != (cell[2] - cell[0] > cell[3] - cell[1]);
            let mut quarter = match (turn, crop.is_some_and(|c| c.text_up)) {
                (false, _) => 0,
                (true, true) => 3,
                (true, false) => 1,
            };
            if flip {
                quarter = (quarter + 2) % 4;
            }
            let s = if turn {
                fit_scale((h, w), (cell[2] - cell[0], cell[3] - cell[1]))
            } else {
                fit_scale((w, h), (cell[2] - cell[0], cell[3] - cell[1]))
            };
            Sheet { size, placed: vec![place_crop(p, rect, cell, s, quarter)], ..Sheet::default() }
        })
        .collect()
}
