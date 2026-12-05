//! Grid (CSS Grid 2): track lists with `repeat()`, `minmax()`,
//! `fit-content()` and line names; `grid-template-areas`; placements by number, `span` and
//! name; the shorthands `grid-row`, `grid-column`, `grid-area`, `grid-template`, `grid`; the
//! alignment `justify-items`, `justify-self` and the `place-*` shorthands. Taffy lays it out.

use css_schema::{
    AlignContent, AlignItems, AlignSelf, Breadth, GridArea, GridAreas, GridAutoFlow, GridComponent,
    GridLine, GridTemplate, RepeatCount, Style, Track,
};

use crate::grammar::Problem;
use crate::grammar::value::{self, T, Tok};

/// The most tracks, items, areas or repetitions one value may have.
const MAX_ITEMS: usize = 1024;

fn whole(ts: &[T], msg: impl Into<String>) -> Problem {
    let (at, end) = match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => (a.at, b.at + b.len),
        _ => (0, 1),
    };
    Problem::new(at, end.saturating_sub(at).max(1), msg)
}

/// A custom identifier usable as a line or area name: not a CSS-wide keyword nor one the
/// grammar reserves.
fn ident_name(t: &T) -> Option<&str> {
    let i = t.ident()?;
    let reserved = matches!(
        i.to_ascii_lowercase().as_str(),
        "span" | "auto" | "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "default"
    );
    (!reserved).then_some(i)
}

/// `[a b]`: a set of line names.
fn line_names(t: &T) -> Result<Option<Vec<String>>, Problem> {
    let Tok::Func(f, args) = &t.tok else {
        return Ok(None);
    };
    if f != "[" {
        return Ok(None);
    }
    let mut out = Vec::new();
    for n in args.iter().flatten() {
        match ident_name(n) {
            Some(name) => out.push(name.to_owned()),
            None => return Err(n.problem("a line name is an identifier: `[full-start]`")),
        }
    }
    Ok(Some(out))
}

fn breadth(t: &T) -> Result<Breadth, Problem> {
    Ok(match &t.tok {
        Tok::Dim(v, u) if u == "fr" => {
            if *v < 0.0 {
                return Err(t.problem("an `fr` can't be negative"));
            }
            Breadth::Fr(*v)
        }
        Tok::Pct(p) if *p < 0.0 => return Err(t.problem("a track can't be negative")),
        Tok::Pct(p) => Breadth::Percent(*p),
        Tok::Ident(i) if i == "auto" => Breadth::Auto,
        Tok::Ident(i) if i == "min-content" => Breadth::MinContent,
        Tok::Ident(i) if i == "max-content" => Breadth::MaxContent,
        // A `<length-percentage>` as an expression (CSS Grid 2 §7.2.1, CSS Values 4 §10): its
        // value is clamped to 0 where it is used, as a negative track size can't be.
        Tok::Func(f, _) if value::is_calc(f) => Breadth::Calc(value::calc(t)?),
        _ => {
            let l = value::length(t)?;
            if l.value < 0.0 {
                return Err(t.problem("a track can't be negative"));
            }
            Breadth::Length(l)
        }
    })
}

