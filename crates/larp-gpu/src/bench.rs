//! Optional, bounded frame-time and memory benchmark writer.
//!
//! Sampling is opt-in. Presented-frame samples go through a bounded channel
//! to a low-priority writer thread; a full queue drops a row instead of
//! delaying the game thread. Percentiles use a fixed histogram, so long runs
//! do not grow memory with the number of frames.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const QUEUE_CAPACITY: usize = 512;
const HISTOGRAM_STEP_US: u64 = 100;
const HISTOGRAM_BUCKETS: usize = 10_001;
const DEFAULT_WARMUP: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Off,
    UntilExit,
    For(Duration),
}

fn parse_mode(value: Option<&str>) -> Mode {
    let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Mode::Off;
    };
    match value.to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => return Mode::UntilExit,
        "0" | "off" | "false" | "no" => return Mode::Off,
        _ => {}
    }
    let Ok(seconds) = value.parse::<f64>() else {
        return Mode::Off;
    };
    if !seconds.is_finite() || seconds <= 0.0 || seconds > 86_400.0 {
        Mode::Off
    } else {
        Mode::For(Duration::from_secs_f64(seconds))
    }
}

fn warmup_from(value: Option<&str>) -> Duration {
    value
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0 && *s <= 600.0)
        .map(Duration::from_secs_f64)
        .unwrap_or(DEFAULT_WARMUP)
}

fn safe_tag(value: Option<&str>) -> String {
    let mut tag = String::new();
    for ch in value.unwrap_or("run").chars().take(48) {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            tag.push(ch);
        } else if !tag.ends_with('-') {
            tag.push('-');
        }
    }
    let tag = tag.trim_matches('-');
    if tag.is_empty() { "run".to_owned() } else { tag.to_owned() }
}

struct Sample {
    frame: u64,
    elapsed: Duration,
    frame_us: u64,
    card_budget: Option<u64>,
    card_used: Option<u64>,
    card_target: Option<u64>,
    local_budget: Option<u64>,
    local_used: Option<u64>,
    shared_budget: Option<u64>,
    shared_used: Option<u64>,
    available_ram: Option<u64>,
}

struct Recorder {
    tx: SyncSender<Sample>,
    started: Instant,
    warmup: Duration,
    duration: Option<Duration>,
    active: Arc<AtomicBool>,
    dropped: Arc<AtomicU64>,
    writer: Mutex<Option<JoinHandle<()>>>,
}

static RECORDER: OnceLock<Option<Recorder>> = OnceLock::new();
static RAM_CACHE: Mutex<Option<(Instant, Option<u64>)>> = Mutex::new(None);

