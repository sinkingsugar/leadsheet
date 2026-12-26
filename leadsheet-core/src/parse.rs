//! Text → [`Document`] (the faithful AST), then [`Document::resolve`] →
//! `QSong`. The inverse of [`crate::emit`]; the renderer's front door.
//!
//! Three bar-body forms, matching the emitter:
//!
//! - Melodic: `P1 bass | A,,4 ^F2 z2 [CEG]4 |` (voices with `&`, ties `-`,
//!   fractions `e/2`, tuplet groups `(3 C D E)4`)
//! - Chordal: `P3 piano* | Am . F G7 |` — `*` marks chord mode; 1 column =
//!   1 beat, `.` holds, `z` rests; symbols render as canonical voicings.
//! - Drums: a `P2 drums` line followed by indented lanes `K |x...x...|`.
//!
//! A pattern may carry a name instead of `P<n>` (`groove drums`), spelled
//! the same way in rows and after `~`.
//!
//! Notes can also be placed directly with `b<n>` instead of `P<n>` +
//! arrangement (handy when writing by hand). Arrangement rows may carry a
//! label (`chorus: [P1+P2] x4`); labels are source content on the
//! Document. `[z]` is a silent bar.
//!
//! Tolerant of whitespace and of anything after the closing `|`
//! (dropped, canonical form is the product). Own-line `//` comments are
//! durable annotations: they attach to the next construct and survive
//! the emit loop (the contract lives on [`crate::doc::Document`]). Strict
//! about what matters: unknown instruments, patterns or header fields,
//! bad tokens, and voices that don't sum to a full bar are hard errors
//! carrying a structured [`Diagnostic`] (code, line/col, message,
//! suggestion) precise enough for an LLM to repair the text from the
//! diagnostic alone. All validation happens HERE, line-accurately;
//! `resolve()` on a parsed Document does not fail.

use crate::chord;
use crate::doc::{
    AutoLane, Bind, BindScope, ChordCol, DirectItem, Document, DrumsBody, Header, Instrument,
    Keyframe, LaneItem, MelodicBar, PatternBody, PatternDef, Row, TimelineItem,
    pattern_name_problem,
};
use crate::drums::{
    self, LANE_ACCENT, LANE_D2, LANE_D3, LANE_D4, LANE_EMPTY, LANE_GHOST, LANE_HIT,
};
use crate::error::{Diagnostic, Error};
use crate::grid::{Ease, ExternKind, MusicalTime, QSong, TICKS_PER_SIXTEENTH, Target};
use crate::key::Key;
use crate::notation;
use std::collections::{HashMap, HashSet};

/// Hard ceilings against pathological input — parse must stay panic-free
/// with bounded time and memory on garbage. No real song gets anywhere
/// close (100k bars ≈ two days of 4/4 at 120 BPM).
const MAX_BARS: u32 = 100_000;
const MAX_METER_NUMERATOR: u32 = 64;

/// A diagnostic under construction: everything except the location, which
/// the line loop fills in (finding `at` on the raw line for the column).
struct Raw {
    code: &'static str,
    msg: String,
    hint: Option<String>,
    at: Option<String>,
    /// `at` is a whole stack entry of an arrangement row.
    in_row: bool,
}

fn raw(code: &'static str, msg: impl Into<String>) -> Raw {
    Raw { code, msg: msg.into(), hint: None, at: None, in_row: false }
}

impl Raw {
    fn hint(mut self, h: impl Into<String>) -> Self {
        self.hint = Some(h.into());
        self
    }

    fn at(mut self, t: impl Into<String>) -> Self {
        self.at = Some(t.into());
        self
    }

    fn in_row(mut self) -> Self {
        self.in_row = true;
        self
    }
}

/// Byte offset of the stack entry `t`, not of a label or a longer name
/// that merely contains it.
fn find_in_row(line: &str, t: &str) -> Option<usize> {
    let open = line.find('[')?;
    let edge = |c: Option<char>| c.is_none_or(|c| "[]+ \t".contains(c));
    line.match_indices(t).map(|(i, _)| i).find(|&i| {
        i > open && edge(line[..i].chars().next_back()) && edge(line[i + t.len()..].chars().next())
    })
}

/// Locate `r.at` on the raw line and produce the final error.
fn diag(lineno: usize, raw_line: &str, r: Raw) -> Error {
    // A heading may contain or even equal the offending instrument or base.
    // Use the original spelling (including indentation and zero-padded IDs).
    let col = match r.code {
        "unknown-instrument" | "not-a-kit" => raw_line
            .trim_start()
            .split_once(char::is_whitespace)
            .map(|(_, rest)| raw_line.len() - rest.trim_start().len()),
        "unknown-pattern" if !r.in_row => raw_line.find('~').map(|i| i + 1),
        "bad-variant" if r.at.is_none() => raw_line.find('~').map(|i| i + 1),
        _ => {
            r.at.as_deref()
                .and_then(|t| if r.in_row { find_in_row(raw_line, t) } else { raw_line.find(t) })
        }
    }
    .map(|i| i + 1)
    .unwrap_or(0);
    Error::Parse(Diagnostic { code: r.code, line: lineno, col, message: r.msg, suggestion: r.hint })
}

const MUSIC_LINE_SHAPE: &str =
    "music lines look like `P1 name | tokens |` (pattern) or `b3 name | tokens |` (direct bar)";
const TOKEN_SHAPE: &str = "melodic tokens are a pitch (A-G/a-g with ^ _ = accidentals, , ' \
                           octaves), a cell count, and an optional `-` tie: ^F2, [CEG]4-, z8";

/// Split `name`, `name*`, `name@mf`, `name*@mf` into (name, chordal, base).
fn parse_inst_token(tok: &str) -> Result<(&str, bool, u8), Raw> {
    let (left, base) = match tok.split_once('@') {
        None => (tok, notation::DEFAULT_VEL),
        Some((left, dynamic)) => (
            left,
            notation::dynamic_to_vel(dynamic).ok_or_else(|| {
                raw("unknown-dynamic", format!("unknown dynamic {dynamic:?} in {tok:?}"))
                    .hint("dynamics are @pp @p @mp @mf @f @ff (soft to loud)")
                    .at(tok)
            })?,
        ),
    };
    match left.strip_suffix('*') {
        Some(name) => Ok((name, true, base)),
        None => Ok((left, false, base)),
    }
}

fn parse_chord_cols(content: &str, cpb: u32) -> Result<Vec<ChordCol>, Raw> {
    let beats = (cpb / 4) as usize;
    let cols: Vec<&str> = content.split_whitespace().collect();
    if cols.len() != beats {
        return Err(raw(
            "bar-length",
            format!("chord line has {} columns, expected {beats} (1 per beat)", cols.len()),
        )
        .hint("chord mode (`*`) takes exactly one symbol, `.` (hold) or `z` (rest) per beat"));
    }
    let mut out = Vec::with_capacity(beats);
    let mut have_chord = false;
    for col in cols {
        out.push(match col {
            "." => {
                if !have_chord {
                    return Err(raw("hold-across-bar", "`.` hold with no chord before it").hint(
                        "a hold cannot open a bar or follow a rest — restate the chord symbol \
                         (holds never cross barlines)",
                    ));
                }
                ChordCol::Hold
            }
            "z" => {
                have_chord = false;
                ChordCol::Rest
            }
            sym => {
                let sym_parsed = chord::parse_symbol(sym).map_err(|m| {
                    raw("bad-chord", m)
                        .hint(
                            "chord symbols look like C, Am7, F/A, G7(2); a voicing that has no \
                             exact name must be written as explicit pitches, e.g. [CEG]4",
                        )
                        .at(sym)
                })?;
                have_chord = true;
                ChordCol::Sym(sym_parsed)
            }
        });
    }
    Ok(out)
}

/// Diagnostics-friendly cell count for a tick position ("8", "7.5").
fn cells_display(t: MusicalTime) -> String {
    let cells = t.ticks() as f64 / MusicalTime::from_sixteenths(1).ticks() as f64;
    if cells.fract() == 0.0 { format!("{cells:.0}") } else { format!("{cells}") }
}