/// One track size: a breadth, `minmax()`, or `fit-content()`.
pub(crate) fn track(t: &T) -> Result<Track, Problem> {
    if let Tok::Func(f, args) = &t.tok {
        match f.as_str() {
            "minmax" => {
                let (Some([min]), Some([max]), 2) = (
                    args.first().map(Vec::as_slice),
                    args.get(1).map(Vec::as_slice),
                    args.len(),
                ) else {
                    return Err(t.problem(
                        "`minmax()` takes a minimum and a maximum: `minmax(160px, 1fr)`",
                    ));
                };
                let (min, max) = (breadth(min)?, breadth(max)?);
                if matches!(min, Breadth::Fr(_)) {
                    return Err(t.problem("the minimum of `minmax()` can't be an `fr`"));
                }
                return Ok(Track::MinMax(min, max));
            }
            "fit-content" => {
                let (Some([limit]), 1) = (args.first().map(Vec::as_slice), args.len()) else {
                    return Err(t.problem("`fit-content()` takes one length or percentage"));
                };
                return Ok(match value::length_percentage(limit)? {
                    Ok(v) => Track::FitContent(v),
                    Err(c) => Track::FitContentCalc(c),
                });
            }
            "repeat" => {
                return Err(t.problem("`repeat()` belongs to `grid-template-columns` and `-rows`"));
            }
            _ => {}
        }
    }
    Ok(match breadth(t)? {
        Breadth::Length(l) => Track::Length(l),
        Breadth::Percent(p) => Track::Percent(p),
        Breadth::Fr(f) => Track::Fr(f),
        Breadth::Auto => Track::Auto,
        Breadth::MinContent => Track::MinContent,
        Breadth::MaxContent => Track::MaxContent,
        Breadth::Calc(c) => Track::Calc(c),
    })
}

/// A track of a definite size (`<fixed-size>`): what an automatic `repeat()` and the tracks next
/// to it may be.
fn fixed(t: &Track) -> bool {
    let fixed_breadth = |b: &Breadth| {
        matches!(
            b,
            Breadth::Length(_) | Breadth::Percent(_) | Breadth::Calc(_)
        )
    };
    match t {
        Track::Length(_) | Track::Percent(_) | Track::Calc(_) => true,
        Track::MinMax(a, b) => fixed_breadth(a) || fixed_breadth(b),
        _ => false,
    }
}

/// Tracks and the line names between them: `[a] 1fr [b c] 2fr [d]`. `names` has one set per
/// line, or is empty when no line is named.
fn tracks_and_names(ts: &[T]) -> Result<(Vec<T>, Vec<Vec<String>>), Problem> {
    let mut tracks = Vec::new();
    let mut names: Vec<Vec<String>> = vec![Vec::new()];
    let mut named = false;
    for t in ts {
        if let Some(set) = line_names(t)? {
            named |= !set.is_empty();
            if let Some(last) = names.last_mut() {
                last.extend(set);
            }
        } else {
            tracks.push(t.clone());
            names.push(Vec::new());
        }
    }
    Ok((tracks, if named { names } else { Vec::new() }))
}

/// `grid-template-columns` / `-rows`: `none`, or a track list with `repeat()` and line names.
pub(crate) fn template(ts: &[T]) -> Result<GridTemplate, Problem> {
    if let [t] = ts
        && t.ident() == Some("none")
    {
        return Ok(GridTemplate::default());
    }
    if ts.is_empty() {
        return Err(Problem::new(0, 1, "a track list needs a track"));
    }
    let mut items = Vec::new();
    let mut names: Vec<Vec<String>> = vec![Vec::new()];
    let mut named = false;
    let mut auto = None;
    for t in ts {
        if let Some(set) = line_names(t)? {
            named |= !set.is_empty();
            if let Some(last) = names.last_mut() {
                last.extend(set);
            }
            continue;
        }
        let item = match &t.tok {
            Tok::Func(f, args) if f == "repeat" => {
                let [count, list] = args.as_slice() else {
                    return Err(t.problem("`repeat()` takes a count and tracks: `repeat(3, 1fr)`"));
                };
                let count = match count.as_slice() {
                    [c] if c.ident() == Some("auto-fill") => RepeatCount::AutoFill,
                    [c] if c.ident() == Some("auto-fit") => RepeatCount::AutoFit,
                    [c] => match c.tok {
                        Tok::Number(n)
                            if n.fract() == 0.0 && (1.0..=MAX_ITEMS as f32).contains(&n) =>
                        {
                            RepeatCount::Count(n as u16)
                        }
                        _ => {
                            return Err(c.problem(
                                "a repetition count is a positive integer, `auto-fill` or `auto-fit`",
                            ));
                        }
                    },
                    _ => return Err(whole(count, "`repeat()` takes one count")),
                };
                let (inner, inner_names) = tracks_and_names(list)?;
                if inner.is_empty() {
                    return Err(t.problem("`repeat()` needs a track"));
                }
                let tracks: Vec<Track> = inner.iter().map(track).collect::<Result<_, _>>()?;
                if matches!(count, RepeatCount::AutoFill | RepeatCount::AutoFit) {
                    if auto.is_some() {
                        return Err(
                            t.problem("a track list has one `auto-fill` or `auto-fit` repetition")
                        );
                    }
                    if !tracks.iter().all(fixed) {
                        return Err(t.problem(
                            "an automatic repetition repeats tracks of a definite size: a length, a percentage, or `minmax()` with one",
                        ));
                    }
                    auto = Some(t.clone());
                }
                GridComponent::Repeat {
                    count,
                    tracks,
                    names: inner_names,
                }
            }
            _ => GridComponent::Single(track(t)?),
        };
        items.push(item);
        names.push(Vec::new());
    }
    if items.len() > MAX_ITEMS {
        return Err(whole(ts, "a track list has at most 1024 items"));
    }
    if let Some(at) = auto {
        let others_fixed = items.iter().all(|c| match c {
            GridComponent::Single(t) => fixed(t),
            GridComponent::Repeat { tracks, .. } => tracks.iter().all(fixed),
        });
        if !others_fixed {
            return Err(at.problem(
                "next to an automatic repetition every track has a definite size (CSS's `<auto-track-list>`)",
            ));
        }
    }
    Ok(GridTemplate {
        items,
        names: if named { names } else { Vec::new() },
    })
}

