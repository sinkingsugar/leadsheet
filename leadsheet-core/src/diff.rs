//! Semantic diff over [`Document`]s, not lines: the right granularity for
//! a human or an LLM reviewing an edit — header fields, instruments,
//! patterns (per bar for melodic/chordal, per lane for drums), and the
//! timeline. Plain text out; empty string = identical.
//!
//! The timeline is compared as the ordered sequence it is: source order
//! is tie-semantic (a row↔direct reorder compiles differently — E6), so
//! interleaving changes are real differences. Matching is positional —
//! inserting an item at the top reports the whole tail as changed. That
//! is a known, accepted limit of the lean diff; don't build
//! edit-distance intuitions on it.
//!
//! Patterns and directs reference instruments by *index*, so their
//! semantic track identity is the referenced instrument's name, never
//! the bare index (A3): reordering the declaration with untouched
//! indices rebinds every reference and must not diff empty.

use crate::doc::{Document, DrumsBody, Instrument, PatternBody, PatternDef, Row, TimelineItem};
use crate::emit::{lane_text, spell_chordal_bar, spell_melodic_bar};
use crate::{drums, notation};
use std::fmt::Write;

/// Human/LLM-readable difference report; empty when the documents are
/// semantically identical.
pub fn diff(a: &Document, b: &Document) -> String {
    let mut out = String::new();
    // One spelling convention for both sides of every arrow (the edited
    // document's key, D1): comparing per-side spellings made a key-only
    // change (Am -> Dm) report every accidental-bearing bar as changed
    // (^A vs _B) with identical pitches. Bars are compared *as spelled*,
    // deliberately: two structures with one canonical spelling (an
    // ungrouped tuplet run vs its group) are fmt-equivalent, and the
    // diff contract is semantic identity, not byte identity.
    let flats = b.header.key.or(a.header.key).map(|k| k.use_flats()).unwrap_or(false);

    // Header.
    if a.header.name != b.header.name {
        let _ = writeln!(out, "song: {:?} -> {:?}", a.header.name, b.header.name);
    }
    if a.header.bpm != b.header.bpm {
        let _ = writeln!(out, "tempo: {:.2} -> {:.2}", a.header.bpm, b.header.bpm);
    }
    if a.header.meter != b.header.meter {
        let _ = writeln!(
            out,
            "meter: {}/{} -> {}/{}",
            a.header.meter.0, a.header.meter.1, b.header.meter.0, b.header.meter.1
        );
    }
    if a.header.key != b.header.key {
        let name = |k: Option<crate::key::Key>| k.map(|k| k.name()).unwrap_or_else(|| "-".into());
        let _ = writeln!(out, "key: {} -> {}", name(a.header.key), name(b.header.key));
    }
    if a.header.swing != b.header.swing {
        let name = |s: Option<crate::grid::Swing>| match s {
            None => "-".to_string(),
            Some(s) if s.level == 16 => format!("16th {}%", s.percent),
            Some(s) => format!("{}%", s.percent),
        };
        let _ = writeln!(out, "swing: {} -> {}", name(a.header.swing), name(b.header.swing));
    }

    // Instruments, by name.
    for ia in &a.instruments {
        match b.instruments.iter().find(|ib| ib.name == ia.name) {
            None => {
                let _ = writeln!(out, "instrument {} removed", ia.name);
            }
            Some(ib) if ia != ib => {
                let _ = writeln!(out, "instrument {}: {} -> {}", ia.name, field(ia), field(ib));
            }
            _ => {}
        }
    }
    for ib in &b.instruments {
        if !a.instruments.iter().any(|ia| ia.name == ib.name) {
            let _ = writeln!(out, "instrument {} added ({})", ib.name, field(ib));
        }
    }
    // Declaration order is source structure and reference semantics: a
    // reorder with untouched indices rebinds every pattern and direct.
    let na: Vec<&str> = a.instruments.iter().map(|i| i.name.as_str()).collect();
    let nb: Vec<&str> = b.instruments.iter().map(|i| i.name.as_str()).collect();
    if na != nb {
        let (mut sa, mut sb) = (na.clone(), nb.clone());
        sa.sort_unstable();
        sb.sort_unstable();
        // A pure reorder; adds/removes already read above.
        if sa == sb {
            let _ = writeln!(out, "instrument order: {} -> {}", na.join(","), nb.join(","));
        }
    }

    // Patterns, by spelled identity (name or `P<n>`): a named pattern's
    // internal id depends on what else the file defines.
    let counterpart = |d: &'_ Document, p: &PatternDef| -> Option<usize> {
        d.patterns.iter().position(|q| q.name == p.name && (p.name.is_some() || q.id == p.id))
    };
    for pa in &a.patterns {
        match counterpart(b, pa) {
            None => {
                let _ = writeln!(out, "{} removed", pa.label());
            }
            Some(i) => diff_pattern(&mut out, a, b, pa, &b.patterns[i], flats),
        }
    }
    for pb in &b.patterns {
        if counterpart(a, pb).is_none() {
            let _ = writeln!(out, "{} added ({})", pb.label(), kind(&pb.body));
        }
    }

    // Timeline: one ordered, positional walk. Same-kind items get the
    // detailed report; a kind flip at a position is itself the finding
    // (the interleaving carries tie semantics). "row N" counts rows of
    // the *edited* (b) side — one definition, so numbering stays honest
    // after an interleaving change (D1); a/b row numbers can't both be
    // right once kinds flip.
    let mut row_no = 0usize;
    for i in 0..a.timeline.len().max(b.timeline.len()) {
        match (a.timeline.get(i), b.timeline.get(i)) {
            (Some(TimelineItem::Row(x)), Some(TimelineItem::Row(y))) => {
                row_no += 1;
                // Field-wise, not derived PartialEq: comments are
                // annotations, and a comment-only edit is not a
                // semantic difference.
                let (sx, sy) = (row_text(a, x), row_text(b, y));
                if sx != sy {
                    let _ = writeln!(out, "row {row_no}: {sx} -> {sy}");
                }
            }
            (Some(TimelineItem::Direct(x)), Some(TimelineItem::Direct(y))) => {
                // Not derived PartialEq: it compares `track` as a bare
                // index, which both misses a rebind (A3) and would
                // over-report an index shuffle that references the same
                // instrument.
                let (ta, tb) =
                    (inst_name(&a.instruments, x.track), inst_name(&b.instruments, y.track));
                if ta != tb {
                    let _ = writeln!(out, "direct b{}: instrument {ta} -> {tb}", x.bar);
                }
                if x.bar != y.bar
                    || x.base_vel != y.base_vel
                    || x.meter != y.meter
                    || !same_body(a, &x.body, b, &y.body)
                {
                    if x.bar == y.bar {
                        let _ = writeln!(out, "direct b{} changed", x.bar);
                    } else {
                        let _ = writeln!(out, "direct b{} -> b{} changed", x.bar, y.bar);
                    }
                }
            }
            (Some(x), Some(y)) => {
                if matches!(y, TimelineItem::Row(_)) {
                    row_no += 1;
                }
                let (sx, sy) = (item_text(a, x), item_text(b, y));
                let _ = writeln!(out, "timeline item {}: {sx} -> {sy}", i + 1);
            }
            (Some(x), None) => {
                let _ = writeln!(out, "timeline item {} removed: {}", i + 1, item_text(a, x));
            }
            (None, Some(y)) => {
                let _ = writeln!(out, "timeline item {} added: {}", i + 1, item_text(b, y));
            }
            (None, None) => unreachable!(),
        }
    }
    out
}