/// Parse and validate one melodic bar: every `&` voice must sum to the
/// bar exactly (or be empty).
fn parse_melodic_bar(content: &str, cpb: u32) -> Result<MelodicBar, Raw> {
    let bar = MusicalTime::from_sixteenths(cpb).ticks();
    let mut voices = Vec::new();
    for voice in content.split('&') {
        let toks =
            notation::parse_tokens(voice).map_err(|m| raw("bad-token", m).hint(TOKEN_SHAPE))?;
        // Saturating: hostile durations must not wrap the sum.
        let mut sum = 0i64;
        for tok in &toks {
            let dur = tok.dur().ticks();
            if sum.saturating_add(dur) > bar {
                let spelled = notation::emit_token(tok);
                return Err(raw(
                    "bar-length",
                    format!(
                        "bar overflows at token {spelled:?} ({} of {cpb} cells already used)",
                        cells_display(MusicalTime(sum))
                    ),
                )
                .hint(
                    "durations sum past the bar — shorten one, or carry the note into the next \
                     bar with a tie (`-`)",
                )
                .at(spelled));
            }
            sum = sum.saturating_add(dur);
        }
        if sum != bar && sum != 0 {
            return Err(raw(
                "bar-length",
                format!("voice covers {} of {cpb} cells", cells_display(MusicalTime(sum))),
            )
            .hint(
                "every `&` voice must fill the bar exactly — pad with rests (z<n>) or adjust \
                 durations",
            ));
        }
        if !toks.is_empty() {
            voices.push(toks);
        }
    }
    Ok(MelodicBar { voices })
}

const METER_TOKEN_HINT: &str = "a meter override sits after the instrument: `P5 drums 3/4`, `b12 lead 3/4 | ... |` (N/D, \
     D = 4 or 8, numerator 1..=64)";

/// Whether a header-position token is shaped like a meter (`N/D`).
fn looks_like_meter(tok: &str) -> bool {
    tok.split_once('/').is_some_and(|(n, d)| {
        !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
            && d.bytes().all(|b| b.is_ascii_digit())
    })
}

fn parse_meter_token(tok: &str) -> Result<(u32, u32), Raw> {
    let bad = || raw("bad-meter", format!("bad meter {tok:?}")).hint(METER_TOKEN_HINT).at(tok);
    let (n, d) = tok.split_once('/').ok_or_else(bad)?;
    let n: u32 = n.parse().map_err(|_| bad())?;
    let d: u32 = d.parse().map_err(|_| bad())?;
    if d != 4 && d != 8 {
        return Err(raw("bad-meter", format!("unsupported meter {tok:?} (denominator 4 or 8)"))
            .hint(METER_TOKEN_HINT)
            .at(tok));
    }
    if n == 0 || n > MAX_METER_NUMERATOR {
        return Err(raw(
            "bad-meter",
            format!("meter numerator out of range in {tok:?} (1..={MAX_METER_NUMERATOR})"),
        )
        .at(tok));
    }
    Ok((n, d))
}

/// A pattern as the text spells it, at a definition or a reference.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PatRef {
    Num(usize),
    Name(String),
}

impl std::fmt::Display for PatRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatRef::Num(id) => write!(f, "P{id}"),
            PatRef::Name(name) => f.write_str(name),
        }
    }
}

const NAME_HINT: &str = "pattern names are case-sensitive: letters, digits, `_` or `-`, starting \
                         with a letter, e.g. `groove` (not `z`, `P3`, `b3` or a directive word)";

/// `P<n>` or a pattern name.
fn parse_pat_ref(tok: &str) -> Option<PatRef> {
    if let Some(id) = tok.strip_prefix('P').and_then(|n| n.parse().ok()) {
        return Some(PatRef::Num(id));
    }
    pattern_name_problem(tok).is_none().then(|| PatRef::Name(tok.to_string()))
}

fn parse_kin(tok: &str) -> Result<PatRef, Raw> {
    tok.strip_prefix('~').and_then(parse_pat_ref).ok_or_else(|| {
        raw("bad-variant", format!("expected ~P<n> or ~name, got {tok:?}"))
            .hint("a variant marker names its base pattern: `P8 drums ~P3`, `fill drums ~groove`")
            .at(tok)
    })
}

/// The patterns defined so far, looked up the way the text spells them.
/// A named pattern also has an internal id (`PatternDef::id`), which
/// `P<n>` must never reach.
#[derive(Default)]
struct Symbols {
    /// Internal id → index into `patterns`.
    index: HashMap<usize, usize>,
    /// Name → internal id.
    names: HashMap<String, usize>,
    /// Ids spelled `P<n>` anywhere in the file, which names must skip.
    numbered: HashSet<usize>,
    /// Last id handed to a named pattern.
    last: usize,
    lint: Option<PatternLint>,
}

#[derive(Default)]
struct PatternLint {
    used: HashSet<usize>,
    locations: Vec<(usize, usize)>,
}

impl Symbols {
    fn new(text: &str) -> Self {
        let numbered = text
            .lines()
            .filter_map(|l| l.split_whitespace().next()?.strip_prefix('P')?.parse().ok())
            .collect();
        Symbols { numbered, ..Symbols::default() }
    }

    /// The internal id of a defined pattern.
    fn get(&self, patterns: &[PatternDef], r: &PatRef) -> Option<usize> {
        match r {
            PatRef::Num(id) => {
                self.index.get(id).filter(|i| patterns[**i].name.is_none()).map(|_| *id)
            }
            PatRef::Name(name) => self.names.get(name).copied(),
        }
    }

    fn reference(&mut self, patterns: &[PatternDef], r: &PatRef) -> Option<usize> {
        let id = self.get(patterns, r)?;
        if let Some(lint) = &mut self.lint {
            lint.used.insert(id);
        }
        Some(id)
    }

    fn pattern<'a>(&self, patterns: &'a [PatternDef], id: usize) -> &'a PatternDef {
        &patterns[self.index[&id]]
    }

    /// Add a definition, giving a named one its id.
    fn define(
        &mut self,
        patterns: &mut Vec<PatternDef>,
        r: PatRef,
        mut def: PatternDef,
    ) -> Result<(), Raw> {
        if self.get(patterns, &r).is_some() {
            let hint = match r {
                PatRef::Num(_) => "every P<n> must be unique — renumber this one",
                PatRef::Name(_) => "every pattern name must be unique — rename this one",
            };
            return Err(raw("duplicate-pattern", format!("duplicate pattern {r}")).hint(hint));
        }
        match r {
            PatRef::Num(id) => def.id = id,
            PatRef::Name(name) => {
                self.last += 1;
                while self.numbered.contains(&self.last) {
                    self.last += 1;
                }
                def.id = self.last;
                self.names.insert(name.clone(), def.id);
                def.name = Some(name);
            }
        }
        self.index.insert(def.id, patterns.len());
        patterns.push(def);
        Ok(())
    }

    /// The diagnostic for a reference nothing defines.
    fn unknown(&self, patterns: &[PatternDef], r: &PatRef, what: &str) -> Raw {
        let close = match r {
            PatRef::Name(name) => {
                patterns.iter().find(|p| p.label().eq_ignore_ascii_case(name)).map(|p| p.label())
            }
            PatRef::Num(_) => None,
        };
        let hint = match close {
            Some(close) => format!("names are case-sensitive: did you mean `{close}`?"),
            None if patterns.is_empty() => "no patterns are defined yet".into(),
            None => {
                let mut numbered: Vec<usize> =
                    patterns.iter().filter(|p| p.name.is_none()).map(|p| p.id).collect();
                numbered.sort_unstable();
                let known: Vec<String> = numbered
                    .iter()
                    .map(|i| format!("P{i}"))
                    .chain(patterns.iter().filter_map(|p| p.name.clone()))
                    .collect();
                format!("defined patterns: {}", known.join(" "))
            }
        };
        let hint = match r {
            PatRef::Name(_) => format!("{hint} (a pattern is defined above its first use)"),
            PatRef::Num(_) => hint,
        };
        raw("unknown-pattern", format!("unknown {what} {r}")).hint(hint).at(r.to_string())
    }
}

/// (prefix-token, instrument, chordal?, base vel, meter, kin base, content).
type MusicLine<'a> = (&'a str, &'a str, bool, u8, Option<(u32, u32)>, Option<PatRef>, &'a str);

/// Split a `P1 bass | ... |` / `b3 piano*@mp | ... |` / `P9 piano 3/4 ~P7 | ... |`
/// line into its [`MusicLine`] parts.
fn split_music_line(line: &str) -> Result<MusicLine<'_>, Raw> {
    let (prefix, rest) = line.split_once('|').ok_or_else(|| {
        raw("bad-line", format!("expected `| ... |` in {line:?}")).hint(MUSIC_LINE_SHAPE)
    })?;
    let content = match rest.rfind('|') {
        Some(i) => &rest[..i],
        None => return Err(raw("bad-line", "missing closing `|`").hint(MUSIC_LINE_SHAPE)),
    };
    let mut parts = prefix.split_whitespace();
    let head = parts
        .next()
        .ok_or_else(|| raw("bad-line", "missing P<n>/b<n> label").hint(MUSIC_LINE_SHAPE))?;
    let inst = parts
        .next()
        .ok_or_else(|| raw("bad-line", "missing instrument name").hint(MUSIC_LINE_SHAPE))?;
    let mut meter = None;
    let mut kin = None;
    for tok in parts {
        if meter.is_none() && kin.is_none() && looks_like_meter(tok) {
            meter = Some(parse_meter_token(tok)?);
        } else if kin.is_none() {
            kin = Some(parse_kin(tok)?);
        } else {
            return Err(raw("bad-line", format!("unexpected {tok:?} before `|`"))
                .hint(MUSIC_LINE_SHAPE)
                .at(tok));
        }
    }
    let (inst, chordal, base) = parse_inst_token(inst)?;
    Ok((head, inst, chordal, base, meter, kin, content))
}