/// `grid-auto-rows` / `-columns`: one or more track sizes.
pub(crate) fn auto_tracks(ts: &[T]) -> Result<Vec<Track>, Problem> {
    if ts.is_empty() {
        return Err(Problem::new(0, 1, "`grid-auto-*` takes track sizes"));
    }
    ts.iter().map(track).collect()
}

/// `grid-template-areas`: `none`, or strings of names, one per row, every area a rectangle.
pub(crate) fn areas(ts: &[T]) -> Result<Option<GridAreas>, Problem> {
    if let [t] = ts
        && t.ident() == Some("none")
    {
        return Ok(None);
    }
    let mut rows: Vec<(Vec<Option<String>>, &T)> = Vec::new();
    for t in ts {
        let Tok::Str(s) = &t.tok else {
            return Err(
                t.problem("`grid-template-areas` takes strings: `\"head head\" \"nav main\"`")
            );
        };
        rows.push((cells(s).map_err(|m| t.problem(m))?, t));
    }
    areas_of(&rows).map(Some)
}

/// The cells of one string of `grid-template-areas`: a name, or `None` for a run of `.`.
fn cells(s: &str) -> Result<Vec<Option<String>>, String> {
    let mut out = Vec::new();
    for word in s.split_whitespace() {
        // `..` and `a.b`: a run of dots is one null cell; a name may hold no dot.
        let mut rest = word;
        while !rest.is_empty() {
            if let Some(i) = rest.find(|c: char| c != '.') {
                if i > 0 {
                    out.push(None);
                    rest = &rest[i..];
                }
                let end = rest.find('.').unwrap_or(rest.len());
                let name = &rest[..end];
                if !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_' || !c.is_ascii())
                {
                    return Err(format!("`{name}` is not a name of an area"));
                }
                out.push(Some(name.to_owned()));
                rest = &rest[end..];
            } else {
                out.push(None);
                rest = "";
            }
        }
    }
    if out.is_empty() {
        return Err("a row of `grid-template-areas` needs a cell".to_owned());
    }
    Ok(out)
}

