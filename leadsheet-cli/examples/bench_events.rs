//! Benchmark-only projection; no MIDI quantization or renderer in the scoring path.
use anyhow::{Result, ensure};
use leadsheet_core::{emit, grid::TICKS_PER_BEAT, parse};
use std::io::Read;

fn main() -> Result<()> {
    let mut source = String::new();
    std::io::stdin().read_to_string(&mut source)?;
    let doc = parse::parse_document(&source)?;
    doc.validate()?;
    let song = doc.resolve()?;
    if std::env::args().nth(1).as_deref() == Some("--structure") {
        use leadsheet_core::doc::{PatternBody, TimelineItem};
        use serde_json::json;
        let defs: Vec<_> = doc
            .patterns
            .iter()
            .map(|p| {
                let base = match &p.body {
                    PatternBody::Drums(d) => d.variant_base,
                    _ => p.kin,
                };
                json!([p.label(), p.track, base.map(|id| doc.label(id)), p.body.n_bars()])
            })
            .collect();
        let rows: Vec<_> = doc
            .timeline
            .iter()
            .map(|item| match item {
                TimelineItem::Direct(_) => json!(null),
                TimelineItem::Row(r) => json!([
                    r.label,
                    r.stack.iter().map(|&id| doc.label(id)).collect::<Vec<_>>(),
                    r.reps
                ]),
            })
            .collect();
        println!("{}", json!({"defs":defs, "rows":rows}));
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("--fmt") {
        print!("{}", emit::emit_document(&doc));
        return Ok(());
    }
    ensure!(song.swing.is_none() && song.bar_meters.is_empty(), "unsupported timing");
    ensure!(song.meter == (4, 4) && TICKS_PER_BEAT == 960, "expected 4/4 at 960 PPQ");
    println!("bpm {:.2} bars {} meter 4/4 ppq 960", song.bpm, song.n_bars);
    for t in &song.tracks {
        ensure!(t.autos.is_empty(), "unsupported automation");
        let program = if t.is_drums { "kit".to_string() } else { t.program.to_string() };
        println!("track {} {program}", t.name);
    }
    println!("track onset_ticks duration_ticks pitch velocity");
    for t in &song.tracks {
        for n in &t.notes {
            ensure!(n.strokes == 1 && n.stroke_mask == 1, "unsupported roll");
            println!("{} {} {} {} {}", t.name, n.onset.0, n.dur.0, n.pitch, n.vel);
        }
    }
    Ok(())
}