/// Body equality across documents: a drum variant base is compared by
/// spelling, not by internal id.
fn same_body(a: &Document, x: &PatternBody, b: &Document, y: &PatternBody) -> bool {
    match (x, y) {
        (PatternBody::Drums(x), PatternBody::Drums(y)) => {
            x.variant_base.map(|i| a.label(i)) == y.variant_base.map(|i| b.label(i))
                && x.lanes == y.lanes
        }
        _ => x == y,
    }
}

fn item_text(d: &Document, i: &TimelineItem) -> String {
    match i {
        TimelineItem::Row(r) => row_text(d, r),
        TimelineItem::Direct(d) => format!("direct b{}", d.bar),
    }
}

/// The semantic identity behind a track index. Diff never validates, so
/// stay total on out-of-range indices.
fn inst_name(insts: &[Instrument], i: usize) -> &str {
    insts.get(i).map(|x| x.name.as_str()).unwrap_or("?")
}

fn field(i: &crate::doc::Instrument) -> String {
    if i.is_drums { "kit".into() } else { format!("program {}", i.program) }
}

fn kind(b: &PatternBody) -> &'static str {
    match b {
        PatternBody::Melodic(_) => "melodic",
        PatternBody::Chordal(_) => "chordal",
        PatternBody::Drums(_) => "drums",
    }
}

fn row_text(d: &Document, r: &Row) -> String {
    let stack = if r.stack.is_empty() {
        "z".to_string()
    } else {
        r.stack.iter().map(|id| d.label(*id)).collect::<Vec<_>>().join("+")
    };
    let label = r.label.as_ref().map(|l| format!("{l}: ")).unwrap_or_default();
    if r.reps == 1 { format!("{label}[{stack}]") } else { format!("{label}[{stack}] x{}", r.reps) }
}

