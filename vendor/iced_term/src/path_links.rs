use crate::actions::ResolvedLink;
use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::Color;
use std::ops::{Range, RangeInclusive};

const MAX_TUI_WRAP_ROWS: i32 = 16;

const EXTERNAL_URL_SCHEMES: &[&str] = &[
    "https://",
    "http://",
    "mailto:",
    "ssh:",
    "git://",
    "ftp://",
    "ipfs:",
    "ipns:",
    "magnet:",
    "gemini://",
    "gopher://",
    "news:",
];

fn normalize_base_point(grid: &Grid<Cell>, point: Point) -> Option<Point> {
    if grid.columns() == 0
        || grid.screen_lines() == 0
        || point.line < grid.topmost_line()
        || point.line > grid.bottommost_line()
        || point.column >= grid.columns()
    {
        return None;
    }
    let cell = &grid[point];
    if cell.flags.contains(Flags::WIDE_CHAR_SPACER) && point.column.0 > 0 {
        return Some(Point::new(point.line, Column(point.column.0 - 1)));
    }
    if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
        let next = point.line + 1i32;
        if next <= grid.bottommost_line() {
            return Some(Point::new(next, Column(0)));
        }
        return None;
    }
    Some(point)
}

fn is_file_scheme(value: &str) -> bool {
    value
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file://"))
}

fn has_external_url_scheme(value: &str) -> bool {
    EXTERNAL_URL_SCHEMES.iter().any(|scheme| {
        value
            .get(..scheme.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(scheme))
    })
}

pub(super) fn classify_uri(uri: &str) -> Option<ResolvedLink> {
    let uri = uri.trim();
    if uri.is_empty() || uri.chars().any(char::is_control) {
        return None;
    }
    if is_file_scheme(uri) {
        return Some(ResolvedLink::Path(uri.to_owned()));
    }
    if has_external_url_scheme(uri) {
        return Some(ResolvedLink::Url(uri.to_owned()));
    }
    looks_like_path_with_location(uri).then(|| ResolvedLink::Path(uri.to_owned()))
}

fn is_tui_margin_cell(cell: &Cell) -> bool {
    if cell
        .flags
        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
    {
        return true;
    }
    cell.c.is_whitespace()
        || matches!(
            cell.c,
            '│' | '┃'
                | '║'
                | '▏'
                | '▕'
                | '▐'
                | '▌'
                | '█'
                | '▊'
                | '▉'
                | '▍'
                | '▎'
                | '┇'
                | '┊'
                | '┋'
                | '╎'
                | '╏'
        )
}

fn cell_has_uri(grid: &Grid<Cell>, row: Line, col: usize, uri: &str) -> bool {
    let cell = &grid[Point::new(row, Column(col))];
    if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
        return false;
    }
    let check_col = if cell.flags.contains(Flags::WIDE_CHAR_SPACER) && col > 0 {
        col - 1
    } else {
        col
    };
    grid[Point::new(row, Column(check_col))]
        .hyperlink()
        .is_some_and(|link| link.uri() == uri)
}