fn areas_of(rows: &[(Vec<Option<String>>, &T)]) -> Result<GridAreas, Problem> {
    let columns = rows.first().map_or(0, |r| r.0.len());
    for (cells, t) in rows {
        if cells.len() != columns {
            return Err(t.problem(format!(
                "every row of `grid-template-areas` has the same number of cells: this one has {}, the first {columns}",
                cells.len()
            )));
        }
    }
    if rows.len() > MAX_ITEMS || columns > MAX_ITEMS {
        return Err(Problem::new(
            0,
            1,
            "`grid-template-areas` has at most 1024 rows and columns",
        ));
    }
    let mut areas: Vec<GridArea> = Vec::new();
    for (r, (cells, _)) in rows.iter().enumerate() {
        for (c, cell) in cells.iter().enumerate() {
            let Some(name) = cell else { continue };
            let (r, c) = (r as u16 + 1, c as u16 + 1);
            match areas.iter_mut().find(|a| &a.name == name) {
                Some(a) => {
                    a.row_start = a.row_start.min(r);
                    a.row_end = a.row_end.max(r + 1);
                    a.column_start = a.column_start.min(c);
                    a.column_end = a.column_end.max(c + 1);
                }
                None => areas.push(GridArea {
                    name: name.clone(),
                    row_start: r,
                    row_end: r + 1,
                    column_start: c,
                    column_end: c + 1,
                }),
            }
        }
    }
    // Every cell inside an area's box is that area's: else it isn't a rectangle.
    for a in &areas {
        for r in a.row_start..a.row_end {
            for c in a.column_start..a.column_end {
                let cell = &rows[usize::from(r - 1)].0[usize::from(c - 1)];
                if cell.as_deref() != Some(a.name.as_str()) {
                    let t = rows[usize::from(r - 1)].1;
                    return Err(t.problem(format!(
                        "the area `{}` is not a rectangle: CSS takes only rectangular areas",
                        a.name
                    )));
                }
            }
        }
    }
    Ok(GridAreas {
        rows: rows.len() as u16,
        columns: columns as u16,
        areas,
    })
}

/// One of `grid-row-start` … `grid-column-end`: `auto`, `<integer> <name>?`, `span <integer>?
/// <name>?`, `<name>`.
pub(crate) fn line(ts: &[T]) -> Result<GridLine, Problem> {
    let expected = "a line is `auto`, a number, `span n`, a name, or `name n`";
    if let [t] = ts
        && t.ident() == Some("auto")
    {
        return Ok(GridLine::Auto);
    }
    let mut span = false;
    let mut number: Option<i32> = None;
    let mut name: Option<String> = None;
    // A line number may be an expression of numbers (`calc(1 * -1)`).
    let folded: Vec<T> = ts.iter().map(value::folded_integer).collect();
    for t in &folded {
        match &t.tok {
            Tok::Ident(i) if i == "span" && !span => span = true,
            Tok::Number(n) if number.is_none() && n.fract() == 0.0 && n.abs() < 32768.0 => {
                if *n == 0.0 {
                    return Err(t.problem(
                        "line 0 doesn't exist: lines count from 1, or from -1 at the end",
                    ));
                }
                number = Some(*n as i32);
            }
            _ if name.is_none() && ident_name(t).is_some() => {
                name = ident_name(t).map(str::to_owned);
            }
            _ => return Err(whole(ts, expected)),
        }
    }
    Ok(match (span, number, name) {
        (false, Some(n), None) => GridLine::Line(n as i16),
        (false, n, Some(name)) => GridLine::Named(name, n.unwrap_or(0) as i16),
        (true, Some(n), None) if n > 0 => GridLine::Span(n as u16),
        (true, None, Some(name)) => GridLine::NamedSpan(name, 1),
        (true, Some(n), Some(name)) if n > 0 => GridLine::NamedSpan(name, n as u16),
        (true, Some(_), _) => return Err(whole(ts, "`span` takes a positive integer")),
        _ => return Err(whole(ts, expected)),
    })
}

/// The value a missing end of `grid-row` / `-column` / `-area` takes: the start's name alone,
/// else `auto` (CSS Grid 2 §8.4).
fn mirror(start: &GridLine) -> GridLine {
    match start {
        GridLine::Named(n, 0) => GridLine::Named(n.clone(), 0),
        _ => GridLine::Auto,
    }
}