/// A drum lane line: `K |x... x.x.|` (exactly one token before `|`).
fn try_lane_line(line: &str) -> Option<(u8, &str)> {
    let (label, content) = lane_shape(line)?;
    Some((drums::lane_pitch(label)?, content))
}

/// The shape of a lane line — one bare token, then `|cells|` — regardless
/// of whether the label is a known lane.
fn lane_shape(line: &str) -> Option<(&str, &str)> {
    let (prefix, rest) = line.split_once('|')?;
    let mut toks = prefix.split_whitespace();
    let label = toks.next()?;
    if toks.next().is_some() {
        return None;
    }
    let content = &rest[..rest.rfind('|')?];
    Some((label, content))
}

const LANE_GROUP_HINT: &str = "lane tuplet groups are `(n:span strokes)` — n strokes over span \
                               cells, strokes `x`/`X`/`o`/`.`: `(3:4xxx)` is an 8th-note triplet \
                               over a beat";

fn parse_lane_items(content: &str, cpb: u32) -> Result<Vec<LaneItem>, Raw> {
    let mut items = Vec::with_capacity(cpb as usize);
    let mut width = 0u32;
    let mut chars = content.chars().peekable();
    while let Some(c) = chars.next() {
        let item = match c {
            'x' => LaneItem::Cell(LANE_HIT),
            'X' => LaneItem::Cell(LANE_ACCENT),
            'o' => LaneItem::Cell(LANE_GHOST),
            '2' => LaneItem::Cell(LANE_D2),
            '3' => LaneItem::Cell(LANE_D3),
            '4' => LaneItem::Cell(LANE_D4),
            '.' | '-' => LaneItem::Cell(LANE_EMPTY),
            '(' => {
                let mut arity = String::new();
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    arity.push(chars.next().unwrap());
                }
                let n: u8 =
                    arity.parse().ok().filter(|n| (2..=24).contains(n)).ok_or_else(|| {
                        raw("bad-lane-char", format!("bad tuplet arity {arity:?} (want 2..=24)"))
                            .hint(LANE_GROUP_HINT)
                    })?;
                if chars.next() != Some(':') {
                    return Err(raw("bad-lane-char", format!("expected `:span` after ({n}"))
                        .hint(LANE_GROUP_HINT));
                }
                let mut span_txt = String::new();
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    span_txt.push(chars.next().unwrap());
                }
                let span: u8 = span_txt
                    .parse()
                    .ok()
                    .filter(|s| (1..=cpb.min(255) as u8).contains(s))
                    .ok_or_else(|| {
                        raw("bad-lane-char", format!("bad group span {span_txt:?} (cells, 1..)"))
                            .hint(LANE_GROUP_HINT)
                    })?;
                if MusicalTime::from_sixteenths(span as u32).ticks() < n as i64 {
                    return Err(raw(
                        "bad-lane-char",
                        format!("a ({n}:{span} …) group has fewer ticks than strokes"),
                    ));
                }
                let mut members = Vec::with_capacity(n as usize);
                loop {
                    match chars.next() {
                        Some('x') => members.push(LANE_HIT),
                        Some('X') => members.push(LANE_ACCENT),
                        Some('o') => members.push(LANE_GHOST),
                        Some('.') | Some('-') => members.push(LANE_EMPTY),
                        Some(w) if w.is_whitespace() => {}
                        Some(')') => break,
                        Some(c) => {
                            return Err(raw(
                                "bad-lane-char",
                                format!("bad group stroke {c:?} (strokes are . o x X)"),
                            )
                            .hint(LANE_GROUP_HINT));
                        }
                        None => {
                            return Err(raw("bad-lane-char", "unclosed lane group — missing `)`")
                                .hint(LANE_GROUP_HINT));
                        }
                    }
                }
                if members.len() != n as usize {
                    return Err(raw(
                        "bad-lane-char",
                        format!(
                            "lane group ({n}:{span} …) has {} strokes, needs exactly {n} (use \
                             `.` for silent slots)",
                            members.len()
                        ),
                    )
                    .hint(LANE_GROUP_HINT));
                }
                if members.iter().all(|m| *m == LANE_EMPTY) {
                    return Err(raw(
                        "bad-lane-char",
                        "a lane group needs at least one sounding stroke",
                    )
                    .hint("an all-silent group is plain dots — write the cells directly"));
                }
                LaneItem::Group { n, members, span }
            }
            c if c.is_whitespace() => continue,
            c => {
                let error = raw("bad-lane-char", format!("bad lane char {c:?}"));
                if drums::lane_pitch(&c.to_string()).is_some() {
                    return Err(error.hint(format!(
                        "`{c}` is a lane label, not a cell. For that sound put `x` at this \
                         position on the `{c}` lane; use `.` for silence or `o` for a ghost hit"
                    )));
                }
                return Err(error.hint(
                    "lane cells are `.` empty, `x` hit, `X` accent, `o` ghost, `2`/`3`/`4` \
                     sub-strokes, or a `(3:4xxx)` tuplet group; spaces are cosmetic",
                ));
            }
        };
        width = width.saturating_add(item.width());
        items.push(item);
    }
    if width != cpb {
        return Err(raw("bar-length", format!("lane covers {width} cells, expected {cpb}")).hint(
            "one cell per 16th between the `|`s (a group counts its span); spaces don't count",
        ));
    }
    Ok(items)
}

struct RowRef<'a> {
    text: &'a str,
    pattern: PatRef,
    transpose: i8,
    stretch: u8,
}

fn row_ref(text: &str) -> Result<RowRef<'_>, Raw> {
    let mut parts = text.split(':').peekable();
    let pattern = parse_pat_ref(parts.next().unwrap()).ok_or_else(|| {
        raw("bad-row", format!("bad pattern ref {text:?}"))
            .hint("stack entries are P<n> or a pattern name (or z for silence)")
            .at(text)
            .in_row()
    })?;
    let bad = || {
        raw("bad-transform", format!("bad transform in {text:?}"))
        .hint("use :tN (nonzero semitones -127..127), :sN (stretch 2..16), or both in that order, e.g. P1:t-12:s2")
        .at(text).in_row()
    };
    let mut transpose = 0;
    let mut stretch = 1;
    if let Some(n) = parts.next_if(|s| s.starts_with('t')) {
        transpose =
            n[1..].parse::<i8>().ok().filter(|&v| v != 0 && v != i8::MIN).ok_or_else(bad)?;
    }
    if let Some(n) = parts.next_if(|s| s.starts_with('s')) {
        stretch = n[1..].parse::<u8>().ok().filter(|v| (2..=16).contains(v)).ok_or_else(bad)?;
    }
    if parts.next().is_some() {
        return Err(bad());
    }
    Ok(RowRef { text, pattern, transpose, stretch })
}

/// An arrangement row: `label: [P1+groove+z] x4` → (label, pattern refs, reps).
fn parse_row(line: &str) -> Result<(Option<String>, Vec<RowRef<'_>>, u32), Raw> {
    const ROW_SHAPE: &str = "arrangement rows look like `label: [P1+P2] x4` or `[z]`";
    let open = line
        .find('[')
        .ok_or_else(|| raw("bad-row", format!("expected `[` in row {line:?}")).hint(ROW_SHAPE))?;
    let label = line[..open].trim();
    if !label.is_empty() && !label.ends_with(':') {
        return Err(raw("bad-row", format!("bad row prefix {label:?}"))
            .hint("row labels end with `:`, e.g. `chorus: [P1] x4`")
            .at(label));
    }
    let label = label.strip_suffix(':').map(|l| l.trim_end().to_string());
    let rest = &line[open + 1..];
    let (inner, after) =
        rest.split_once(']').ok_or_else(|| raw("bad-row", "unclosed `[`").hint(ROW_SHAPE))?;
    let mut ids = Vec::new();
    for part in inner.split('+') {
        let part = part.trim();
        if part == "z" || part.is_empty() {
            continue;
        }
        ids.push(row_ref(part)?);
    }
    let mut after_toks = after.split_whitespace();
    let reps = match after_toks.next() {
        None => 1,
        Some(x) => {
            x.strip_prefix('x').and_then(|n| n.parse::<u32>().ok()).filter(|n| *n >= 1).ok_or_else(
                || {
                    raw("bad-row", format!("bad repeat {x:?}"))
                        .hint("repeats are written x<n> with n >= 1, e.g. x4")
                        .at(x)
                },
            )?
        }
    };
    if let Some(junk) = after_toks.next() {
        return Err(raw("bad-row", format!("unexpected {junk:?} after the row"))
            .hint(ROW_SHAPE)
            .at(junk));
    }
    Ok((label, ids, reps))
}

