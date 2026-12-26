//! Named patterns: `groove drums` wherever `P<n>` could stand. A name is
//! spelling only — the music is that of the numbered source.

use leadsheet_core::diff::diff;
use leadsheet_core::doc::Document;
use leadsheet_core::emit::emit_document;
use leadsheet_core::error::{Diagnostic, Error};
use leadsheet_core::parse::{parse, parse_document};
use leadsheet_core::render::render;

const HEAD: &str = "song: t  tempo: 120.00  meter: 4/4  grid: 1/16\n\
                    instruments: bass:33 drums:kit piano:0\n";

/// Drum variants (pattern and direct bar), melodic kin, chords, a
/// multi-bar pattern, ties, automation and a meter override.
const NAMED: &str = "\
song: t  tempo: 120.00  meter: 4/4  grid: 1/16
instruments: bass:33 drums:kit piano:0
bind cut = cc74 [0..1]

// the riff
walk bass | A,,4 A,,4 G,,4 E,,4- | E,,4 z12 |
  @cut { 0:0 16:1 }
walk-up bass ~walk | A,,4 C,4 D,4 E,4 |
groove drums@mf
  K |x... .... x.x. ....|
  S |.... x... .... x...|
  h |x.x. x.x. x.x. x.x.|
fill drums@f ~groove
  S |.... x... ..x. 2222|
keys piano* | Am . F G7 |
waltz piano* 3/4 | Am . . |

arrangement:
  intro: [groove+walk] x2
  A: [groove+walk-up+keys] x2
  [fill+walk-up]
  [waltz]
b9 drums ~fill
  K |X... .... .... ....|
";

fn numbered(text: &str) -> String {
    // Longest first where one name contains another.
    [
        ("walk-up", "P2"),
        ("walk", "P1"),
        ("groove", "P3"),
        ("fill", "P4"),
        ("keys", "P5"),
        ("waltz", "P6"),
    ]
    .iter()
    .fold(text.to_string(), |t, (name, id)| t.replace(name, id))
}