/// `grid-row` / `grid-column`: `start / end`.
pub(crate) fn pair(ts: &[T], row: bool) -> Result<Vec<Style>, Problem> {
    let parts: Vec<&[T]> = ts.split(|t| t.tok == Tok::Slash).collect();
    if parts.len() > 2 || parts.iter().any(|p| p.is_empty()) {
        return Err(whole(ts, "`grid-row` and `grid-column` take `start / end`"));
    }
    let start = line(parts[0])?;
    let end = match parts.get(1) {
        Some(p) => line(p)?,
        None => mirror(&start),
    };
    Ok(if row {
        vec![Style::GridRowStart(start), Style::GridRowEnd(end)]
    } else {
        vec![Style::GridColumnStart(start), Style::GridColumnEnd(end)]
    })
}

/// `grid-area`: `row-start / column-start / row-end / column-end`.
pub(crate) fn area(ts: &[T]) -> Result<Vec<Style>, Problem> {
    let parts: Vec<&[T]> = ts.split(|t| t.tok == Tok::Slash).collect();
    if parts.len() > 4 || parts.iter().any(|p| p.is_empty()) {
        return Err(whole(
            ts,
            "`grid-area` takes a name, or up to four lines separated by `/`",
        ));
    }
    let row_start = line(parts[0])?;
    let column_start = match parts.get(1) {
        Some(p) => line(p)?,
        None => mirror(&row_start),
    };
    let row_end = match parts.get(2) {
        Some(p) => line(p)?,
        None => mirror(&row_start),
    };
    let column_end = match parts.get(3) {
        Some(p) => line(p)?,
        None => mirror(&column_start),
    };
    Ok(vec![
        Style::GridRowStart(row_start),
        Style::GridColumnStart(column_start),
        Style::GridRowEnd(row_end),
        Style::GridColumnEnd(column_end),
    ])
}

/// The longhands `grid-template` sets, from the rows, the columns and the areas.
fn template_styles(
    rows: GridTemplate,
    columns: GridTemplate,
    areas: Option<GridAreas>,
) -> Vec<Style> {
    vec![
        Style::GridTemplateRows(rows),
        Style::GridTemplateColumns(columns),
        Style::GridTemplateAreas(areas),
    ]
}

/// `grid-template`: `none`, `<rows> / <columns>`, or rows of `[names]? "areas" <track>? [names]?`
/// then `/ <columns>`.
pub(crate) fn grid_template(ts: &[T]) -> Result<Vec<Style>, Problem> {
    if let [t] = ts
        && t.ident() == Some("none")
    {
        return Ok(template_styles(
            GridTemplate::default(),
            GridTemplate::default(),
            None,
        ));
    }
    let parts: Vec<&[T]> = ts.split(|t| t.tok == Tok::Slash).collect();
    let has_strings = ts.iter().any(|t| matches!(t.tok, Tok::Str(_)));
    if !has_strings {
        let [rows, columns] = parts.as_slice() else {
            return Err(whole(
                ts,
                "`grid-template` takes `<rows> / <columns>`, or strings of areas",
            ));
        };
        return Ok(template_styles(template(rows)?, template(columns)?, None));
    }
    let (left, columns) = match parts.as_slice() {
        [l] => (*l, GridTemplate::default()),
        [l, c] => {
            let columns = template(c)?;
            if columns
                .items
                .iter()
                .any(|i| matches!(i, GridComponent::Repeat { .. }))
            {
                return Err(whole(
                    c,
                    "with areas, `grid-template`'s columns are plain tracks: no `repeat()`",
                ));
            }
            (*l, columns)
        }
        _ => return Err(whole(ts, "`grid-template` takes one `/`")),
    };
    // Rows: each string, the track after it (or `auto`), the names around it. A row is open
    // from its string to its track; a name set or the next string closes it with `auto`.
    let mut rows_items = Vec::new();
    let mut names: Vec<Vec<String>> = vec![Vec::new()];
    let mut named = false;
    let mut strings: Vec<(Vec<Option<String>>, &T)> = Vec::new();
    let mut open = false;
    let close = |rows_items: &mut Vec<GridComponent>, names: &mut Vec<Vec<String>>, t: Track| {
        rows_items.push(GridComponent::Single(t));
        names.push(Vec::new());
    };
    for t in left {
        if let Some(set) = line_names(t)? {
            if open {
                close(&mut rows_items, &mut names, Track::Auto);
                open = false;
            }
            named |= !set.is_empty();
            if let Some(last) = names.last_mut() {
                last.extend(set);
            }
            continue;
        }
        if let Tok::Str(s) = &t.tok {
            if open {
                close(&mut rows_items, &mut names, Track::Auto);
            }
            strings.push((cells(s).map_err(|m| t.problem(m))?, t));
            open = true;
            continue;
        }
        if !open {
            return Err(
                t.problem("in `grid-template` a row's track comes after its string of areas")
            );
        }
        close(&mut rows_items, &mut names, track(t)?);
        open = false;
    }
    if open {
        close(&mut rows_items, &mut names, Track::Auto);
    }
    let rows = GridTemplate {
        items: rows_items,
        names: if named { names } else { Vec::new() },
    };
    Ok(template_styles(rows, columns, Some(areas_of(&strings)?)))
}