/// Where a drum-lane block will land once complete.
enum BlockTarget {
    Pattern(PatRef),
    Direct(u32), // bar number (1-based)
}

struct DrumBlock {
    track: usize,
    target: BlockTarget,
    /// Line the block opened on (for diagnostics at flush time).
    line: usize,
    /// Base velocity from the `@dyn` mark.
    base_vel: u8,
    /// Meter override (`P5 drums 3/4`); the block's lanes parse in it.
    meter: Option<(u32, u32)>,
    /// Variant base: lanes not listed here are inherited from it.
    variant_base: Option<PatRef>,
    lanes: Vec<(u8, Vec<LaneItem>)>,
    /// Comments above the block opener, held until flush.
    comments: Vec<String>,
}

const TICK_CAP_HINT: &str =
    "songs cap at 2^28 ticks (MIDI's delta domain) — fewer bars fit a bigger meter";

/// Meter-aware bar cap: MAX_BARS, tightened so the whole song fits the
/// renderable tick domain ([`crate::grid::MAX_SONG_TICKS`] — u28 MIDI
/// deltas; midly masks silently past them). Falls back to the flat cap
/// while no header has been seen (the parse fails later anyway).
fn bar_cap(header: Option<&Header>) -> u32 {
    header
        .map(|h| (crate::grid::MAX_SONG_TICKS / h.bar_ticks().ticks()).min(MAX_BARS as i64) as u32)
        .unwrap_or(MAX_BARS)
}

/// `P<n>` / name / `b<n>` head token → block target, with bar-number limits.
fn parse_head(head: &str) -> Result<BlockTarget, Raw> {
    if let Some(r) = parse_pat_ref(head) {
        return Ok(BlockTarget::Pattern(r));
    }
    if let Some(bar) = head.strip_prefix('b').and_then(|n| n.parse::<u32>().ok()) {
        if bar == 0 {
            return Err(raw("bad-line", "bar numbers start at 1").at(head));
        }
        if bar > MAX_BARS {
            return Err(
                raw("too-large", format!("bar {bar} is beyond the {MAX_BARS}-bar limit")).at(head)
            );
        }
        return Ok(BlockTarget::Direct(bar));
    }
    let why = pattern_name_problem(head).unwrap_or_default();
    Err(raw("bad-line", format!("expected P<n>, b<n> or a pattern name, got {head:?}: {why}"))
        .hint(format!("direct bars start with b<n> (n >= 1); {NAME_HINT}"))
        .at(head))
}

const BIND_HINT: &str = "a bind maps a name to a target: `bind cutoff = cc74` (song-level) or \
                         `bind lead.cutoff = cc74` (instrument-scoped), with an optional \
                         `[min..max]` value domain. targets: cc0..=cc127, bend, at, poly<note>, \
                         nrpn<n>, rpn<n>, prog, or opaque vst3:/clap:/osc:/host:<path>";

/// `bind name = target [min..max]` or `bind inst.name = target` (the
/// `bind` keyword already stripped). A dotted left side scopes the bind to
/// that instrument (innermost wins); a plain name is song-level. The
/// optional `[min..max]` value domain remaps at render.
fn parse_bind(spec: &str, track_index: &HashMap<String, usize>) -> Result<Bind, Raw> {
    let (lhs, rhs) = spec.split_once('=').ok_or_else(|| {
        raw("bad-bind", format!("bind needs `name = target`: {spec:?}")).hint(BIND_HINT)
    })?;
    let lhs = lhs.trim();
    let (scope, name) = match lhs.split_once('.') {
        Some((inst, name)) => {
            let inst = inst.trim();
            let idx = *track_index.get(inst).ok_or_else(|| {
                raw("bad-bind", format!("unknown instrument {inst:?} in scoped bind"))
                    .hint(BIND_HINT)
                    .at(inst)
            })?;
            (BindScope::Instrument(idx), name.trim())
        }
        None => (BindScope::Song, lhs),
    };
    if !crate::doc::valid_name(name) {
        return Err(raw("bad-bind", format!("bad bind name {name:?} (letters, digits, _ or -)"))
            .hint(BIND_HINT)
            .at(name));
    }
    // Split the target from an optional trailing `[min..max]` domain.
    let rhs = rhs.trim();
    let (target_str, domain) = match rhs.split_once('[') {
        None => (rhs, None),
        Some((tgt, dom)) => (tgt.trim(), Some(parse_domain(dom, rhs)?)),
    };
    Ok(Bind {
        scope,
        name: name.to_string(),
        target: parse_target(target_str)?,
        domain,
        comments: Vec::new(),
    })
}

/// A `min..max]` value-domain body (the opening `[` already stripped):
/// two decimal bounds with `min < max`, both on the decimal grid.
fn parse_domain(dom: &str, whole: &str) -> Result<(f64, f64), Raw> {
    let bad = || raw("bad-bind", format!("domain must be `[min..max]`: {whole:?}")).hint(BIND_HINT);
    let dom = dom.trim_end().strip_suffix(']').ok_or_else(bad)?;
    let (lo, hi) = dom.split_once("..").ok_or_else(bad)?;
    let parse_bound = |s: &str| s.trim().parse::<f64>().ok().filter(|v: &f64| v.is_finite());
    let lo = parse_bound(lo).ok_or_else(bad)?;
    let hi = parse_bound(hi).ok_or_else(bad)?;
    if !crate::grid::domain_is_canonical(Some((lo, hi))) {
        return Err(raw(
            "bad-bind",
            format!("domain [{lo}..{hi}] needs min < max, both on the decimal grid"),
        )
        .hint(BIND_HINT));
    }
    Ok((lo, hi))
}

/// A `bind` target: a MIDI destination (`cc<n>`, `bend`, `at`,
/// `nrpn<param>`) or an opaque beyond-MIDI intent (`vst3:`/`clap:`/`osc:`/
/// `host:` + a path). Non-MIDI targets render to nothing (carried as
/// intent); MIDI targets render on the track's channel.
fn parse_target(t: &str) -> Result<Target, Raw> {
    let bad = || raw("bad-bind", format!("unknown bind target {t:?}")).hint(BIND_HINT).at(t);
    if let Some(n) = t.strip_prefix("cc") {
        let n = n.parse::<u8>().ok().filter(|n| *n <= 127).ok_or_else(|| {
            raw("bad-bind", format!("bad controller number in {t:?} (cc0..=cc127)"))
                .hint(BIND_HINT)
                .at(t)
        })?;
        return Ok(Target::Cc(n));
    }
    if t == "bend" {
        return Ok(Target::PitchBend);
    }
    if t == "at" {
        return Ok(Target::ChannelPressure);
    }
    if t == "prog" {
        return Ok(Target::Program);
    }
    if let Some(n) = t.strip_prefix("poly") {
        let n = n.parse::<u8>().ok().filter(|n| *n <= 127).ok_or_else(|| {
            raw("bad-bind", format!("bad poly-aftertouch note in {t:?} (poly0..=poly127)"))
                .hint(BIND_HINT)
                .at(t)
        })?;
        return Ok(Target::PolyPressure(n));
    }
    // NRPN / RPN share a 14-bit parameter; the `n` prefix disambiguates.
    for (tag, mk) in
        [("nrpn", Target::Nrpn as fn(u16) -> Target), ("rpn", Target::Rpn as fn(u16) -> Target)]
    {
        if let Some(p) = t.strip_prefix(tag) {
            let p = p.parse::<u16>().ok().filter(|p| *p <= 16383).ok_or_else(|| {
                raw("bad-bind", format!("bad {tag} parameter in {t:?} ({tag}0..={tag}16383)"))
                    .hint(BIND_HINT)
                    .at(t)
            })?;
            return Ok(mk(p));
        }
    }
    for kind in [ExternKind::Vst3, ExternKind::Clap, ExternKind::Osc, ExternKind::Host] {
        if let Some(path) = t.strip_prefix(kind.tag()).and_then(|r| r.strip_prefix(':')) {
            if !crate::doc::valid_extern_path(path) {
                return Err(raw(
                    "bad-bind",
                    format!("extern path {path:?} must be non-empty graphic ASCII (no spaces)"),
                )
                .hint(BIND_HINT)
                .at(t));
            }
            return Ok(Target::Extern { kind, path: path.to_string() });
        }
    }
    Err(bad())
}