/// How a `~` base reference reads; `-` for none.
fn base_text(d: &Document, base: Option<usize>) -> String {
    base.map(|b| format!("~{}", d.label(b))).unwrap_or_else(|| "-".into())
}

fn diff_pattern(
    out: &mut String,
    a: &Document,
    b: &Document,
    pa: &PatternDef,
    pb: &PatternDef,
    flats: bool,
) {
    let who = pa.label();
    // Referenced identity, not the bare index (A3).
    let (ta, tb) = (inst_name(&a.instruments, pa.track), inst_name(&b.instruments, pb.track));
    if ta != tb {
        let _ = writeln!(out, "{who}: instrument {ta} -> {tb}");
    }
    let (ka, kb) = (base_text(a, pa.kin), base_text(b, pb.kin));
    if ka != kb {
        let _ = writeln!(out, "{who}: kin {ka} -> {kb}");
    }
    if pa.meter != pb.meter {
        let show = |m: Option<(u32, u32)>| {
            m.map(|(n, d)| format!("{n}/{d}")).unwrap_or_else(|| "-".into())
        };
        let _ = writeln!(out, "{who}: meter {} -> {}", show(pa.meter), show(pb.meter));
    }
    if pa.base_vel != pb.base_vel {
        let _ = writeln!(
            out,
            "{who}: dynamic {} -> {}",
            notation::vel_to_dynamic(pa.base_vel).0,
            notation::vel_to_dynamic(pb.base_vel).0
        );
    }
    match (&pa.body, &pb.body) {
        (PatternBody::Melodic(ba), PatternBody::Melodic(bb)) => {
            for i in 0..ba.len().max(bb.len()) {
                match (ba.get(i), bb.get(i)) {
                    (Some(x), Some(y)) => {
                        let (sx, sy) = (spell_melodic_bar(x, flats), spell_melodic_bar(y, flats));
                        if sx != sy {
                            let _ = writeln!(out, "{who} bar {}: | {} | -> | {} |", i + 1, sx, sy);
                        }
                    }
                    (Some(x), None) => {
                        let _ = writeln!(
                            out,
                            "{who} bar {} removed: | {} |",
                            i + 1,
                            spell_melodic_bar(x, flats)
                        );
                    }
                    (None, Some(y)) => {
                        let _ = writeln!(
                            out,
                            "{who} bar {} added: | {} |",
                            i + 1,
                            spell_melodic_bar(y, flats)
                        );
                    }
                    (None, None) => unreachable!(),
                }
            }
        }
        (PatternBody::Chordal(ba), PatternBody::Chordal(bb)) => {
            for i in 0..ba.len().max(bb.len()) {
                let sx = ba.get(i).map(|c| spell_chordal_bar(c, flats));
                let sy = bb.get(i).map(|c| spell_chordal_bar(c, flats));
                if sx != sy {
                    let show = |s: Option<String>| s.unwrap_or_else(|| "(none)".into());
                    let _ =
                        writeln!(out, "{who} bar {}: | {} | -> | {} |", i + 1, show(sx), show(sy));
                }
            }
        }
        (PatternBody::Drums(da), PatternBody::Drums(db)) => {
            let (va, vb) = (base_text(a, da.variant_base), base_text(b, db.variant_base));
            if va != vb {
                let _ = writeln!(out, "{who}: base {va} -> {vb}");
            }
            diff_lanes(out, &who, da, db);
        }
        _ => {
            let _ = writeln!(out, "{who}: {} -> {}", kind(&pa.body), kind(&pb.body));
        }
    }
}

fn diff_lanes(out: &mut String, who: &str, da: &DrumsBody, db: &DrumsBody) {
    for (pitch, cells) in &da.lanes {
        match db.lanes.iter().find(|(p, _)| p == pitch) {
            None => {
                let _ = writeln!(out, "{who} lane {} removed", drums::lane_label(*pitch));
            }
            Some((_, other)) if other != cells => {
                let _ = writeln!(
                    out,
                    "{who} lane {}: |{}| -> |{}|",
                    drums::lane_label(*pitch),
                    lane_text(cells),
                    lane_text(other)
                );
            }
            _ => {}
        }
    }
    for (pitch, cells) in &db.lanes {
        if !da.lanes.iter().any(|(p, _)| p == pitch) {
            let _ = writeln!(
                out,
                "{who} lane {} added: |{}|",
                drums::lane_label(*pitch),
                lane_text(cells)
            );
        }
    }
}