/// `grid`: a `grid-template`, or `<rows> / auto-flow dense? <auto-columns>?`, or `auto-flow
/// dense? <auto-rows>? / <columns>`; it resets every grid longhand it doesn't set.
pub(crate) fn grid(ts: &[T]) -> Result<Vec<Style>, Problem> {
    let auto_flow = |side: &[T]| side.iter().any(|t| t.ident() == Some("auto-flow"));
    let parts: Vec<&[T]> = ts.split(|t| t.tok == Tok::Slash).collect();
    let mut out = Vec::new();
    let (flow, rows, columns, auto_rows, auto_columns) = match parts.as_slice() {
        [l, r] if auto_flow(r) => {
            let (dense, rest) = flow_words(r)?;
            let flow = if dense {
                GridAutoFlow::ColumnDense
            } else {
                GridAutoFlow::Column
            };
            let auto_columns = if rest.is_empty() {
                vec![Track::Auto]
            } else {
                auto_tracks(&rest)?
            };
            (
                flow,
                template(l)?,
                GridTemplate::default(),
                vec![Track::Auto],
                auto_columns,
            )
        }
        [l, r] if auto_flow(l) => {
            let (dense, rest) = flow_words(l)?;
            let flow = if dense {
                GridAutoFlow::RowDense
            } else {
                GridAutoFlow::Row
            };
            let auto_rows = if rest.is_empty() {
                vec![Track::Auto]
            } else {
                auto_tracks(&rest)?
            };
            (
                flow,
                GridTemplate::default(),
                template(r)?,
                auto_rows,
                vec![Track::Auto],
            )
        }
        _ => {
            out.extend(grid_template(ts)?);
            out.push(Style::GridAutoRows(vec![Track::Auto]));
            out.push(Style::GridAutoColumns(vec![Track::Auto]));
            out.push(Style::GridAutoFlow(GridAutoFlow::Row));
            return Ok(out);
        }
    };
    out.extend(template_styles(rows, columns, None));
    out.push(Style::GridAutoRows(auto_rows));
    out.push(Style::GridAutoColumns(auto_columns));
    out.push(Style::GridAutoFlow(flow));
    Ok(out)
}

/// `auto-flow dense?` (in either order) and the tracks after it.
fn flow_words(side: &[T]) -> Result<(bool, Vec<T>), Problem> {
    let mut dense = false;
    let mut rest = Vec::new();
    for t in side {
        match t.ident() {
            Some("auto-flow") => {}
            Some("dense") => dense = true,
            _ => rest.push(t.clone()),
        }
    }
    Ok((dense, rest))
}