const AUTO_HINT: &str = "an automation lane is `@name { pos:value [ease] ... }`: positions are \
                         16th cells or lowest-terms fractions (`8`, `1/2`, `17/2`), values are \
                         decimals, eases are `lin` (default), `hold`, `smooth`, `exp:k` or \
                         `bez:x1,y1,x2,y2`, e.g. `@cutoff { 0:0 8:100 smooth 16:40 }`";

/// Parse a keyframe position: whole 16th cells or a lowest-terms fraction
/// of a cell (`8`, `1/2`, `17/2`) — tick-exact, non-negative, no decimals
/// (time is rational, not analog). Mirrors note-duration spelling.
fn parse_cell_pos(s: &str, tok: &str) -> Result<MusicalTime, Raw> {
    let bad = || {
        raw("bad-automation", format!("bad keyframe position {s:?} (cells or a fraction like 1/2)"))
            .hint(AUTO_HINT)
            .at(tok)
    };
    let ticks: i64 = if let Some((n, d)) = s.split_once('/') {
        let num: i64 = n.parse().ok().filter(|v: &i64| *v >= 0).ok_or_else(bad)?;
        let den: i64 = d.parse().ok().filter(|v: &i64| (1..=960).contains(v)).ok_or_else(bad)?;
        let raw_ticks = num.checked_mul(TICKS_PER_SIXTEENTH).ok_or_else(bad)?;
        if raw_ticks % den != 0 {
            return Err(raw(
                "bad-automation",
                format!("position {s} doesn't land on the tick grid ({TICKS_PER_SIXTEENTH}/cell)"),
            )
            .hint(AUTO_HINT)
            .at(tok));
        }
        raw_ticks / den
    } else {
        let cells: i64 = s.parse().ok().filter(|v: &i64| *v >= 0).ok_or_else(bad)?;
        cells.checked_mul(TICKS_PER_SIXTEENTH).ok_or_else(bad)?
    };
    Ok(MusicalTime(ticks))
}

/// An easing keyword — `lin`, `hold`, `smooth`, or `exp:k` — or `None`
/// when the token isn't one (a `pos:value` keyframe). A malformed `exp:k`
/// (non-numeric, zero, out of range, or off the decimal grid) is an error,
/// not a fall-through to keyframe parsing.
fn parse_ease_token(tok: &str) -> Result<Option<Ease>, Raw> {
    match tok {
        "lin" => Ok(Some(Ease::Lin)),
        "hold" => Ok(Some(Ease::Hold)),
        "smooth" => Ok(Some(Ease::Smooth)),
        _ if tok.starts_with("exp:") => {
            let k = tok.strip_prefix("exp:").unwrap();
            let k = k.parse::<f64>().ok().filter(|v: &f64| v.is_finite()).ok_or_else(|| {
                raw("bad-automation", format!("bad exp tension {k:?}")).hint(AUTO_HINT).at(tok)
            })?;
            let ease = Ease::Exp(k);
            if !ease.is_canonical() {
                return Err(raw(
                    "bad-automation",
                    format!(
                        "exp tension {k} must be nonzero, at most {} in magnitude, and on the \
                         {}-decimal grid",
                        crate::grid::EXP_TENSION_MAX,
                        crate::grid::VALUE_DECIMALS
                    ),
                )
                .hint(AUTO_HINT)
                .at(tok));
            }
            Ok(Some(ease))
        }
        _ if tok.starts_with("bez:") => {
            let args = tok.strip_prefix("bez:").unwrap();
            let parts: Vec<&str> = args.split(',').collect();
            let [x1, y1, x2, y2] = parts.as_slice() else {
                return Err(raw(
                    "bad-automation",
                    format!("bez needs four params: bez:x1,y1,x2,y2, got {tok:?}"),
                )
                .hint(AUTO_HINT)
                .at(tok));
            };
            let mut nums = [0.0f64; 4];
            for (slot, s) in nums.iter_mut().zip([x1, y1, x2, y2]) {
                *slot = s.parse::<f64>().ok().filter(|v: &f64| v.is_finite()).ok_or_else(|| {
                    raw("bad-automation", format!("bad bezier param {s:?}")).hint(AUTO_HINT).at(tok)
                })?;
            }
            let ease = Ease::Bez(nums[0], nums[1], nums[2], nums[3]);
            if !ease.is_canonical() {
                return Err(raw(
                    "bad-automation",
                    format!(
                        "bezier params must be on the {}-decimal grid with x1,x2 in [0,1]",
                        crate::grid::VALUE_DECIMALS
                    ),
                )
                .hint(AUTO_HINT)
                .at(tok));
            }
            Ok(Some(ease))
        }
        _ => Ok(None),
    }
}

/// `@name { pos:value [ease] ... }` — one automation lane (the `@` already
/// stripped). Keyframes sort by position (canonical); an ease token
/// (`lin`/`hold`/`smooth`/`exp:k`) sets the *preceding* keyframe's
/// ease-to-next; the last keyframe's ease is normalized away (nothing
/// follows it), keeping emission a fixpoint.
fn parse_auto_lane(rest: &str) -> Result<AutoLane, Raw> {
    let (name, body) = rest.split_once('{').ok_or_else(|| {
        raw("bad-automation", format!("automation lane needs `{{ … }}`: {rest:?}")).hint(AUTO_HINT)
    })?;
    let name = name.trim();
    if !crate::doc::valid_name(name) {
        return Err(raw("bad-automation", format!("bad automation name {name:?}"))
            .hint(AUTO_HINT)
            .at(name));
    }
    let body = body.trim_end().strip_suffix('}').ok_or_else(|| {
        raw("bad-automation", "unclosed automation lane — missing `}`").hint(AUTO_HINT)
    })?;
    let mut keys: Vec<Keyframe> = Vec::new();
    for tok in body.split_whitespace() {
        if let Some(ease) = parse_ease_token(tok)? {
            keys.last_mut()
                .ok_or_else(|| {
                    raw("bad-automation", format!("ease {tok:?} before any keyframe"))
                        .hint(AUTO_HINT)
                })?
                .ease = ease;
            continue;
        }
        let (pos, val) = tok.split_once(':').ok_or_else(|| {
            raw("bad-automation", format!("expected `pos:value` or an ease, got {tok:?}"))
                .hint(AUTO_HINT)
                .at(tok)
        })?;
        let at = parse_cell_pos(pos, tok)?;
        let value = val.parse::<f64>().ok().filter(|v: &f64| v.is_finite()).ok_or_else(|| {
            raw("bad-automation", format!("bad keyframe value {val:?}")).hint(AUTO_HINT).at(tok)
        })?;
        if !crate::grid::value_is_canonical(value) {
            return Err(raw(
                "bad-automation",
                format!(
                    "value {val} is finer than the {}-decimal grid",
                    crate::grid::VALUE_DECIMALS
                ),
            )
            .hint(format!("snap it: write `{}`", crate::grid::value_text(value)))
            .at(tok));
        }
        keys.push(Keyframe { at, value, ease: Ease::Lin });
    }
    if keys.is_empty() {
        return Err(raw("bad-automation", "automation lane has no keyframes").hint(AUTO_HINT));
    }
    keys.sort_by_key(|k| k.at);
    if let Some(w) = keys.windows(2).find(|w| w[0].at == w[1].at) {
        return Err(raw(
            "bad-automation",
            format!("two keyframes at position {}", crate::grid::pos_text(w[0].at)),
        )
        .hint(AUTO_HINT));
    }
    if let Some(last) = keys.last_mut() {
        last.ease = Ease::Lin;
    }
    Ok(AutoLane { name: name.to_string(), keys, comments: Vec::new() })
}

/// Where the next `@` automation lane attaches (index into `patterns` or
/// `timeline`).
#[derive(Clone, Copy)]
enum AutoDef {
    Pattern(usize),
    Direct(usize),
}

/// Parse `.ls` text into its faithful AST. Every structural error is
/// caught here with a line-accurate diagnostic; the returned Document
/// resolves without error.
pub fn parse_document(text: &str) -> Result<Document, Error> {
    parse_inner(text, None)
}

/// Where a parsed [`Document`]'s constructs sit in the text (1-based
/// lines), for hosts that link sound back to source.
#[derive(Debug, Default)]
pub struct SourceLines {
    /// Pattern id → the line its definition opens on.
    pub patterns: HashMap<usize, usize>,
    /// One per [`Document::timeline`] item: the row or direct bar line.
    pub items: Vec<usize>,
}

/// [`check`] that keeps the document and where everything in it came from.
pub fn parse_traced(text: &str) -> Result<(Document, Vec<Diagnostic>, SourceLines), Error> {
    let mut warnings = Vec::new();
    let mut lines = SourceLines::default();
    let doc = parse_inner(text, Some((&mut warnings, &mut lines)))?;
    Ok((doc, warnings, lines))
}

