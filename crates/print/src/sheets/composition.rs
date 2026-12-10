use super::{Placement, PrintError, Sheet, fit_scale, place_in};

const POINTS_PER_MM: f64 = 72.0 / 25.4;
const MARGIN: f64 = 10.0 * POINTS_PER_MM;
const GAP: f64 = 3.0 * POINTS_PER_MM;
const FIT_TOLERANCE: f64 = 1e-7;
const MAX_SHEETS: usize = 500;
const MAX_PIECES: usize = 10_000;

fn job_fits(sheets: usize, pieces: Option<usize>) -> Result<(), PrintError> {
    if sheets > MAX_SHEETS || pieces.is_none_or(|n| n > MAX_PIECES) {
        return Err(PrintError::Invalid("The composition exceeds 500 sheets or 10,000 pieces. Choose fewer pages or copies.".into()));
    }
    Ok(())
}

fn place_piece(sizes: &[(f64, f64)], p: usize, cell: [f64; 4]) -> Result<Placement, PrintError> {
    let size = sizes[p];
    if ![size.0, size.1].into_iter().all(|v| v.is_finite() && v > 0.0) {
        return Err(PrintError::Invalid("A source page has an invalid size.".into()));
    }
    let scale = fit_scale(size, (cell[2] - cell[0], cell[3] - cell[1]));
    if !(scale.is_finite() && scale > 0.0) {
        return Err(PrintError::Invalid("A source page has an invalid size.".into()));
    }
    Ok(place_in(p, size, cell, scale, false))
}

pub(super) fn id_cards(sizes: &[(f64, f64)], pages: &[usize], paper: (f64, f64), enlarged: bool, swap_faces: bool) -> Result<Vec<Sheet>, PrintError> {
    if !pages.len().is_multiple_of(2) {
        return Err(PrintError::Invalid("ID card printing needs two pages per card. Select the front and back of each card.".into()));
    }
    job_fits(pages.len() / 2, Some(pages.len()))?;
    let scale = if enlarged { 1.95 } else { 1.0 };
    let (w, h) = (85.6 * POINTS_PER_MM * scale, 54.0 * POINTS_PER_MM * scale);
    let (x, y) = ((paper.0 - w) / 2.0, (paper.1 - (2.0 * h + GAP)) / 2.0);
    if x + FIT_TOLERANCE < MARGIN || y + FIT_TOLERANCE < MARGIN {
        return Err(PrintError::Invalid("Both ID card faces cannot fit at this scale. Choose larger paper, turn the sheet or use 100%.".into()));
    }
    let front = [x, y + h + GAP, x + w, y + 2.0 * h + GAP];
    let back = [x, y, x + w, y + h];
    pages
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let a = place_piece(sizes, pair[usize::from(swap_faces)], front)?;
            let b = place_piece(sizes, pair[usize::from(!swap_faces)], back)?;
            Ok(Sheet { size: paper, placed: vec![a, b], ..Sheet::default() })
        })
        .collect()
}

pub(super) fn repeat(sizes: &[(f64, f64)], pages: &[usize], paper: (f64, f64), (w, h): (f64, f64), copies: usize) -> Result<Vec<Sheet>, PrintError> {
    if ![w, h].into_iter().all(|v| v.is_finite() && v + FIT_TOLERANCE >= POINTS_PER_MM) {
        return Err(PrintError::Invalid("Piece width and height must each be at least 1 mm.".into()));
    }
    let columns = ((paper.0 - 2.0 * MARGIN + GAP + FIT_TOLERANCE) / (w + GAP)).floor() as usize;
    let rows = ((paper.1 - 2.0 * MARGIN + GAP + FIT_TOLERANCE) / (h + GAP)).floor() as usize;
    if columns == 0 || rows == 0 {
        return Err(PrintError::Invalid("The piece does not fit. Choose larger paper, turn the sheet or enter smaller dimensions.".into()));
    }
    // Saturate for extreme paper sizes, then validate the actual number of copies generated.
    let per_sheet = columns.saturating_mul(rows);
    let copies = if copies == 0 { per_sheet } else { copies };
    let sheets_per_page = copies.div_ceil(per_sheet);
    let sheet_count = pages.len().saturating_mul(sheets_per_page);
    job_fits(sheet_count, pages.len().checked_mul(copies))?;

    let x = (paper.0 - (columns as f64 * (w + GAP) - GAP)) / 2.0;
    let top = (paper.1 + (rows as f64 * (h + GAP) - GAP)) / 2.0;
    let mut sheets = Vec::with_capacity(sheet_count);
    for &p in pages {
        for start in (0..copies).step_by(per_sheet) {
            let count = (copies - start).min(per_sheet);
            let placed = (0..count)
                .map(|i| {
                    let x = x + (i % columns) as f64 * (w + GAP);
                    let y = top - h - (i / columns) as f64 * (h + GAP);
                    place_piece(sizes, p, [x, y, x + w, y + h])
                })
                .collect::<Result<_, _>>()?;
            sheets.push(Sheet { size: paper, placed, ..Sheet::default() });
        }
    }
    Ok(sheets)
}