fn output_dir() -> PathBuf {
    std::env::var_os("LARP_BENCH_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("logs").join("benchmarks"))
}

fn start() -> Option<Recorder> {
    let mode = parse_mode(std::env::var("LARP_BENCH").ok().as_deref());
    if mode == Mode::Off {
        return None;
    }
    let warmup = warmup_from(std::env::var("LARP_BENCH_WARMUP").ok().as_deref());
    let duration = match mode {
        Mode::For(duration) => Some(duration),
        Mode::UntilExit => None,
        Mode::Off => return None,
    };
    let tag = safe_tag(std::env::var("LARP_BENCH_TAG").ok().as_deref());
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let dir = output_dir();
    let stem = format!("larp-bench-{tag}-{stamp}");
    let csv_path = dir.join(format!("{stem}.csv"));
    let json_path = dir.join(format!("{stem}.json"));
    let writer_csv_path = csv_path.clone();
    let writer_json_path = json_path.clone();
    let (tx, rx) = sync_channel(QUEUE_CAPACITY);
    let active = Arc::new(AtomicBool::new(true));
    let dropped = Arc::new(AtomicU64::new(0));
    let worker_active = Arc::clone(&active);
    let worker_dropped = Arc::clone(&dropped);
    let started = Instant::now();
    let writer = std::thread::Builder::new()
        .name("larp-benchmark-writer".to_owned())
        .spawn(move || {
            if let Err(error) = write_run(
                rx,
                &writer_csv_path,
                &writer_json_path,
                &tag,
                started,
                warmup,
                duration,
                &worker_active,
                &worker_dropped,
            ) {
                tracing::warn!(error = %error, "benchmark: output stopped");
                worker_active.store(false, Ordering::Release);
            }
        })
        .ok()?;
    tracing::info!(
        csv = %csv_path.display(),
        json = %json_path.display(),
        warmup_seconds = warmup.as_secs_f64(),
        duration_seconds = duration.map(|d| d.as_secs_f64()),
        "benchmark: recording presented frames"
    );
    Some(Recorder { tx, started, warmup, duration, active, dropped, writer: Mutex::new(Some(writer)) })
}

/// Called once per presented frame. Memory figures are already cached for
/// the current frame by `cardmem`; system RAM is queried at most once a second.
pub(crate) fn presented(frame: u64, frame_time: Duration) {
    let recorder = RECORDER.get_or_init(start);
    let Some(recorder) = recorder else { return };
    if !recorder.active.load(Ordering::Acquire) {
        return;
    }
    let elapsed = recorder.started.elapsed();
    if elapsed < recorder.warmup {
        return;
    }
    if recorder.duration.is_some_and(|limit| elapsed >= recorder.warmup + limit) {
        recorder.active.store(false, Ordering::Release);
        return;
    }

    let figures = crate::cardmem::figures();
    let sample = Sample {
        frame,
        elapsed: elapsed.saturating_sub(recorder.warmup),
        frame_us: frame_time.as_micros().min(u128::from(u64::MAX)) as u64,
        card_budget: figures.map(|f| f.budget),
        card_used: figures.map(|f| f.used),
        card_target: figures.map(|f| f.target()),
        local_budget: figures.map(|f| f.system.saturating_sub(f.shared_budget)),
        local_used: figures.map(|f| f.used.saturating_sub(f.shared_used)),
        shared_budget: figures.map(|f| f.shared_budget),
        shared_used: figures.map(|f| f.shared_used),
        available_ram: available_ram_cached(),
    };
    match recorder.tx.try_send(sample) {
        Ok(()) => {}
        Err(TrySendError::Full(_)) => {
            recorder.dropped.fetch_add(1, Ordering::Relaxed);
        }
        Err(TrySendError::Disconnected(_)) => recorder.active.store(false, Ordering::Release),
    }
}

/// Finalize the run after the title exits. A finite benchmark also stops
/// itself at its configured duration.
pub fn finish() {
    let Some(Some(recorder)) = RECORDER.get() else { return };
    recorder.active.store(false, Ordering::Release);
    if let Some(writer) = recorder.writer.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
        let _ = writer.join();
    }
}

fn available_ram_cached() -> Option<u64> {
    let mut cached = RAM_CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if cached.is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(1)) {
        *cached = Some((Instant::now(), crate::host::available_physical_ram()));
    }
    cached.and_then(|(_, bytes)| bytes)
}

fn write_run(
    rx: Receiver<Sample>,
    csv_path: &Path,
    json_path: &Path,
    tag: &str,
    started: Instant,
    warmup: Duration,
    duration: Option<Duration>,
    active: &AtomicBool,
    dropped: &AtomicU64,
) -> std::io::Result<()> {
    if let Some(parent) = csv_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut csv = BufWriter::new(File::create(csv_path)?);
    writeln!(csv, "frame,elapsed_ms,frame_time_us,card_budget_bytes,card_used_bytes,card_target_bytes,local_budget_bytes,local_used_bytes,shared_budget_bytes,shared_used_bytes,shared_free_bytes,available_system_ram_bytes")?;
    let mut stats = Stats::default();
    let mut last_flush = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(sample) => {
                write_csv_row(&mut csv, &sample)?;
                stats.push(&sample);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        let timed_out = duration.is_some_and(|d| started.elapsed() >= warmup + d);
        let stopping = !active.load(Ordering::Acquire) || timed_out;
        if stopping {
            active.store(false, Ordering::Release);
            while let Ok(sample) = rx.try_recv() {
                write_csv_row(&mut csv, &sample)?;
                stats.push(&sample);
            }
            csv.flush()?;
            write_summary(json_path, tag, &stats, dropped.load(Ordering::Relaxed))?;
            break;
        }
        if last_flush.elapsed() >= Duration::from_secs(1) {
            csv.flush()?;
            write_summary(json_path, tag, &stats, dropped.load(Ordering::Relaxed))?;
            last_flush = Instant::now();
        }
    }
    csv.flush()?;
    write_summary(json_path, tag, &stats, dropped.load(Ordering::Relaxed))?;
    active.store(false, Ordering::Release);
    tracing::info!(csv = %csv_path.display(), json = %json_path.display(), frames = stats.count, "benchmark: finished");
    Ok(())
}