fn doc(text: &str) -> Document {
    parse_document(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

#[test]
fn heading_substrings_do_not_steal_columns() {
    for (line, col) in [
        ("walk-up bass ~walk | A,,16 |", 15),
        ("  P12 bass ~P1 | A,,16 |", 13),
        ("  bassline  bas@mf | A,,16 |", 13),
        ("kick kick", 6),
        ("fill-up drums ~fill\n K |x... .... .... ....|", 16),
        ("P12 drums ~P1\narrangement:", 12),
    ] {
        let d = err(&format!("{HEAD}{line}"));
        assert_eq!((d.line, d.col), (3, col), "{line}: {d}");
    }
}

#[test]
fn lint_counts_all_written_references() {
    let source = format!(
        "{HEAD}a bass | C16 |\nP2 bass ~a | D16 |\nP3 drums\n K |x... .... .... ....|\nfill drums ~P3\narrangement:\n[P2]\nb2 drums ~fill\nsolo bass | C16 |\nb3 bass ~solo | E16 |\n  spare drums\n"
    );
    let (_, warnings) = leadsheet_core::parse::check(&source).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!((warnings[0].line, warnings[0].col), (13, 3));
    assert!(warnings[0].message.contains("spare"));
}

fn err(text: &str) -> Diagnostic {
    match parse(text) {
        Err(Error::Parse(d)) => d,
        other => panic!("expected a diagnostic, got {other:?} for:\n{text}"),
    }
}

#[test]
fn renders_the_same_music_as_numbered_source() {
    let (named, plain) = (parse(NAMED).unwrap(), parse(&numbered(NAMED)).unwrap());
    assert!(named.tracks.iter().all(|t| !t.notes.is_empty()));
    assert_eq!(format!("{named:?}"), format!("{plain:?}"));
    assert_eq!(render(&named), render(&plain));
}

#[test]
fn fmt_keeps_names_and_comments() {
    let d = doc(NAMED);
    let text = emit_document(&d);
    for line in [
        "// the riff\nwalk    bass",
        "walk-up bass ~walk |",
        "fill    drums ~groove\n",
        "[groove+walk-up+keys] x2",
        "[waltz]",
        "b9 drums ~fill",
    ] {
        assert!(text.contains(line), "missing {line:?} in:\n{text}");
    }
    assert_eq!(doc(&text), d);
    assert_eq!(emit_document(&doc(&text)), text);
    d.validate().unwrap();
}

#[test]
fn internal_ids_never_answer_to_numbers() {
    let named = format!("{HEAD}low bass | A,,16 |\n");
    let d = err(&format!("{named}[P1]\n"));
    assert_eq!(d.code, "unknown-pattern", "{d}");
    assert_eq!(d.suggestion.as_deref(), Some("defined patterns: low"));
    let d = err(&format!("{named}bass2 bass ~P1 | A,,16 |\n"));
    assert_eq!(d.code, "unknown-pattern", "{d}");

    // A numbered pattern defined after a named one keeps its number.
    let mixed = format!(
        "{named}P1 bass | C,16 |\nP2 bass | D,16 |\nhigh bass | E,16 |\n[low]\n[P1]\n[P2]\n[high]\n"
    );
    let d = doc(&mixed);
    let pitches: Vec<u8> = d.resolve().unwrap().tracks[0].notes.iter().map(|n| n.pitch).collect();
    assert_eq!(pitches, [45, 48, 50, 52]);
    assert_eq!(doc(&emit_document(&d)), d);
}

#[test]
fn reference_diagnostics() {
    let defs = format!("{HEAD}bass2 bass | A,,16 |\ngroove drums\n  K |x... .... .... ....|\n");

    // The column is the unknown entry, not the name that contains it.
    let d = err(&format!("{defs}bass: [bass2+bass]\n"));
    assert_eq!((d.code, d.line, d.col), ("unknown-pattern", 6, 14), "{d}");
    assert!(d.message.contains("unknown pattern bass"), "{d}");
    assert!(d.suggestion.unwrap().contains("bass2 groove"));

    let d = err(&format!("{defs}[Groove]\n"));
    assert!(d.suggestion.unwrap().contains("did you mean `groove`"));

    // Forward references are dangling, as with numbers.
    let d = err(&format!("{defs}[later]\nlater bass | A,,16 |\n"));
    assert!(d.suggestion.unwrap().contains("above its first use"));

    let d = err(&format!("{defs}fill drums ~grove\n  S |x... .... .... ....|\n"));
    assert_eq!((d.code, d.line), ("unknown-pattern", 6), "{d}");
    assert!(d.message.contains("variant base grove"), "{d}");

    let d = err(&format!("{defs}x bass ~nope | A,,16 |\n"));
    assert_eq!((d.code, d.line), ("unknown-pattern", 6), "{d}");

    let d = err(&format!("{defs}x bass ~groove | A,,16 |\n"));
    assert!(d.message.contains("groove is a different instrument"), "{d}");
}

#[test]
fn names_are_unique_and_unreserved() {
    for text in [
        format!("{HEAD}a bass | A,,16 |\na bass | C,16 |\n"),
        format!("{HEAD}a drums\n  K |x... .... .... ....|\na bass | C,16 |\n"),
        format!("{HEAD}a bass | C,16 |\na drums\n  K |x... .... .... ....|\n"),
    ] {
        let d = err(&text);
        assert_eq!(d.code, "duplicate-pattern", "{d}");
        assert!(d.message.contains("duplicate pattern a"), "{d}");
    }
    // Case distinguishes.
    doc(&format!("{HEAD}a bass | A,,16 |\nA bass | C,16 |\n[a]\n[A]\n"));

    for name in ["z", "p1", "B3", "P99999999999999999999999", "3a", "_x", "a.b", "bind", "song"] {
        let text = format!("{HEAD}{name} drums\n  K |x... .... .... ....|\n");
        let d = err(&text);
        assert!(matches!(d.code, "bad-line" | "bad-bind"), "{name}: {d}");
    }
}

#[test]
fn diff_follows_names() {
    let a = doc(NAMED);
    assert_eq!(diff(&a, &doc(&emit_document(&a))), "");

    // A new definition shifts later internal ids; only it is reported.
    let added = doc(&NAMED.replace("// the riff", "new bass | C,16 |\n// the riff"));
    assert_eq!(diff(&a, &added), "new added (melodic)\n");

    let renamed = doc(&NAMED.replace("groove", "beat"));
    let report = diff(&a, &renamed);
    for line in ["groove removed", "beat added (drums)", "fill: base ~groove -> ~beat"] {
        assert!(report.contains(line), "missing {line:?} in:\n{report}");
    }
}

#[test]
fn validate_checks_host_built_names() {
    let good = doc(NAMED);
    for name in ["walk", "P7", "two words", ""] {
        let mut d = good.clone();
        d.patterns[1].name = Some(name.into());
        assert!(d.validate().is_err(), "{name:?}");
    }
}
