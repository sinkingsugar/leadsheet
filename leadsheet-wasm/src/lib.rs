//! Thin JS bindings over leadsheet-core for the web playground.
//!
//! Bytes and strings in, JSON strings out — no logic lives here. The JSON
//! shapes mirror `leadsheet check --json` so the CLI and the browser speak
//! the same diagnostics dialect.

use leadsheet_core::doc::TimelineItem;
use leadsheet_core::{drums, emit, gm, grid, ingest, metrics, parse, render as render_midi};
use wasm_bindgen::prelude::*;

fn quantize_options(
    bpm: Option<f64>,
    infer_tempo: bool,
    no_infer_tempo: bool,
) -> grid::QuantizeOptions {
    grid::QuantizeOptions { bpm_override: bpm, infer_tempo, no_infer: no_infer_tempo }
}

fn tempo_source_json(ts: &grid::TempoSource) -> serde_json::Value {
    match ts {
        grid::TempoSource::Declared => serde_json::json!({ "kind": "declared" }),
        grid::TempoSource::Inferred => serde_json::json!({ "kind": "inferred" }),
        grid::TempoSource::Override => serde_json::json!({ "kind": "override" }),
        grid::TempoSource::AutoInferred { declared_bpm, declared_mean_ms } => serde_json::json!({
            "kind": "auto-inferred",
            "declaredBpm": declared_bpm,
            "declaredMeanMs": declared_mean_ms,
        }),
    }
}

fn error_json(e: &leadsheet_core::Error) -> String {
    let payload = match e.diagnostic() {
        Some(d) => serde_json::json!({ "ok": false, "diagnostics": [d] }),
        None => serde_json::json!({ "ok": false, "error": e.to_string() }),
    };
    payload.to_string()
}

fn compress_song(song: leadsheet_core::model::RawSong, opts: &grid::QuantizeOptions) -> String {
    let (qsong, report) = grid::quantize(&song, opts);
    let text = emit::emit(&qsong);
    let naive = metrics::naive_event_text(&song).len();
    serde_json::json!({
        "ok": true,
        "text": text,
        "bpm": report.bpm,
        "tempoSource": tempo_source_json(&report.tempo_source),
        "bars": qsong.n_bars,
        "notes": report.note_count,
        "lsBytes": text.len(),
        "naiveBytes": naive,
    })
    .to_string()
}

/// Compress a standard MIDI file. Returns JSON:
/// `{ok, text, bpm, tempoSource, bars, notes, lsBytes, naiveBytes}`
/// or `{ok: false, error}`.
#[wasm_bindgen]
pub fn compress_midi(
    bytes: &[u8],
    name: &str,
    bpm: Option<f64>,
    infer_tempo: bool,
    no_infer_tempo: bool,
) -> String {
    let opts = quantize_options(bpm, infer_tempo, no_infer_tempo);
    match ingest::ingest_midi(bytes, name) {
        Ok(song) => compress_song(song, &opts),
        Err(e) => error_json(&e),
    }
}

/// Compress a MuScriptor .jsonl transcription. Same JSON shape as
/// `compress_midi`.
#[wasm_bindgen]
pub fn compress_jsonl(
    text: &str,
    name: &str,
    bpm: Option<f64>,
    infer_tempo: bool,
    no_infer_tempo: bool,
) -> String {
    let opts = quantize_options(bpm, infer_tempo, no_infer_tempo);
    match ingest::ingest_jsonl(text, name) {
        Ok(song) => compress_song(song, &opts),
        Err(e) => error_json(&e),
    }
}

/// Validate leadsheet text. Returns JSON mirroring `leadsheet check --json`:
/// `{ok, bars, tracks, notes, bpm, meter, warnings}` or `{ok: false, diagnostics}`.
#[wasm_bindgen]
pub fn check(text: &str) -> String {
    match parse::check(text) {
        Ok((q, warnings)) => {
            let notes: usize = q.tracks.iter().map(|t| t.notes.len()).sum();
            serde_json::json!({
                "ok": true,
                "warnings": warnings,
                "bars": q.n_bars,
                "tracks": q.tracks.len(),
                "notes": notes,
                "bpm": q.bpm,
                "meter": [q.meter.0, q.meter.1],
            })
            .to_string()
        }
        Err(e) => error_json(&e),
    }
}