fn write_csv_row(csv: &mut BufWriter<File>, sample: &Sample) -> std::io::Result<()> {
    let shared_free = sample.shared_budget.zip(sample.shared_used).map(|(b, u)| b.saturating_sub(u));
    writeln!(
        csv,
        "{},{:.3},{},{},{},{},{},{},{},{},{},{}",
        sample.frame,
        sample.elapsed.as_secs_f64() * 1000.0,
        sample.frame_us,
        cell(sample.card_budget),
        cell(sample.card_used),
        cell(sample.card_target),
        cell(sample.local_budget),
        cell(sample.local_used),
        cell(sample.shared_budget),
        cell(sample.shared_used),
        cell(shared_free),
        cell(sample.available_ram),
    )
}

fn cell(value: Option<u64>) -> String {
    value.map_or_else(String::new, |v| v.to_string())
}

#[derive(Default)]
struct Stats {
    histogram: Vec<u64>,
    count: u64,
    sum_us: u128,
    worst_us: u64,
    over_33_ms: u64,
    over_50_ms: u64,
    peak_local_used: Option<u64>,
    peak_shared_used: Option<u64>,
    peak_card_used: Option<u64>,
    minimum_card_target: Option<u64>,
    min_available_ram: Option<u64>,
    sampled_seconds: f64,
}

impl Stats {
    fn push(&mut self, sample: &Sample) {
        if self.histogram.is_empty() {
            self.histogram.resize(HISTOGRAM_BUCKETS, 0);
        }
        let bucket = (sample.frame_us / HISTOGRAM_STEP_US).min((HISTOGRAM_BUCKETS - 1) as u64) as usize;
        self.histogram[bucket] += 1;
        self.count += 1;
        self.sum_us += u128::from(sample.frame_us);
        self.worst_us = self.worst_us.max(sample.frame_us);
        self.over_33_ms += u64::from(sample.frame_us >= 33_333);
        self.over_50_ms += u64::from(sample.frame_us >= 50_000);
        self.peak_local_used = max_option(self.peak_local_used, sample.local_used);
        self.peak_shared_used = max_option(self.peak_shared_used, sample.shared_used);
        self.peak_card_used = max_option(self.peak_card_used, sample.card_used);
        self.minimum_card_target = min_option(self.minimum_card_target, sample.card_target);
        self.min_available_ram = min_option(self.min_available_ram, sample.available_ram);
        self.sampled_seconds = self.sampled_seconds.max(sample.elapsed.as_secs_f64());
    }

    fn percentile_ms(&self, share: f64) -> Option<f64> {
        if self.count == 0 { return None }
        let rank = ((self.count as f64 * share).ceil() as u64).max(1);
        let mut seen = 0u64;
        self.histogram.iter().enumerate().find_map(|(bucket, &n)| {
            seen += n;
            (seen >= rank).then_some((bucket as f64 * HISTOGRAM_STEP_US as f64 + HISTOGRAM_STEP_US as f64 / 2.0) / 1000.0)
        })
    }

    fn average_fps(&self) -> Option<f64> {
        (self.count > 0 && self.sum_us > 0).then(|| self.count as f64 * 1_000_000.0 / self.sum_us as f64)
    }

    fn low_fps(&self, share: f64) -> Option<f64> {
        if self.count == 0 { return None }
        let take = ((self.count as f64 * share).ceil() as u64).max(1);
        let mut remaining = take;
        let mut time_us = 0u128;
        for (bucket, &n) in self.histogram.iter().enumerate().rev() {
            let included = n.min(remaining);
            let center_us = bucket as u128 * u128::from(HISTOGRAM_STEP_US) + u128::from(HISTOGRAM_STEP_US / 2);
            time_us += center_us * u128::from(included);
            remaining -= included;
            if remaining == 0 { break }
        }
        (time_us > 0).then(|| take as f64 * 1_000_000.0 / time_us as f64)
    }
}

fn max_option(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) { (Some(a), Some(b)) => Some(a.max(b)), (Some(a), None) => Some(a), (None, b) => b }
}

fn min_option(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) { (Some(a), Some(b)) => Some(a.min(b)), (Some(a), None) => Some(a), (None, b) => b }
}

fn json_num(value: Option<f64>) -> String {
    value.filter(|v| v.is_finite()).map_or_else(|| "null".to_owned(), |v| format!("{v:.3}"))
}

fn json_bytes(value: Option<u64>) -> String {
    value.map_or_else(|| "null".to_owned(), |v| v.to_string())
}