pub(super) fn osc8_at(
    grid: &Grid<Cell>,
    point: Point,
) -> Option<(RangeInclusive<Point>, ResolvedLink)> {
    let base = normalize_base_point(grid, point)?;
    let hyperlink = grid[base].hyperlink()?;
    let uri = hyperlink.uri();
    let resolved = classify_uri(uri)?;

    let mut start_col = base.column.0;
    while start_col > 0 && cell_has_uri(grid, base.line, start_col - 1, uri) {
        start_col -= 1;
    }
    let mut end_col = base.column.0;
    while end_col + 1 < grid.columns()
        && cell_has_uri(grid, base.line, end_col + 1, uri)
    {
        end_col += 1;
    }

    let mut first_row = base.line;
    let mut first_col = start_col;
    while first_row > grid.topmost_line()
        && base.line.0 - first_row.0 < MAX_TUI_WRAP_ROWS
    {
        if !(0..first_col).all(|c| {
            !cell_has_uri(grid, first_row, c, uri)
                && is_tui_margin_cell(&grid[Point::new(first_row, Column(c))])
        }) {
            break;
        }
        let prev_row = first_row - 1i32;
        let Some(prev_end) = (0..grid.columns()).rev().find(|&c| {
            cell_has_uri(grid, prev_row, c, uri)
                || !is_tui_margin_cell(&grid[Point::new(prev_row, Column(c))])
        }) else {
            break;
        };
        if !cell_has_uri(grid, prev_row, prev_end, uri) {
            break;
        }
        let mut prev_start = prev_end;
        while prev_start > 0 && cell_has_uri(grid, prev_row, prev_start - 1, uri)
        {
            prev_start -= 1;
        }
        first_row = prev_row;
        first_col = prev_start;
    }

    let mut last_row = base.line;
    let mut last_col = end_col;
    while last_row < grid.bottommost_line()
        && last_row.0 - base.line.0 < MAX_TUI_WRAP_ROWS
    {
        if !((last_col + 1)..grid.columns()).all(|c| {
            !cell_has_uri(grid, last_row, c, uri)
                && is_tui_margin_cell(&grid[Point::new(last_row, Column(c))])
        }) {
            break;
        }
        let next_row = last_row + 1i32;
        let Some(next_start) = (0..grid.columns()).find(|&c| {
            cell_has_uri(grid, next_row, c, uri)
                || !is_tui_margin_cell(&grid[Point::new(next_row, Column(c))])
        }) else {
            break;
        };
        if !cell_has_uri(grid, next_row, next_start, uri) {
            break;
        }
        let mut next_end = next_start;
        while next_end + 1 < grid.columns()
            && cell_has_uri(grid, next_row, next_end + 1, uri)
        {
            next_end += 1;
        }
        last_row = next_row;
        last_col = next_end;
    }

    Some((
        Point::new(first_row, Column(first_col))
            ..=Point::new(last_row, Column(last_col)),
        resolved,
    ))
}

fn cell_is_underlined(grid: &Grid<Cell>, row: Line, col: usize, fg: Color) -> bool {
    let cell = &grid[Point::new(row, Column(col))];
    if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
        return false;
    }
    let check_col = if cell.flags.contains(Flags::WIDE_CHAR_SPACER) && col > 0 {
        col - 1
    } else {
        col
    };
    let base = &grid[Point::new(row, Column(check_col))];
    base.flags.intersects(Flags::ALL_UNDERLINES)
        && base.fg == fg
        && base.hyperlink().is_none()
}

fn base_char(grid: &Grid<Cell>, row: Line, col: usize) -> char {
    let cell = &grid[Point::new(row, Column(col))];
    if cell.flags.contains(Flags::WIDE_CHAR_SPACER) && col > 0 {
        grid[Point::new(row, Column(col - 1))].c
    } else {
        cell.c
    }
}

