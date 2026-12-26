//! MIDI tempo map and tick-to-millisecond conversion.

const DEFAULT_TEMPO_US: u32 = 500_000;

pub(super) struct TempoSegment {
    pub(super) tick: u64,
    pub(super) tempo_us: u32,
    pub(super) ms: f64,
}

pub(super) fn build_tempo_map(tempos: &[(u64, u32)], ppqn: f64) -> Vec<TempoSegment> {
    let mut map = Vec::new();
    let mut cur_tick = 0u64;
    let mut cur_tempo = DEFAULT_TEMPO_US;
    let mut cur_ms = 0.0f64;
    map.push(TempoSegment {
        tick: 0,
        tempo_us: cur_tempo,
        ms: 0.0,
    });
    for &(tick, tempo_us) in tempos {
        if tick < cur_tick {
            continue;
        }
        let dt = (tick - cur_tick) as f64 * cur_tempo as f64 / (ppqn * 1000.0);
        cur_ms += dt;
        cur_tick = tick;
        cur_tempo = tempo_us;
        if let Some(last) = map.last_mut()
            && last.tick == tick
        {
            last.tempo_us = tempo_us;
        } else {
            map.push(TempoSegment {
                tick,
                tempo_us,
                ms: cur_ms,
            });
        }
    }
    map
}

pub(super) fn tick_to_ms(
    tick: u64,
    division: u16,
    map: &[TempoSegment],
    smpte_tps: Option<f64>,
) -> f64 {
    if let Some(tps) = smpte_tps {
        return tick as f64 / tps * 1000.0;
    }
    let ppqn = division as f64;
    let seg = map.iter().rev().find(|s| s.tick <= tick).unwrap_or(&map[0]);
    seg.ms + (tick - seg.tick) as f64 * seg.tempo_us as f64 / (ppqn * 1000.0)
}