/// Resolve as for `parse`, reporting unused definitions in source order.
/// Count references during parsing: direct melodic kin isn't retained in the AST.
pub fn check(text: &str) -> Result<(QSong, Vec<Diagnostic>), Error> {
    let mut warnings = Vec::new();
    let mut lines = SourceLines::default();
    let doc = parse_inner(text, Some((&mut warnings, &mut lines)))?;
    Ok((doc.resolve()?, warnings))
}

fn parse_inner(
    text: &str,
    report: Option<(&mut Vec<Diagnostic>, &mut SourceLines)>,
) -> Result<Document, Error> {
    let mut header: Option<Header> = None;
    let mut instruments: Vec<Instrument> = Vec::new();
    let mut track_index: HashMap<String, usize> = HashMap::new();
    let mut binds: Vec<Bind> = Vec::new();
    let mut patterns: Vec<PatternDef> = Vec::new();
    let mut symbols = Symbols::new(text);
    symbols.lint = report.as_ref().map(|_| PatternLint::default());
    let mut item_lines: Vec<usize> = Vec::new();
    let mut timeline: Vec<TimelineItem> = Vec::new();
    let mut pending: Option<DrumBlock> = None;
    let mut last_def: Option<AutoDef> = None; // where the next @ lane attaches
    let mut next_bar = 0u32; // arrangement cursor (for the MAX_BARS cap)
    // Comment lines buffered until the next construct claims them (the
    // attachment rule in [`crate::doc::Document`]'s comment contract).
    let mut comments: Vec<String> = Vec::new();
    let mut header_comments: Vec<String> = Vec::new();
    let mut instruments_comments: Vec<String> = Vec::new();

    let known_instruments = |instruments: &[Instrument]| -> String {
        if instruments.is_empty() {
            "no instruments are declared — add them to the `instruments:` header line".into()
        } else {
            format!(
                "declared instruments: {}",
                instruments.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(" ")
            )
        }
    };

    // Flushing a completed drum block, shared by the loop and EOF. The
    // variant base is validated here but lanes stay as the written diff.
    fn flush_block(
        block: DrumBlock,
        patterns: &mut Vec<PatternDef>,
        symbols: &mut Symbols,
        timeline: &mut Vec<TimelineItem>,
        bar_cap: u32,
    ) -> Result<(), Raw> {
        let mut variant_base = None;
        if let Some(r) = &block.variant_base {
            let base_id = symbols.reference(patterns, r).ok_or_else(|| {
                let e = symbols.unknown(patterns, r, "variant base");
                let known = e.hint.clone().unwrap_or_default();
                e.hint(format!(
                    "the ~ base must be a drum pattern defined earlier in the file; {known}"
                ))
            })?;
            let base = symbols.pattern(patterns, base_id);
            if base.track != block.track {
                return Err(raw(
                    "bad-variant",
                    format!("variant base {r} is a different instrument"),
                )
                .hint("a variant inherits lanes, so base and variant must share a kit"));
            }
            if !matches!(base.body, PatternBody::Drums(_)) {
                return Err(raw("bad-variant", format!("variant base {r} is not a drum pattern"))
                    .hint("drum lane inheritance needs a drum-pattern base"));
            }
            variant_base = Some(base_id);
        }
        let body = PatternBody::Drums(DrumsBody { variant_base, lanes: block.lanes });
        match block.target {
            BlockTarget::Pattern(r) => {
                let def = PatternDef {
                    id: 0, // set by `define`, as is `name`
                    name: None,
                    track: block.track,
                    base_vel: block.base_vel,
                    meter: block.meter,
                    kin: None,
                    body,
                    autos: Vec::new(),
                    comments: block.comments,
                };
                symbols.define(patterns, r, def)?;
            }
            BlockTarget::Direct(bar) => {
                if bar > bar_cap {
                    return Err(raw(
                        "too-large",
                        format!("bar {bar} is beyond the {bar_cap}-bar limit for this meter"),
                    )
                    .hint(TICK_CAP_HINT));
                }
                timeline.push(TimelineItem::Direct(DirectItem {
                    bar,
                    track: block.track,
                    base_vel: block.base_vel,
                    meter: block.meter,
                    body,
                    autos: Vec::new(),
                    comments: block.comments,
                }));
            }
        }
        Ok(())
    }

    for (lineno, raw_line) in text.lines().enumerate() {
        let lineno = lineno + 1;
        let err = |r: Raw| diag(lineno, raw_line, r);
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("//") {
            // Comments carry no music but are durable annotations: they
            // buffer here (before any block/lane handling — a comment
            // never closes a drum block) and attach to the next construct.
            comments.push(rest.trim().to_string());
            continue;
        }

        let cpb = header.as_ref().map(|h| h.cells_per_bar()).unwrap_or(16);

        // Lane lines extend a pending drum block; anything else closes it.
        if let Some(block) = &mut pending {
            if let Some((pitch, content)) = try_lane_line(line) {
                if block.lanes.iter().any(|(p, _)| *p == pitch) {
                    return Err(err(raw(
                        "duplicate-lane",
                        format!("duplicate drum lane {:?}", drums::lane_label(pitch)),
                    )
                    .hint("each lane appears once per block — merge the hits into one line")));
                }
                let block_cpb = block.meter.map(crate::grid::meter_cells).unwrap_or(cpb);
                let items = parse_lane_items(content, block_cpb).map_err(err)?;
                block.lanes.push((pitch, items));
                continue;
            }
            // A lane-shaped line with an unknown label is almost certainly a
            // typo'd lane, not the next construct.
            if let Some((label, _)) = lane_shape(line)
                && !label.starts_with('P')
                && !label.starts_with('b')
            {
                return Err(err(raw("unknown-lane", format!("unknown drum lane {label:?}"))
                    .hint(
                        "lanes: K K2 S S2 st cp h hp O C C2 Cs Cn R R2 rb T1..T6 tm cb vs B1 B2 \
                     cg1 cg2 cg3, or d<key> for any GM percussion key",
                    )
                    .at(label)));
            }
            let block = pending.take().unwrap();
            let opened = block.line;
            let was_direct = matches!(block.target, BlockTarget::Direct(_));
            flush_block(
                block,
                &mut patterns,
                &mut symbols,
                &mut timeline,
                bar_cap(header.as_ref()),
            )
            .map_err(|r| diag(opened, text.lines().nth(opened - 1).unwrap_or_default(), r))?;
            item_lines.resize(timeline.len(), opened);
            last_def = Some(if was_direct {
                AutoDef::Direct(timeline.len() - 1)
            } else {
                AutoDef::Pattern(patterns.len() - 1)
            });
        }

        if let Some(rest) = line.strip_prefix('@') {
            let mut lane = parse_auto_lane(rest).map_err(err)?;
            lane.comments = std::mem::take(&mut comments);
            match last_def {
                Some(AutoDef::Pattern(i)) => patterns[i].autos.push(lane),
                Some(AutoDef::Direct(i)) => {
                    if let TimelineItem::Direct(d) = &mut timeline[i] {
                        d.autos.push(lane);
                    }
                }
                None => {
                    return Err(err(raw(
                        "orphan-automation",
                        "automation lane with no pattern or direct bar above it",
                    )
                    .hint(
                        "put `@name { ... }` on the line(s) right after the P<n>/b<n> it belongs to",
                    )));
                }
            }
            continue;
        }

        if let Some(after) = line.strip_prefix("bind")
            && after.starts_with(|c: char| c.is_whitespace())
        {
            let mut b = parse_bind(after.trim(), &track_index).map_err(err)?;
            b.comments = std::mem::take(&mut comments);
            if binds.iter().any(|x| x.name == b.name && x.scope == b.scope) {
                return Err(err(raw(
                    "duplicate-bind",
                    format!("duplicate bind {:?} in the same scope", b.name),
                )
                .hint("each name binds once per scope (song-level, or per instrument)")));
            }
            binds.push(b);
            continue;
        }
        if line.starts_with("song:") || line.starts_with("instruments:") {
            parse_header_line(line, &mut header, &mut instruments, &mut track_index)
                .map_err(err)?;
            if line.starts_with("song:") {
                header_comments.append(&mut comments);
            } else {
                instruments_comments.append(&mut comments);
            }
            continue;
        }
        if line == "arrangement:" {
            continue;
        }
        if header.is_none() {
            return Err(err(raw("missing-header", "content before `song:` header").hint(
                "start the file with `song: NAME  tempo: 120.00  meter: 4/4  grid: 1/16` and \
                 `instruments: name:PROGRAM ...`",
            )));
        }

        // Arrangement row?
        let before_pipe = line.split('|').next().unwrap_or(line);
        if before_pipe.contains('[') {
            let (label, refs, reps) = parse_row(line).map_err(err)?;
            // Row unit = the longest pattern; 1-bar patterns repeat per bar,
            // longer ones must all agree on the unit length.
            let mut ids = Vec::with_capacity(refs.len());
            let mut unit = 1u32;
            let mut lengths = Vec::new();
            for r in &refs {
                let id = symbols.reference(&patterns, &r.pattern).ok_or_else(|| {
                    err(symbols.unknown(&patterns, &r.pattern, "pattern").at(r.text).in_row())
                })?;
                let at = crate::doc::Placement { id, transpose: r.transpose, stretch: r.stretch };
                let p = symbols.pattern(&patterns, id);
                let len = at.checked_length(p).map_err(|why| {
                    err(raw("bad-transform", format!("{}: {why}", r.text)).at(r.text).in_row())
                })?;
                unit = unit.max(len);
                ids.push(at);
                lengths.push(len);
            }
            for (entry, len) in refs.iter().zip(lengths) {
                let r = entry.text;
                if len != 1 && len != unit {
                    return Err(err(raw(
                        "pattern-length",
                        format!("{r} is {len} bars but the row unit is {unit}"),
                    )
                    .hint(
                        "in one stack, multi-bar patterns must all be the same length; 1-bar \
                         patterns repeat each bar of the unit",
                    )
                    .at(r.to_string())
                    .in_row()));
                }
            }
            let cap = bar_cap(header.as_ref());
            if next_bar as u64 + reps as u64 * unit as u64 > cap as u64 {
                return Err(err(raw(
                    "too-large",
                    format!("arrangement exceeds the {cap}-bar limit for this meter"),
                )
                .hint(TICK_CAP_HINT)));
            }
            next_bar += reps * unit;
            item_lines.push(lineno);
            timeline.push(TimelineItem::Row(Row {
                label,
                stack: ids,
                reps,
                comments: std::mem::take(&mut comments),
            }));
            last_def = None; // a row separates automation from the patterns above
            continue;
        }

        if !line.contains('|') {
            // Drum block opener: `P2 drums`, `b3 drums@p 3/4`, `P8 drums ~P3`.
            let mut parts = line.split_whitespace();
            let (head, inst) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let mut meter = None;
            let mut variant_base = None;
            let mut junk = false;
            for tok in parts {
                if meter.is_none() && variant_base.is_none() && looks_like_meter(tok) {
                    meter = Some(parse_meter_token(tok).map_err(err)?);
                } else if variant_base.is_none() {
                    variant_base = Some(parse_kin(tok).map_err(err)?);
                } else {
                    junk = true;
                    break;
                }
            }
            if junk || inst.is_empty() {
                return Err(err(raw("bad-line", format!("cannot parse {line:?}")).hint(
                    "a drum block opens with `P<n> <kit-instrument>`, `<name> <kit-instrument>` \
                     or `b<n> <kit-instrument>`, with its lanes on the following lines",
                )));
            }
            let (inst, chordal, base_vel) = parse_inst_token(inst).map_err(err)?;
            if chordal {
                return Err(err(raw("bad-line", "drum patterns cannot be chord-mode (`*`)")));
            }
            let ti = *track_index.get(inst).ok_or_else(|| {
                err(raw("unknown-instrument", format!("unknown instrument {inst:?}"))
                    .hint(known_instruments(&instruments))
                    .at(inst))
            })?;
            if !instruments[ti].is_drums {
                return Err(err(raw("not-a-kit", format!("{inst:?} is not a drum kit"))
                    .hint(format!(
                        "{inst:?} is a melodic program; drum lanes need an instrument declared \
                         as `{inst}:kit`"
                    ))
                    .at(inst)));
            }
            let target = parse_head(head).map_err(err)?;
            if matches!(target, BlockTarget::Pattern(_))
                && let Some(lint) = &mut symbols.lint
            {
                lint.locations.push((lineno, raw_line.len() - raw_line.trim_start().len() + 1));
            }
            // A redundant `4/4` under a 4/4 header normalizes away.
            let meter = meter.filter(|m| Some(*m) != header.as_ref().map(|h| h.meter));
            pending = Some(DrumBlock {
                track: ti,
                target,
                line: lineno,
                base_vel,
                meter,
                variant_base,
                lanes: Vec::new(),
                comments: std::mem::take(&mut comments),
            });
            continue;
        }

        // Pattern definition or direct bar line. `content` may span several
        // bars separated by `|`.
        let (head, inst, chordal, base_vel, meter, kin, content) =
            split_music_line(line).map_err(err)?;
        // A redundant override in the header meter normalizes away.
        let meter = meter.filter(|m| Some(*m) != header.as_ref().map(|h| h.meter));
        let line_cpb = meter.map(crate::grid::meter_cells).unwrap_or(cpb);
        let ti = *track_index.get(inst).ok_or_else(|| {
            err(raw("unknown-instrument", format!("unknown instrument {inst:?}"))
                .hint(known_instruments(&instruments))
                .at(inst))
        })?;
        // Melodic/chordal kinship is informational; just sanity-check it.
        let kin = match &kin {
            None => None,
            Some(r) => {
                let id = symbols
                    .reference(&patterns, r)
                    .ok_or_else(|| err(symbols.unknown(&patterns, r, "variant base")))?;
                if symbols.pattern(&patterns, id).track != ti {
                    return Err(err(raw(
                        "bad-variant",
                        format!("variant base {r} is a different instrument"),
                    )));
                }
                Some(id)
            }
        };
        let body = if chordal {
            let bars = content
                .split('|')
                .map(|seg| parse_chord_cols(seg, line_cpb))
                .collect::<Result<Vec<_>, Raw>>()
                .map_err(err)?;
            PatternBody::Chordal(bars)
        } else {
            let bars = content
                .split('|')
                .map(|seg| parse_melodic_bar(seg, line_cpb))
                .collect::<Result<Vec<_>, Raw>>()
                .map_err(err)?;
            PatternBody::Melodic(bars)
        };
        let line_comments = std::mem::take(&mut comments);
        match parse_head(head).map_err(err)? {
            BlockTarget::Pattern(r) => {
                let def = PatternDef {
                    id: 0, // set by `define`, as is `name`
                    name: None,
                    track: ti,
                    base_vel,
                    meter,
                    kin,
                    body,
                    autos: Vec::new(),
                    comments: line_comments,
                };
                symbols.define(&mut patterns, r, def).map_err(|e| err(e.at(head)))?;
                if let Some(lint) = &mut symbols.lint {
                    lint.locations.push((lineno, raw_line.len() - raw_line.trim_start().len() + 1));
                }
                last_def = Some(AutoDef::Pattern(patterns.len() - 1));
            }
            BlockTarget::Direct(bar) => {
                let cap = bar_cap(header.as_ref());
                if bar as u64 + body.n_bars() as u64 - 1 > cap as u64 {
                    return Err(err(raw(
                        "too-large",
                        format!("bars beyond the {cap}-bar limit for this meter"),
                    )
                    .hint(TICK_CAP_HINT)
                    .at(head)));
                }
                item_lines.push(lineno);
                timeline.push(TimelineItem::Direct(DirectItem {
                    bar,
                    track: ti,
                    base_vel,
                    meter,
                    body,
                    autos: Vec::new(),
                    comments: line_comments,
                }));
                last_def = Some(AutoDef::Direct(timeline.len() - 1));
            }
        }
    }

    let header = header.ok_or_else(|| {
        diag(
            0,
            "",
            raw("missing-header", "missing `song:` header").hint(
                "start the file with `song: NAME  tempo: 120.00  meter: 4/4  grid: 1/16` and \
                 `instruments: name:PROGRAM ...`",
            ),
        )
    })?;
    if let Some(block) = pending.take() {
        let opened = block.line;
        flush_block(block, &mut patterns, &mut symbols, &mut timeline, bar_cap(Some(&header)))
            .map_err(|r| diag(opened, text.lines().nth(opened - 1).unwrap_or_default(), r))?;
        item_lines.resize(timeline.len(), opened);
    }
    let doc = Document {
        header,
        instruments,
        binds,
        patterns,
        timeline,
        header_comments,
        instruments_comments,
        trailing_comments: comments,
    };
    // Meter overrides interact globally (stack agreement, bar claims,
    // the tick domain under mixed meters) — one authoritative pass,
    // shared with validate()/resolve(), so a parsed Document keeps the
    // "resolves without error" promise.
    crate::doc::check_bar_meters(&doc)?;
    if let (Some((out, lines)), Some(lint)) = (report, symbols.lint) {
        lines.items = item_lines;
        lines.patterns =
            doc.patterns.iter().zip(&lint.locations).map(|(p, at)| (p.id, at.0)).collect();
        debug_assert_eq!(doc.patterns.len(), lint.locations.len());
        for (pat, (line, col)) in doc.patterns.iter().zip(lint.locations) {
            if !lint.used.contains(&pat.id) {
                out.push(Diagnostic {
                    code: "unused-pattern",
                    line,
                    col,
                    message: format!("pattern {} is never referenced", pat.label()),
                    suggestion: Some(
                        "use it in an arrangement or as a ~ base; direct bars use b<n> (e.g. b9)"
                            .into(),
                    ),
                });
            }
        }
    }
    Ok(doc)
}