pub(super) fn underlined_at(
    grid: &Grid<Cell>,
    point: Point,
) -> Option<(RangeInclusive<Point>, ResolvedLink)> {
    let base = normalize_base_point(grid, point)?;
    let base_cell = &grid[base];
    if !base_cell.flags.intersects(Flags::ALL_UNDERLINES)
        || base_cell.c.is_whitespace()
        || base_cell.hyperlink().is_some()
    {
        return None;
    }
    let fg = base_cell.fg;

    let mut start_col = base.column.0;
    while start_col > 0 && cell_is_underlined(grid, base.line, start_col - 1, fg)
    {
        start_col -= 1;
    }
    let mut end_col = base.column.0;
    while end_col + 1 < grid.columns()
        && cell_is_underlined(grid, base.line, end_col + 1, fg)
    {
        end_col += 1;
    }
    while start_col < base.column.0
        && base_char(grid, base.line, start_col).is_whitespace()
    {
        start_col += 1;
    }
    while end_col > base.column.0
        && base_char(grid, base.line, end_col).is_whitespace()
    {
        end_col -= 1;
    }

    let mut segments = vec![(base.line, start_col, end_col)];

    loop {
        let (cur_row, cur_start, _) = segments[0];
        if cur_row <= grid.topmost_line()
            || base.line.0 - cur_row.0 >= MAX_TUI_WRAP_ROWS
        {
            break;
        }
        if !(0..cur_start).all(|c| {
            !cell_is_underlined(grid, cur_row, c, fg)
                && is_tui_margin_cell(&grid[Point::new(cur_row, Column(c))])
        }) {
            break;
        }
        let prev_row = cur_row - 1i32;
        let Some(mut prev_end) = (0..grid.columns()).rev().find(|&c| {
            cell_is_underlined(grid, prev_row, c, fg)
                || !is_tui_margin_cell(&grid[Point::new(prev_row, Column(c))])
        }) else {
            break;
        };
        if !cell_is_underlined(grid, prev_row, prev_end, fg) {
            break;
        }
        while prev_end > 0
            && cell_is_underlined(grid, prev_row, prev_end, fg)
            && base_char(grid, prev_row, prev_end).is_whitespace()
        {
            prev_end -= 1;
        }
        if !cell_is_underlined(grid, prev_row, prev_end, fg)
            || base_char(grid, prev_row, prev_end).is_whitespace()
        {
            break;
        }
        let mut prev_start = prev_end;
        while prev_start > 0
            && cell_is_underlined(grid, prev_row, prev_start - 1, fg)
        {
            prev_start -= 1;
        }
        while prev_start < prev_end
            && base_char(grid, prev_row, prev_start).is_whitespace()
        {
            prev_start += 1;
        }
        segments.insert(0, (prev_row, prev_start, prev_end));
    }

    loop {
        let &(cur_row, _, cur_end) = segments.last()?;
        if cur_row >= grid.bottommost_line()
            || cur_row.0 - base.line.0 >= MAX_TUI_WRAP_ROWS
        {
            break;
        }
        if !((cur_end + 1)..grid.columns()).all(|c| {
            !cell_is_underlined(grid, cur_row, c, fg)
                && is_tui_margin_cell(&grid[Point::new(cur_row, Column(c))])
        }) {
            break;
        }
        let next_row = cur_row + 1i32;
        let Some(mut next_start) = (0..grid.columns()).find(|&c| {
            cell_is_underlined(grid, next_row, c, fg)
                || !is_tui_margin_cell(&grid[Point::new(next_row, Column(c))])
        }) else {
            break;
        };
        if !cell_is_underlined(grid, next_row, next_start, fg) {
            break;
        }
        while next_start + 1 < grid.columns()
            && cell_is_underlined(grid, next_row, next_start, fg)
            && base_char(grid, next_row, next_start).is_whitespace()
        {
            next_start += 1;
        }
        if !cell_is_underlined(grid, next_row, next_start, fg)
            || base_char(grid, next_row, next_start).is_whitespace()
        {
            break;
        }
        let mut next_end = next_start;
        while next_end + 1 < grid.columns()
            && cell_is_underlined(grid, next_row, next_end + 1, fg)
        {
            next_end += 1;
        }
        while next_end > next_start
            && base_char(grid, next_row, next_end).is_whitespace()
        {
            next_end -= 1;
        }
        segments.push((next_row, next_start, next_end));
    }

    let mut joined = String::new();
    let mut cells = Vec::new();
    for (row, s_col, e_col) in segments {
        for col in s_col..=e_col {
            let pos = Point::new(row, Column(col));
            let cell = &grid[pos];
            if !cell.flags.intersects(
                Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER,
            ) {
                let end_col = if cell.flags.contains(Flags::WIDE_CHAR)
                    && col + 1 < grid.columns()
                {
                    Column(col + 1)
                } else {
                    Column(col)
                };
                cells.push((joined.len(), pos, Point::new(row, end_col)));
                joined.push(cell.c);
                joined.extend(cell.zerowidth().into_iter().flatten().copied());
            }
        }
    }

    let hit_index = cells
        .partition_point(|&(_, pos, _)| pos <= base)
        .checked_sub(1)?;
    let hit = cells[hit_index].0;
    let (range, resolved) = underlined_target_in_text(&joined, hit)?;
    let first = cells.partition_point(|&(offset, _, _)| offset < range.start);
    let last = cells
        .partition_point(|&(offset, _, _)| offset < range.end)
        .checked_sub(1)?;
    Some((cells[first].1..=cells[last].2, resolved))
}

