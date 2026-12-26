//! `parse_traced` + `resolve_traced` link every note back to its source.

use leadsheet_core::{parse, render::render};

/// The playground's opening sheet.
const LANTERN: &str = include_str!("../../songs/lantern.ls");

#[test]
fn traced_notes_point_at_their_source() {
    let (document, warnings, lines) = parse::parse_traced(LANTERN).unwrap();
    assert!(warnings.is_empty());
    let (song, trace) = document.resolve_traced().unwrap();
    assert_eq!(render(&song), render(&parse::parse(LANTERN).unwrap()));
    assert_eq!(lines.items.len(), document.timeline.len());
    assert_eq!(trace.items.len(), document.timeline.len());
    let text: Vec<&str> = LANTERN.lines().collect();
    assert!(lines.items.iter().all(|&l| text[l - 1].contains('[')));
    for (track, sources) in song.tracks.iter().zip(&trace.notes) {
        assert_eq!(track.notes.len(), sources.len());
        for (note, source) in track.notes.iter().zip(sources) {
            let pattern = document.pattern(source.pattern.unwrap()).unwrap();
            assert!(text[lines.patterns[&pattern.id] - 1].starts_with(&pattern.label()));
            let span = trace.items[source.item];
            let starts = song.bar_starts();
            assert!(note.onset >= starts[span.start_bar as usize]);
            assert!(note.onset < starts[(span.start_bar + span.bars) as usize]);
        }
    }
}

#[test]
fn direct_bars_and_drum_blocks_keep_their_lines() {
    let text = "song: d  tempo: 96.00  meter: 4/4  grid: 1/16\n\
                instruments: bass:33 drums:kit\n\
                b1 bass | A,,16 |\n\
                b2 drums\n  K |x... .... .... ....|\n\
                b2 bass | A,,16 |\n";
    let (document, _, lines) = parse::parse_traced(text).unwrap();
    assert_eq!(lines.items, [3, 4, 6]);
    let (_, trace) = document.resolve_traced().unwrap();
    assert!(trace.notes[1].iter().all(|s| s.item == 1 && s.pattern.is_none()));
    assert_eq!(trace.items[1].start_bar, 1);
}