/// Text → compiled `QSong` (the historical entry point):
/// [`parse_document`] followed by [`Document::resolve`].
pub fn parse(text: &str) -> Result<QSong, Error> {
    parse_document(text)?.resolve()
}

fn parse_header_line(
    rest: &str,
    header: &mut Option<Header>,
    instruments: &mut Vec<Instrument>,
    track_index: &mut HashMap<String, usize>,
) -> Result<(), Raw> {
    const HEADER_SHAPE: &str =
        "the song line is `song: NAME  tempo: BPM  meter: N/D  key: K  grid: 1/16`";
    let rest = rest.trim();
    if let Some(fields) = rest.strip_prefix("song:") {
        // `song: NAME  tempo: T  meter: N/D  key: K  grid: 1/16` — the name
        // runs until the `tempo:` key (names may contain single spaces).
        let (name_part, after) = fields
            .split_once("tempo:")
            .ok_or_else(|| raw("bad-header", "header missing `tempo:`").hint(HEADER_SHAPE))?;
        let name = name_part.trim().to_string();
        let mut fields_map = HashMap::new();
        let mut it = after.split_whitespace();
        let bpm_tok = it.next().ok_or_else(|| raw("bad-tempo", "missing tempo value"))?;
        let bpm: f64 = bpm_tok
            .parse()
            .map_err(|_| raw("bad-tempo", format!("bad tempo {bpm_tok:?}")).at(bpm_tok))?;
        let mut pending: Option<&str> = None;
        while let Some(k) = pending.take().or_else(|| it.next()) {
            if k.ends_with('%') {
                // Second word of a two-word swing value.
                fields_map.insert("swing2", k);
                continue;
            }
            let v = it
                .next()
                .ok_or_else(|| raw("bad-header", format!("missing value for {k}")).at(k))?;
            if v.ends_with('%') && !k.trim_end_matches(':').eq("swing") {
                return Err(raw("bad-swing", format!("unexpected {v:?} after {k}"))
                    .hint("swing is `swing: 66%` or `swing: 16th 58%`")
                    .at(v));
            }
            fields_map.insert(k.trim_end_matches(':'), v);
            if v == "8th" || v == "16th" {
                // The percent follows as a bare token.
                if let Some(nxt) = it.next() {
                    pending = Some(nxt);
                }
            }
        }
        for k in fields_map.keys() {
            if !matches!(*k, "meter" | "key" | "swing" | "grid" | "swing2") {
                return Err(raw(
                    "unknown-header-field",
                    format!("unknown field {k:?} on the song line"),
                )
                .hint("song-line fields are: tempo, meter, key, swing, grid")
                .at(*k));
            }
        }
        if fields_map.contains_key("swing2") && !fields_map.contains_key("swing") {
            return Err(raw("bad-swing", "stray percent value without `swing:`")
                .hint("swing is `swing: 66%` or `swing: 16th 58%`"));
        }
        const METER_HINT: &str = "meter is N/D with D = 4 or 8, e.g. 4/4, 3/4, 6/8";
        let meter = match fields_map.get("meter") {
            None => (4, 4),
            Some(m) => {
                let (n, d) = m.split_once('/').ok_or_else(|| {
                    raw("bad-meter", format!("bad meter {m:?}")).hint(METER_HINT).at(*m)
                })?;
                let n: u32 = n.parse().map_err(|_| {
                    raw("bad-meter", format!("bad meter {m:?}")).hint(METER_HINT).at(*m)
                })?;
                let d: u32 = d.parse().map_err(|_| {
                    raw("bad-meter", format!("bad meter {m:?}")).hint(METER_HINT).at(*m)
                })?;
                if d != 4 && d != 8 {
                    return Err(raw("bad-meter", format!("unsupported meter {m:?}"))
                        .hint(METER_HINT)
                        .at(*m));
                }
                if n == 0 || n > MAX_METER_NUMERATOR {
                    return Err(raw(
                        "bad-meter",
                        format!(
                            "meter numerator out of range in {m:?} (1..={MAX_METER_NUMERATOR})"
                        ),
                    )
                    .at(*m));
                }
                (n, d)
            }
        };
        let key = match fields_map.get("key") {
            None => None,
            Some(k) => Some(Key::parse(k).ok_or_else(|| {
                raw("bad-key", format!("bad key {k:?}"))
                    .hint("keys look like C, F#, Bb, Am, Ebm")
                    .at(*k)
            })?),
        };
        // `swing: 66%` (offbeat 8ths) or `swing: 16th 60%`. Because header
        // fields split on whitespace, the two-word form arrives as
        // swing->"16th" plus a stray percent token; recover it from the map.
        const SWING_HINT: &str =
            "swing is `swing: 66%` (offbeat 8ths) or `swing: 16th 58%`; range 50%..75%";
        let swing = match fields_map.get("swing") {
            None => None,
            Some(v) => {
                let (level, pct_str) = match *v {
                    "8th" | "16th" => {
                        let lvl = if *v == "16th" { 16 } else { 8 };
                        (
                            lvl,
                            *fields_map.get("swing2").ok_or_else(|| {
                                raw("bad-swing", "swing level without percent").hint(SWING_HINT)
                            })?,
                        )
                    }
                    other => (8u8, other),
                };
                let percent: u8 = pct_str
                    .strip_suffix('%')
                    .and_then(|n| n.parse().ok())
                    .filter(|p| (50..=75).contains(p))
                    .ok_or_else(|| {
                        raw("bad-swing", format!("bad swing {pct_str:?} (want 50%..75%)"))
                            .hint(SWING_HINT)
                            .at(pct_str)
                    })?;
                Some(crate::grid::Swing { level, percent })
            }
        };
        if let Some(g) = fields_map.get("grid")
            && *g != "1/16"
        {
            return Err(raw("bad-grid", format!("unsupported grid {g:?} (only 1/16)")).at(*g));
        }
        if !bpm.is_finite() || bpm <= 0.0 {
            return Err(raw("bad-tempo", format!("bad tempo {bpm}")).at(bpm_tok));
        }
        // MIDI tempo is 24-bit µs/quarter: rejecting the unrepresentable
        // here beats silently clamping it at render time.
        if !(1.0..=16_777_215.0).contains(&(60e6 / bpm)) {
            return Err(raw("bad-tempo", format!("tempo {bpm} is not MIDI-representable"))
                .hint("MIDI tempo is 24-bit microseconds per beat: roughly 3.6 to 60000000 BPM")
                .at(bpm_tok));
        }
        // B1: source BPM is canonically hundredth-quantized — the emitter
        // spells `{:.2}`, so finer precision would silently change on the
        // first fmt. Reject with the repair value instead.
        if !crate::doc::bpm_is_canonical(bpm) {
            return Err(raw("bad-tempo", format!("tempo {bpm} carries sub-hundredth precision"))
                .hint(format!("tempo is spelled to hundredths of a BPM: write `tempo: {bpm:.2}`"))
                .at(bpm_tok));
        }
        *header = Some(Header { name, bpm, meter, key, swing });
        return Ok(());
    }
    if let Some(fields) = rest.strip_prefix("instruments:") {
        const INST_HINT: &str = "instruments are `name:PROGRAM` (GM 0-127) or `name:kit`";
        for field in fields.split_whitespace() {
            let (name, prog) = field.split_once(':').ok_or_else(|| {
                raw("bad-instrument", format!("bad instrument {field:?}")).hint(INST_HINT).at(field)
            })?;
            let (program, is_drums) = if prog == "kit" {
                (0u8, true)
            } else {
                (
                    prog.parse::<u8>().ok().filter(|p| *p <= 127).ok_or_else(|| {
                        raw("bad-instrument", format!("bad program in {field:?}"))
                            .hint(INST_HINT)
                            .at(field)
                    })?,
                    false,
                )
            };
            if !crate::doc::valid_name(name) {
                return Err(raw(
                    "bad-instrument",
                    format!("instrument name {name:?} (use letters, digits, _ or -)"),
                )
                .hint(INST_HINT)
                .at(field));
            }
            if track_index.contains_key(name) {
                return Err(
                    raw("duplicate-instrument", format!("duplicate instrument {name:?}")).at(name)
                );
            }
            track_index.insert(name.to_string(), instruments.len());
            instruments.push(Instrument { name: name.to_string(), program, is_drums });
        }
        return Ok(());
    }
    // Reached only for `song:` / `instruments:` lines (the caller gates on
    // those prefixes); neither branch above running would be a caller bug.
    Ok(())
}