fn underlined_target_in_text(
    text: &str,
    hit: usize,
) -> Option<(Range<usize>, ResolvedLink)> {
    let url_sep = |ch: char| {
        ch.is_whitespace()
            || ch.is_control()
            || "<>\"`｜＼，。；：！？、（）【】《》〈〉「」『』〔〕〖〗〘〙〚〛〝〞〟“”‘’—…［］｛｝＜＞＂｀｡｢｣､･"
                .contains(ch)
    };
    let token_start = text[..hit].rfind(url_sep).map_or(0, |idx| {
        idx + text[idx..].chars().next().unwrap().len_utf8()
    });
    let token_end = text[hit..]
        .find(url_sep)
        .map_or(text.len(), |idx| hit + idx);
    if token_start < token_end {
        let token = &text[token_start..token_end];
        if is_file_scheme(token) || has_external_url_scheme(token) {
            let trimmed_len = super::trim_url_end(token);
            let scheme_end = token.find(':').map_or(0, |idx| {
                if token[idx + 1..].starts_with("//") {
                    idx + 3
                } else {
                    idx + 1
                }
            });
            let url_range = token_start..token_start + trimmed_len;
            if trimmed_len > scheme_end && url_range.contains(&hit) {
                let target = &text[url_range.clone()];
                let resolved = if is_file_scheme(target) {
                    ResolvedLink::Path(target.to_owned())
                } else {
                    ResolvedLink::Url(target.to_owned())
                };
                return Some((url_range, resolved));
            }
        }
    }

    let trimmed = text.trim_end_matches(['.', '!', '?']);
    if hit < trimmed.len() && looks_like_underlined_whole_path(trimmed) {
        return Some((0..trimmed.len(), ResolvedLink::Path(trimmed.to_owned())));
    }

    let range = path_in_line_with_location(text, hit)?;
    Some((range.clone(), ResolvedLink::Path(text[range].to_owned())))
}

fn looks_like_underlined_whole_path(value: &str) -> bool {
    let (base, _) = split_trailing_location(value);
    if !looks_like_path(base) {
        return false;
    }
    if !base.contains(char::is_whitespace) {
        return true;
    }
    // An underlined span with spaces is only treated as a single path when the
    // prefix before `/` has no spaces and the final component has a file extension.
    base.split_once('/').is_some_and(|(prefix, _)| {
        !prefix.is_empty() && !prefix.contains(char::is_whitespace)
    }) && base
        .rsplit('/')
        .next()
        .is_some_and(looks_like_file_name)
}

pub(super) fn path_at(
    grid: &Grid<Cell>,
    point: Point,
) -> Option<(RangeInclusive<Point>, String)> {
    let base = normalize_base_point(grid, point)?;
    let wraps = |row: Line| {
        grid[row][grid.last_column()]
            .flags
            .contains(Flags::WRAPLINE)
    };
    let mut first_row = base.line;
    let mut last_row = base.line;
    while first_row > grid.topmost_line() && wraps(first_row - 1i32) {
        first_row -= 1i32;
        if base.line.0 - first_row.0 > 100 {
            return None;
        }
    }
    while last_row < grid.bottommost_line() && wraps(last_row) {
        last_row += 1i32;
        if last_row.0 - first_row.0 > 100 {
            return None;
        }
    }
    let mut line = String::new();
    let mut cells = Vec::new();

    // Keep the byte-to-cell mapping across soft wraps and wide characters.
    for row in first_row.0..=last_row.0 {
        for column in 0..grid.columns() {
            let position = Point::new(Line(row), Column(column));
            let cell = &grid[position];
            if !cell.flags.intersects(
                Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER,
            ) {
                let end_col = if cell.flags.contains(Flags::WIDE_CHAR)
                    && column + 1 < grid.columns()
                {
                    Column(column + 1)
                } else {
                    Column(column)
                };
                cells.push((
                    line.len(),
                    position,
                    Point::new(Line(row), end_col),
                ));
                line.push(cell.c);
                line.extend(cell.zerowidth().into_iter().flatten().copied());
            }
        }
    }

    let hit = cells
        .partition_point(|&(_, position, _)| position <= base)
        .checked_sub(1)?;
    let range = path_in_line_with_location(&line, cells[hit].0)?;
    let first = cells.partition_point(|&(offset, _, _)| offset < range.start);
    let last = cells
        .partition_point(|&(offset, _, _)| offset < range.end)
        .checked_sub(1)?;
    Some((cells[first].1..=cells[last].2, line[range].to_owned()))
}

fn path_in_line_with_location(line: &str, hit: usize) -> Option<Range<usize>> {
    if let Some(range) = path_in_line(line, hit) {
        let end = extend_line_col_suffix(line, range.end);
        return Some(range.start..end);
    }
    // Also hit when the cursor is directly on `:line` or `:line:col` after a path.
    let before = line.get(..=hit.min(line.len().saturating_sub(1)))?;
    let colon = before.rfind(':')?;
    let base_hit = colon.checked_sub(1)?;
    let range = path_in_line(line, base_hit)?;
    let end = extend_line_col_suffix(line, range.end);
    let full = range.start..end;
    full.contains(&hit).then_some(full)
}