/// `justify-items`: `normal` (and `legacy`) is no value; `left` and `right` are `start` and
/// `end` (left to right: no right-to-left yet).
pub(crate) fn justify_items(t: &T, items: bool) -> Result<Option<AlignItems>, Problem> {
    let name = if items {
        "justify-items"
    } else {
        "justify-self"
    };
    let Some(i) = t.ident() else {
        return Err(t.problem(format!("`{name}` takes a keyword")));
    };
    Ok(match i {
        // `justify-items: normal` is the initial value; `justify-self: normal` is not `auto`
        // (the parent's `justify-items`) but the layout mode's default, as `align-self`.
        "normal" if items => None,
        "normal" => Some(AlignItems::Normal),
        "legacy" if items => None,
        "auto" if !items => None,
        "left" | "self-start" => Some(AlignItems::Start),
        "right" | "self-end" => Some(AlignItems::End),
        _ => Some(AlignItems::from_name(i).ok_or_else(|| {
            t.problem(format!("`{i}` is not a value of `{name}`"))
                .maybe_help(crate::suggest::did_you_mean(
                    i,
                    [
                        "normal", "stretch", "start", "end", "center", "baseline", "left", "right",
                    ],
                ))
        })?),
    })
}

/// `place-items: <align-items> <justify-items>?`, `place-self`.
pub(crate) fn place_items(ts: &[T], items: bool) -> Result<Vec<Style>, Problem> {
    let (a, j) = match ts {
        [a] => (a, a),
        [a, j] => (a, j),
        _ => {
            return Err(whole(
                ts,
                "`place-items` and `place-self` take one or two keywords",
            ));
        }
    };
    // The align half is always declared, `normal` and `auto` too: `place-self: auto` after
    // `align-self: center` gives the item its parent's alignment back.
    let (name, i) = match a.ident() {
        Some(i) => (if items { "align-items" } else { "align-self" }, i),
        None => return Err(a.problem("a keyword")),
    };
    let bad = || a.problem(format!("`{i}` is not a value of `{name}`"));
    Ok(if items {
        let a = AlignItems::from_name(i).ok_or_else(bad)?;
        vec![
            Style::AlignItems(a),
            Style::JustifyItems(justify_items(j, items)?),
        ]
    } else {
        let a = AlignSelf::from_name(i).ok_or_else(bad)?;
        vec![
            Style::AlignSelf(a),
            Style::JustifySelf(justify_items(j, items)?),
        ]
    })
}

/// `place-content: <align-content> <justify-content>?`.
pub(crate) fn place_content(ts: &[T]) -> Result<Vec<Style>, Problem> {
    let (a, j) = match ts {
        [a] => (a, a),
        [a, j] => (a, j),
        _ => return Err(whole(ts, "`place-content` takes one or two keywords")),
    };
    let content = |t: &T| -> Result<AlignContent, Problem> {
        let i = t.ident().unwrap_or("");
        AlignContent::from_name(i)
            .ok_or_else(|| t.problem(format!("`{i}` is not a value of `place-content`")))
    };
    Ok(vec![
        Style::AlignContent(content(a)?),
        Style::JustifyContent(content(j)?),
    ])
}

/// `order`: an integer.
pub(crate) fn order(t: &T) -> Result<Style, Problem> {
    value::integer(t)
        .map(Style::Order)
        .ok_or_else(|| t.problem("`order` takes an integer"))
}