/// Everything the playground draws, from one compile. JSON:
/// `{ok, warnings, bars, bpm, meter, ticksPerBeat, barTicks, tracks, items,
/// noteCount}` or `{ok: false, diagnostics}`. `barTicks` holds each bar's
/// start plus the song's end; a note is `[pitch, onset, dur, vel, item,
/// line, strokes, strokeMask]` with `line` the source line that wrote it.
#[wasm_bindgen]
pub fn analyze(text: &str) -> String {
    let compiled = parse::parse_traced(text).and_then(|(document, warnings, lines)| {
        let (song, trace) = document.resolve_traced()?;
        Ok((document, warnings, lines, song, trace))
    });
    let (document, warnings, lines, song, trace) = match compiled {
        Ok(c) => c,
        Err(e) => return error_json(&e),
    };
    let bar_ticks: Vec<i64> = song.bar_starts().iter().map(|t| t.ticks()).collect();

    let tracks: Vec<_> = song
        .tracks
        .iter()
        .zip(render_midi::channels(&song))
        .zip(&trace.notes)
        .map(|((track, channel), sources)| {
            let notes: Vec<_> = track
                .notes
                .iter()
                .zip(sources)
                .map(|(n, source)| {
                    let line = match source.pattern {
                        Some(id) => lines.patterns.get(&id).copied(),
                        None => lines.items.get(source.item).copied(),
                    };
                    serde_json::json!([
                        n.pitch,
                        n.onset.ticks(),
                        n.dur.ticks(),
                        n.vel,
                        source.item,
                        line.unwrap_or(0),
                        n.strokes,
                        n.stroke_mask,
                    ])
                })
                .collect();
            let lanes: std::collections::BTreeMap<u8, String> = track
                .notes
                .iter()
                .filter(|_| track.is_drums)
                .map(|n| (n.pitch, drums::lane_label(n.pitch)))
                .collect();
            serde_json::json!({
                "lanes": lanes,
                "name": track.name,
                "program": track.program,
                "programName": gm::program_name(track.program),
                "drums": track.is_drums,
                "channel": channel,
                "notes": notes,
            })
        })
        .collect();

    let items: Vec<_> = document
        .timeline
        .iter()
        .zip(&trace.items)
        .zip(&lines.items)
        .map(|((item, span), line)| {
            let (label, parts, reps) = match item {
                TimelineItem::Row(row) => {
                    let parts = row
                        .stack
                        .iter()
                        .map(|&at| {
                            serde_json::json!({
                                "label": document.label(at),
                                "line": lines.patterns.get(&at.id),
                            })
                        })
                        .collect::<Vec<_>>();
                    (row.label.clone(), parts, row.reps)
                }
                TimelineItem::Direct(d) => (
                    Some(format!("b{}", d.bar)),
                    vec![serde_json::json!({
                        "label": document.instruments[d.track].name,
                        "line": line,
                    })],
                    1,
                ),
            };
            serde_json::json!({
                "label": label,
                "parts": parts,
                "reps": reps,
                "line": line,
                "startBar": span.start_bar,
                "bars": span.bars,
                "unit": span.unit,
            })
        })
        .collect();

    serde_json::json!({
        "ok": true,
        "warnings": warnings,
        "bars": song.n_bars,
        "bpm": song.bpm,
        "meter": [song.meter.0, song.meter.1],
        "ticksPerBeat": grid::TICKS_PER_BEAT,
        "noteCount": song.tracks.iter().map(|t| t.notes.len()).sum::<usize>(),
        "barTicks": bar_ticks,
        "tracks": tracks,
        "items": items,
    })
    .to_string()
}

/// Render leadsheet text to a standard MIDI file. Throws the same JSON
/// payload `check` would return on invalid input.
#[wasm_bindgen]
pub fn render(text: &str) -> Result<Vec<u8>, JsError> {
    let qsong = parse::parse(text).map_err(|e| JsError::new(&error_json(&e)))?;
    Ok(render_midi::render(&qsong))
}

/// Rewrite leadsheet text in canonical form (Document-canonical: authored
/// structure survives). Throws the `check` JSON payload on invalid input.
#[wasm_bindgen]
pub fn fmt(text: &str) -> Result<String, JsError> {
    let document = parse::parse_document(text).map_err(|e| JsError::new(&error_json(&e)))?;
    document.resolve().map_err(|e| JsError::new(&error_json(&e)))?;
    Ok(emit::emit_document(&document))
}