fn extend_line_col_suffix(line: &str, end: usize) -> usize {
    let parse_digits = |s: &str| -> Option<usize> {
        let digits = s.bytes().take_while(u8::is_ascii_digit).count();
        (digits > 0 && s[..digits].bytes().any(|b| b != b'0')).then_some(digits)
    };
    let boundary = |s: &str| {
        s.is_empty()
            || s.chars().next().is_some_and(|ch| {
                ch.is_whitespace()
                    || ":<>=\"'`|()[]{},;，。；：！？、".contains(ch)
            })
    };
    let rest = &line[end..];
    let Some(after_first_colon) = rest.strip_prefix(':') else {
        return end;
    };
    let Some(line_len) = parse_digits(after_first_colon) else {
        return end;
    };
    let after_line = &after_first_colon[line_len..];
    if let Some(after_second_colon) = after_line.strip_prefix(':') {
        if let Some(col_len) = parse_digits(after_second_colon) {
            if boundary(&after_second_colon[col_len..]) {
                return end + 1 + line_len + 1 + col_len;
            }
        }
    }
    if boundary(after_line) {
        end + 1 + line_len
    } else {
        end
    }
}

fn split_trailing_location(value: &str) -> (&str, bool) {
    let is_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some((base, col)) = value.rsplit_once(':') {
        if is_digits(col) {
            if let Some((file, line)) = base.rsplit_once(':') {
                if is_digits(line) {
                    return (file, true);
                }
            }
            return (base, true);
        }
    }
    (value, false)
}

fn looks_like_path_with_location(value: &str) -> bool {
    let (base, _) = split_trailing_location(value);
    looks_like_path(base)
}

fn path_in_line(line: &str, hit: usize) -> Option<Range<usize>> {
    for quote in ['"', '\'', '`'] {
        let mut quotes = line.match_indices(quote);
        while let (Some((start, _)), Some((end, _))) =
            (quotes.next(), quotes.next())
        {
            let range = start + 1..end;
            if range.contains(&hit)
                && looks_like_path_with_location(&line[range.clone()])
            {
                return Some(range);
            }
        }
    }

    // Tool diagnostics commonly print `--label:/path with spaces` or `/path: status`.
    let diagnostic_path = line.split_once(':').and_then(|(prefix, rest)| {
        let label = prefix.trim_start().strip_prefix("--")?;
        (!label.is_empty()
            && label
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == b'-')
            && rest.starts_with('/'))
        .then_some(rest)
    });
    let body = diagnostic_path.unwrap_or(line);
    if let Some(path) = body
        .split_once(": ")
        .map(|(path, _)| path)
        .or(diagnostic_path)
    {
        let path = path.trim();
        let start = line.len() - body.trim_start().len();
        let range = start..start + path.len();
        if range.contains(&hit)
            && looks_like_path(path)
            && path.split_once('/').is_some_and(|(prefix, _)| {
                !prefix.contains(char::is_whitespace)
            })
        {
            return Some(range);
        }
    }

    let separator = |ch: char| {
        ch.is_whitespace() || ":<>=\"'`|()[]{},;，。；：！？、".contains(ch)
    };
    let start = line[..hit].rfind(separator).map_or(0, |index| {
        index + line[index..].chars().next().unwrap().len_utf8()
    });
    let end = line[hit..]
        .find(separator)
        .map_or(line.len(), |index| hit + index);
    let path = line[start..end].trim_end_matches(['.', '!', '?']);
    let range = start..start + path.len();
    (range.contains(&hit) && looks_like_path(path)).then_some(range)
}

fn looks_like_path(path: &str) -> bool {
    path.len() > 1
        && (path.contains('/') || looks_like_file_name(path))
        && !path.starts_with("//")
        && !path.contains("://")
        && !path.chars().any(char::is_control)
}

fn looks_like_file_name(value: &str) -> bool {
    let name = value.split('#').next().unwrap_or_default();
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && !stem.starts_with('-')
        && !stem.contains(['@', ':'])
        && extension.starts_with(char::is_alphabetic)
        && extension.chars().all(char::is_alphanumeric)
}

#[cfg(test)]
#[path = "path_links_tests.rs"]
mod tests;