/// `fit-content()` of a length-percentage, for tests.
#[cfg(test)]
fn fit(v: css_schema::LengthPercentage) -> Track {
    Track::FitContent(v)
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;
    use css_schema::Length;

    fn ts(text: &str) -> Vec<T> {
        crate::grammar::value::tokens(text).unwrap()
    }

    #[test]
    fn track_lists() {
        let t = template(&ts(
            "[full-start] 1fr [content-start] minmax(0, 60rem) [content-end] 1fr [full-end]",
        ))
        .unwrap();
        assert_eq!(t.items.len(), 3);
        assert_eq!(t.names[0], vec!["full-start".to_owned()]);
        assert_eq!(t.names[3], vec!["full-end".to_owned()]);
        let t = template(&ts("repeat(auto-fill, minmax(160px, 1fr))")).unwrap();
        assert!(matches!(
            &t.items[0],
            GridComponent::Repeat { count: RepeatCount::AutoFill, tracks, .. } if tracks.len() == 1
        ));
        let t = template(&ts("repeat(2, [a] 1fr [b]) fit-content(40%)")).unwrap();
        assert_eq!(
            t.items[1],
            GridComponent::Single(fit(css_schema::LengthPercentage::Percent(40.0)))
        );
        assert!(
            template(&ts("repeat(auto-fill, 1fr)"))
                .unwrap_err()
                .message
                .contains("definite")
        );
        assert!(
            template(&ts("repeat(auto-fill, 100px) 1fr"))
                .unwrap_err()
                .message
                .contains("definite")
        );
        assert!(template(&ts("repeat(auto-fit, 10px) repeat(auto-fill, 10px)")).is_err());
        assert!(
            template(&ts("minmax(1fr, 2fr)"))
                .unwrap_err()
                .message
                .contains("`fr`")
        );
        assert_eq!(template(&ts("none")).unwrap(), GridTemplate::default());
        assert_eq!(
            auto_tracks(&ts("100px auto")).unwrap(),
            vec![Track::Length(Length::px(100.0)), Track::Auto]
        );
    }

    #[test]
    fn areas_are_rectangles() {
        let a = areas(&ts("\"head head\" \"nav main\" \". main\""))
            .unwrap()
            .unwrap();
        assert_eq!((a.rows, a.columns), (3, 2));
        let main = a.areas.iter().find(|a| a.name == "main").unwrap();
        assert_eq!(
            (
                main.row_start,
                main.row_end,
                main.column_start,
                main.column_end
            ),
            (2, 4, 2, 3)
        );
        assert!(
            areas(&ts("\"a b a\""))
                .unwrap_err()
                .message
                .contains("rectangle")
        );
        assert!(
            areas(&ts("\"a b\" \"c\""))
                .unwrap_err()
                .message
                .contains("same number")
        );
        assert_eq!(areas(&ts("\"a...b\"")).unwrap().unwrap().columns, 3);
    }

    #[test]
    fn lines_and_shorthands() {
        assert_eq!(line(&ts("-1")).unwrap(), GridLine::Line(-1));
        assert_eq!(line(&ts("span 2")).unwrap(), GridLine::Span(2));
        assert_eq!(
            line(&ts("span col")).unwrap(),
            GridLine::NamedSpan("col".into(), 1)
        );
        assert_eq!(
            line(&ts("col 3")).unwrap(),
            GridLine::Named("col".into(), 3)
        );
        assert_eq!(
            line(&ts("main")).unwrap(),
            GridLine::Named("main".into(), 0)
        );
        assert!(line(&ts("0")).is_err());
        assert_eq!(
            area(&ts("main")).unwrap(),
            vec![
                Style::GridRowStart(GridLine::Named("main".into(), 0)),
                Style::GridColumnStart(GridLine::Named("main".into(), 0)),
                Style::GridRowEnd(GridLine::Named("main".into(), 0)),
                Style::GridColumnEnd(GridLine::Named("main".into(), 0)),
            ]
        );
        assert_eq!(
            pair(&ts("2 / span 3"), false).unwrap(),
            vec![
                Style::GridColumnStart(GridLine::Line(2)),
                Style::GridColumnEnd(GridLine::Span(3))
            ]
        );
        let g = grid_template(&ts("\"a a\" 40px \"b c\" 1fr / 1fr 2fr")).unwrap();
        assert!(matches!(&g[0], Style::GridTemplateRows(r) if r.items.len() == 2));
        assert!(matches!(&g[2], Style::GridTemplateAreas(Some(a)) if a.columns == 2));
        let g = grid(&ts("auto-flow dense 100px / repeat(3, 1fr)")).unwrap();
        assert!(g.contains(&Style::GridAutoFlow(GridAutoFlow::RowDense)));
        assert!(g.contains(&Style::GridAutoRows(vec![Track::Length(Length::px(100.0))])));
    }
}
