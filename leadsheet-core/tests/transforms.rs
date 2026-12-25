use leadsheet_core::{
    diff::diff,
    doc::TimelineItem,
    emit::emit_document,
    parse::{check, parse, parse_document},
    render::render,
};

fn song(body: &str) -> String {
    format!(
        "song: test  tempo: 107.00  meter: 4/4  grid: 1/16\ninstruments: lead:74 bass:33 drums:kit\n{body}\n"
    )
}

fn equivalent(compact: &str, explicit: &str) {
    let doc = parse_document(&song(compact)).unwrap();
    let canonical = emit_document(&doc);
    let again = parse_document(&canonical).unwrap();
    assert_eq!(emit_document(&again), canonical);
    let goal = parse(&song(explicit)).unwrap();
    for actual in [doc.resolve().unwrap(), again.resolve().unwrap()] {
        actual.validate().unwrap();
        assert_eq!(actual.n_bars, goal.n_bars);
        assert_eq!(actual.bar_meters, goal.bar_meters);
        assert_eq!(actual.tracks.len(), goal.tracks.len());
        for (a, b) in actual.tracks.iter().zip(&goal.tracks) {
            assert_eq!(
                (&a.name, a.program, a.is_drums, &a.notes, &a.autos),
                (&b.name, b.program, b.is_drums, &b.notes, &b.autos)
            );
        }
        assert_eq!(render(&actual), render(&goal));
    }
}

#[test]
fn sustained_stack_and_reprise() {
    equivalent(
        "riff lead@p | >[CEG]10 z2 ~^F4 & D8 E8 |\nP2 bass | C,16 |\n[riff]\n[riff:t12:s2+P2] x2\n[riff]",
        "riff lead@p | >[CEG]10 z2 ~^F4 & D8 E8 |\nP2 bass | C,16 |\nhigh lead@p | >[ceg]16- & d16 | [ceg]4 z4 ~^f8 & e16 |\n[riff]\n[high+P2] x2\n[riff]",
    );
}

#[test]
fn multi_bar_override_and_next_row() {
    equivalent(
        "P7 lead 3/4 | E6 z6 | F4 A8 |\n[P7:t-2:s2]\n[z]",
        "P8 lead 3/4 | D12 | z12 | ^D8 G4- | G12 |\n[P8]\n[z]",
    );
}

#[test]
fn fractions_survive_fmt_grouping_and_rounding_is_never_scaled() {
    equivalent("P1 lead | C4/3 D4/3 E4/3 z12 |\n[P1:s2]", "b1 lead | (3 C D E)8 z8 | z16 |");
    equivalent("a lead | (7 C D E F G A B)4 z12 |\n[a:t12]", "b1 lead | (7 c d e f g a b)4 z12 |");
}

#[test]
fn independent_placements_and_diff() {
    let s = song("line lead | C16 |\n// doubled\nA: [line+line:t012+line:t-12]");
    assert!(check(&s).unwrap().1.is_empty());
    equivalent("line lead | C16 |\n[line+line:t12+line:t-12]", "b1 lead | C16 & c16 & C,16 |");
    let mut d = parse_document(&s).unwrap();
    assert!(emit_document(&d).contains("A: [line+line:t12+line:t-12]"));
    let other = parse_document(&s.replace(":t012", ":s2")).unwrap();
    let report = diff(&d, &other);
    assert!(report.contains("line:t12") && report.contains("line:s2"));
    d.patterns[0].name = Some("new-line".into());
    assert!(emit_document(&d).contains("[new-line+new-line:t12+new-line:t-12]"));
}

#[test]
fn rejects_malformed_unsupported_and_out_of_bounds() {
    for suffix in [
        ":t",
        ":t0",
        ":t+12",
        ":t-128",
        ":s0",
        ":s1",
        ":s17",
        ":s2.5",
        ":s2:t12",
        ":s2:s2",
        ":t2:t3",
        ":s-2",
        ":s99999999999999999999",
        ":t127",
        ":t-127",
        ":unknown",
    ] {
        let src = song(&format!("P1 lead | [CEG]16 |\n[P1{suffix}]"));
        assert!(parse_document(&src).is_err(), "{src}");
    }
    for body in [
        "[unknown:t12]",
        "[z:s2]",
        "a drums\n K |x... .... .... ....|\n[a:s2]",
        "a lead* | C . . . |\n[a:t2]",
        "a lead | C16- |\n[a:t2]",
        "a lead | C16 |\nb1 lead | D16- |\n[z]\n[a:t2]",
        "a lead | C16 |\nb lead | D16- |\n[b]\n[a:t2]",
        "bind cut = cc74\na lead | C16 |\n @cut { 0:80 }\n[a:s2]",
        "a lead | (7 C D E F G A B)4 z12 |\n[a:s2]",
        "a lead | C16 |\n[a:s2+a:s3]",
        "a lead | C16 |\n[a:s16] x10000",
        "a lead | C16 |\nb bass 3/4 | C12 |\n[a:s2+b]",
        "a lead | C16 |\n[a:s2]\nb2 bass 3/4 | C12 |",
    ] {
        assert!(parse_document(&song(body)).is_err(), "{body}");
    }
}

#[test]
fn host_documents_and_diagnostics() {
    for (t, s) in [(0, 0), (0, 17), (-128, 1), (90, 1)] {
        let mut d = parse_document(&song("a lead | C16 |\n[a]")).unwrap();
        let TimelineItem::Row(row) = &mut d.timeline[0] else { panic!() };
        row.stack[0].transpose = t;
        row.stack[0].stretch = s;
        assert!(d.validate().is_err() && d.resolve().is_err());
    }
    let bad = song("a lead | C16 |\n  a: [a+a:s0]");
    let err = parse_document(&bad).unwrap_err();
    let d = err.diagnostic().unwrap();
    assert_eq!((d.code, d.line, d.col), ("bad-transform", 4, 9));
}