fn write_summary(path: &Path, tag: &str, stats: &Stats, dropped: u64) -> std::io::Result<()> {
    let p50 = stats.percentile_ms(0.50);
    let p95 = stats.percentile_ms(0.95);
    let p99 = stats.percentile_ms(0.99);
    let mean_ms = (stats.count > 0).then(|| stats.sum_us as f64 / stats.count as f64 / 1000.0);
    let summary = format!(
        "{{\n  \"schema_version\": 1,\n  \"tag\": \"{tag}\",\n  \"frames\": {},\n  \"sampled_seconds\": {:.3},\n  \"average_fps\": {},\n  \"one_percent_low_fps\": {},\n  \"point_one_percent_low_fps\": {},\n  \"frame_time_ms\": {{\"mean\": {}, \"p50\": {}, \"p95\": {}, \"p99\": {}, \"worst\": {}}},\n  \"stutters_over_33_3ms\": {},\n  \"stutters_over_50ms\": {},\n  \"dropped_csv_samples\": {},\n  \"peak_card_memory_used_bytes\": {},\n  \"minimum_card_memory_target_bytes\": {},\n  \"peak_local_memory_used_bytes\": {},\n  \"peak_shared_memory_used_bytes\": {},\n  \"minimum_available_system_ram_bytes\": {}\n}}\n",
        stats.count,
        stats.sampled_seconds,
        json_num(stats.average_fps()),
        json_num(stats.low_fps(0.01)),
        json_num(stats.low_fps(0.001)),
        json_num(mean_ms),
        json_num(p50),
        json_num(p95),
        json_num(p99),
        json_num((stats.count > 0).then_some(stats.worst_us as f64 / 1000.0)),
        stats.over_33_ms,
        stats.over_50_ms,
        dropped,
        json_bytes(stats.peak_card_used),
        json_bytes(stats.minimum_card_target),
        json_bytes(stats.peak_local_used),
        json_bytes(stats.peak_shared_used),
        json_bytes(stats.min_available_ram),
    );
    fs::write(path, summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benchmark_mode_accepts_duration_or_until_exit() {
        assert_eq!(parse_mode(None), Mode::Off);
        assert_eq!(parse_mode(Some("off")), Mode::Off);
        assert_eq!(parse_mode(Some("1")), Mode::UntilExit);
        assert_eq!(parse_mode(Some("true")), Mode::UntilExit);
        assert_eq!(parse_mode(Some("30")), Mode::For(Duration::from_secs(30)));
        assert_eq!(parse_mode(Some("0.5")), Mode::For(Duration::from_millis(500)));
        assert_eq!(parse_mode(Some("-1")), Mode::Off);
    }

    #[test]
    fn warmup_and_tag_are_bounded_and_safe() {
        assert_eq!(warmup_from(None), DEFAULT_WARMUP);
        assert_eq!(warmup_from(Some("0")), Duration::ZERO);
        assert_eq!(warmup_from(Some("bad")), DEFAULT_WARMUP);
        assert_eq!(safe_tag(Some("680M run/1")), "680M-run-1");
        assert_eq!(safe_tag(Some("../")), "run");
    }

    fn stats_for(frame_times_us: &[u64]) -> Stats {
        let mut stats = Stats::default();
        for (i, &frame_us) in frame_times_us.iter().enumerate() {
            stats.push(&Sample {
                frame: i as u64,
                elapsed: Duration::from_millis(i as u64 * 16),
                frame_us,
                card_budget: None,
                card_used: None,
                card_target: None,
                local_budget: None,
                local_used: None,
                shared_budget: None,
                shared_used: None,
                available_ram: None,
            });
        }
        stats
    }

    #[test]
    fn low_tail_reports_slow_frames_hidden_by_average_fps() {
        let stats = stats_for(&[22_222, 22_222, 22_222, 50_000, 50_000]);
        assert!((stats.average_fps().unwrap() - 30.0).abs() < 0.1);
        assert!((stats.low_fps(0.2).unwrap() - 20.0).abs() < 0.1);
        assert_eq!(stats.over_50_ms, 2);
        assert_eq!(stats.worst_us, 50_000);
    }

    #[test]
    fn histogram_percentiles_use_nearest_rank_and_fixed_memory() {
        let stats = stats_for(&[10_000, 20_000, 30_000, 40_000]);
        assert_eq!(stats.percentile_ms(0.50), Some(20.05));
        assert_eq!(stats.percentile_ms(0.99), Some(40.05));
        assert_eq!(stats.histogram.len(), HISTOGRAM_BUCKETS);
    }
}
