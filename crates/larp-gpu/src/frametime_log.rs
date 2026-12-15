//! `LARP_FRAMETIME_LOG=<file.csv>`: one line per swap chain present, for
//! measurements made outside the game (average FPS, 1% low, pacing) and
//! compared run against run. Off (one atomic load a present) when unset.
//!
//! Columns: `frame,t_ms,dt_ms,vram_used_mb,vram_budget_mb,shared_used_mb,
//! working_set_mb,commit_mb,avail_phys_mb`. The memory columns are filled
//! once a second (the line of the first present after each second) and are
//! empty on the others. `t_ms` counts from the first present; `dt_ms` is the
//! time since the previous present, as the CPU sees it at the present call.

use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

struct Log {
    out: std::io::BufWriter<std::fs::File>,
    start: Instant,
    last: Instant,
    last_memory: Instant,
    frame: u64,
}

/// 0 unread, 1 off, 2 on.
static STATE: AtomicU8 = AtomicU8::new(0);
static LOG: Mutex<Option<Log>> = Mutex::new(None);

fn open() -> bool {
    let Some(path) = std::env::var_os("LARP_FRAMETIME_LOG").filter(|p| !p.is_empty()) else { return false };
    let file = match std::fs::File::create(&path) {
        Ok(f) => f,
        Err(e) => {
            tracing::warn!(error = %e, path = ?path, "frame-time log: could not create the file; logging off");
            return false;
        }
    };
    let mut out = std::io::BufWriter::with_capacity(1 << 16, file);
    let _ = writeln!(out, "frame,t_ms,dt_ms,vram_used_mb,vram_budget_mb,shared_used_mb,working_set_mb,commit_mb,avail_phys_mb");
    let now = Instant::now();
    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(Log { out, start: now, last: now, last_memory: now, frame: 0 });
    tracing::info!(path = ?path, "frame-time log: writing one line per present");
    true
}

/// A swap chain present was made (`crate::host::presented`).
pub(crate) fn presented() {
    match STATE.load(Ordering::Relaxed) {
        1 => return,
        0 => {
            let on = open();
            STATE.store(if on { 2 } else { 1 }, Ordering::Relaxed);
            if !on {
                return;
            }
        }
        _ => {}
    }
    let now = Instant::now();
    let mut held = LOG.lock().unwrap_or_else(|e| e.into_inner());
    let Some(log) = held.as_mut() else { return };
    let dt = now.duration_since(log.last).as_secs_f64() * 1000.0;
    let t = now.duration_since(log.start).as_secs_f64() * 1000.0;
    log.last = now;
    log.frame += 1;
    let memory = if now.duration_since(log.last_memory).as_secs_f64() >= 1.0 || log.frame == 1 {
        log.last_memory = now;
        let card = crate::host::host().and_then(|h| h.video_memory());
        let host = crate::cardmem::host_memory_mb();
        let mb = |v: Option<u64>| v.map(|v| v.to_string()).unwrap_or_default();
        format!(
            "{},{},{},{},{},{}",
            mb(card.map(|c| c[1] >> 20)),
            mb(card.map(|c| c[0] >> 20)),
            mb(card.map(|c| c[3] >> 20)),
            mb(host[0]),
            mb(host[1]),
            mb(host[2]),
        )
    } else {
        String::from(",,,,,")
    };
    let _ = writeln!(log.out, "{},{t:.3},{dt:.3},{memory}", log.frame);
    if log.frame % 300 == 0 {
        let _ = log.out.flush();
    }
}
