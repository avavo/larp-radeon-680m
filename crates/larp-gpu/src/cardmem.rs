//! The card's memory as one budget for the whole layer: what the system
//! allows, what the layer aims to stay under, and what each pool may be
//! asked to give up for it.
//!
//! The system accounts a budget of the card's own memory to the process and
//! does not refuse what goes past it: it moves the excess to the PC's
//! memory, the card then reads it from there, and frames take seconds until
//! the device is removed (two release runs on a card with a budget of
//! 7.1 GB, as a Series S: 11.8 and 13.6 GB in use at the removal). Nothing
//! of the title's sizes itself by the host's card (its budgets are constants
//! by console), so the bound is the layer's to keep. `crate::hostmem` is
//! the account of what each pool holds; this module is what is done with it.
//!
//! **The figures.** The system's budget and use ([`figures`]) are asked once
//! a frame and held: every reader in a frame goes by the same figures, and
//! a copy made on a title thread costs no call into the system. The launch
//! may name a lower budget (`larp run --card-budget`, [`ask`]): for a
//! card other programs share, and for a run on a large card that is to
//! behave as a small one.
//!
//! **The target** is the budget less a margin ([`Figures::target`]): the
//! system's budget moves by hundreds of MB while a title runs, and what no
//! pool names (the runtime's and the driver's own) grows with it. The layer
//! aims to keep the use at or under the target.
//!
//! **The classes.** A pool is of one class ([`Class`]), which says what is
//! done with it when the use nears the target, in this order:
//! - a cache is dropped (the kept mip textures, `crate::mips` `Store::trim`;
//!   free space of the layer's heaps);
//! - what can be placed in the PC's memory instead is placed there
//!   ([`may_place`], asked when a copy is made);
//! - the title's own demand is left to the title, which bounds it by its
//!   fixed stream budget. The budget is never moved while the world runs;
//!   after sustained budget refusals only, a manual maximum texture drop can
//!   temporarily fall back by one more streamed-texture band. The title then
//!   streams the coarser band by its own level choice;
//! - the rest is required and is never refused.
//!
//! What was given up is counted in every build and said with the account's
//! line ([`line`]).

use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::hostmem::Pool;

/// What may be done with a pool's memory when the use nears the target
/// (module comment), in the order it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Class {
    /// Held to save work, made again from what the title or the layer still
    /// has: dropped first.
    Cache = 0,
    /// On the card for speed, with a variant in the PC's memory.
    Placeable,
    /// What the title streams, bounded by its own stream budget.
    TitleDemand,
    /// What the title's frame cannot do without.
    Required,
}

/// Every class, in [`Class`]'s order, with its name in the line.
pub(crate) const CLASSES: [(Class, &str); 4] = [
    (Class::Cache, "cache"),
    (Class::Placeable, "placeable"),
    (Class::TitleDemand, "the title's streaming"),
    (Class::Required, "required"),
];

/// The class of `pool`'s memory on the card. The streamed textures are two
/// classes in one pool: the kept ones are a cache, counted apart by the
/// caller (`crate::mips::kept_bytes`).
pub(crate) fn class(pool: Pool) -> Class {
    match pool {
        Pool::Streamed | Pool::Geometry => Class::TitleDemand,
        Pool::Copies | Pool::Bind => Class::Placeable,
        Pool::Textures
        | Pool::FedHeap
        | Pool::RayTracing
        | Pool::FrameGen
        | Pool::Sharpen
        | Pool::Upload
        | Pool::ReadBack
        | Pool::Diagnostics
        | Pool::AliasPool => Class::Required,
    }
}

/// The budget the launch asked for, in bytes; 0: the system's.
static ASKED: AtomicU64 = AtomicU64::new(0);

/// The launch names a budget of the card's memory (`larp run
/// --card-budget`), in bytes: it takes the place of the system's where it
/// is lower. Call before the title runs.
pub fn ask(budget: Option<u64>) {
    ASKED.store(budget.unwrap_or(0), Relaxed);
    if let Some(b) = budget {
        tracing::info!("card memory: budget {} MB (--card-budget); the lower of it and the system's holds", b >> 20);
    }
}

/// The default shared-memory allowance for integrated/UMA adapters. The
/// 680M reports a small local segment and a much larger non-local segment;
/// treating the latter as freely available lets D3D12 push the game into
/// system-RAM pressure and eventual device removal.
// 1.5 GiB is a safer ceiling for 680M-class iGPUs: Windows and the game still
// need the rest of system RAM, even though DXGI reports it as non-local video
// memory. Users with more headroom can raise it with LARP_UMA_SHARED_BUDGET_MB.
const UMA_SHARED_DEFAULT: u64 = 1536 << 20;

#[derive(Clone, Copy)]
struct UmaConfig {
    enabled: bool,
    shared_cap: u64,
}

fn uma_config() -> UmaConfig {
    static CONFIG: OnceLock<UmaConfig> = OnceLock::new();
    *CONFIG.get_or_init(|| {
        let enabled = !std::env::var("LARP_UMA_PROFILE").is_ok_and(|v| {
            matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")
        });
        let shared_cap = std::env::var("LARP_UMA_SHARED_BUDGET_MB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map_or(UMA_SHARED_DEFAULT, |mb| (mb << 20).clamp(512 << 20, 8 << 30));
        UmaConfig { enabled, shared_cap }
    })
}

/// The effective shared-memory cap for a UMA adapter, or `None` for a
/// discrete adapter or an explicitly disabled profile. The profile is
/// deliberately opt-out: `LARP_UMA_PROFILE=0` disables it and
/// `LARP_UMA_SHARED_BUDGET_MB` adjusts its shared allowance.
fn uma_shared_cap(uma: bool, radeon_680m: bool) -> Option<u64> {
    let config = uma_config();
    if !config.enabled {
        return None;
    }
    if !is_uma_adapter(uma, radeon_680m) {
        return None;
    }
    Some(config.shared_cap)
}

fn is_uma_adapter(uma: bool, radeon_680m: bool) -> bool {
    uma || radeon_680m
}

/// Whether the host is currently using the conservative UMA profile.
pub(crate) fn low_memory_uma() -> bool {
    crate::host::host()
        .and_then(|h| uma_shared_cap(h.is_uma(), h.is_radeon_680m()))
        .is_some()
}

/// The card's memory as the layer goes by it, in bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Figures {
    /// The budget: the system's, or the launch's where that is lower.
    pub(crate) budget: u64,
    /// The system's own budget.
    pub(crate) system: u64,
    /// The card's own memory in use, by the system's count.
    pub(crate) used: u64,
    /// The capped shared-memory budget included for a UMA adapter.
    pub(crate) shared_budget: u64,
    /// Shared memory in use, by the system's count.
    pub(crate) shared_used: u64,
}

impl Figures {
    /// What the layer aims to stay under: the budget less a sixteenth of
    /// it, at least [`MARGIN_LEAST`].
    pub(crate) fn target(&self) -> u64 {
        self.budget.saturating_sub((self.budget / 16).max(MARGIN_LEAST))
    }

    /// The free space the streamed textures' heaps are held at while the
    /// use is near the target (`crate::mips` `Store::trim`): what the
    /// textures of the next frames take with no heap made. A sixteenth of
    /// the budget, between [`RESERVE_LEAST`] and [`RESERVE_MOST`].
    pub(crate) fn reserve(&self) -> u64 {
        (self.budget / 16).clamp(RESERVE_LEAST, RESERVE_MOST)
    }
}

/// The least margin between the budget and the target.
const MARGIN_LEAST: u64 = 256 << 20;
/// The bounds of [`Figures::reserve`].
const RESERVE_LEAST: u64 = 256 << 20;
const RESERVE_MOST: u64 = 1 << 30;

/// How long figures are held when no frame begins (a load).
const HELD: Duration = Duration::from_millis(50);

/// The last look at the system: the frame and the time of it, what it
/// gave, and the bytes of the streamed textures' heaps then.
struct Look {
    frame: u64,
    at: Option<Instant>,
    figures: Option<Figures>,
    heaps: u64,
}

static LOOK: Mutex<Look> = Mutex::new(Look { frame: 0, at: None, figures: None, heaps: 0 });

/// The figures of this frame and the streamed textures' heaps' bytes at the
/// look that gave them; the system is asked at the first call of a frame
/// (and after [`HELD`] where none begins). `None`: the system reports none.
fn look() -> (Option<Figures>, u64) {
    let frame = crate::frame::current();
    let mut l = LOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if l.at.is_some_and(|at| l.frame == frame && at.elapsed() < HELD) {
        return (l.figures, l.heaps);
    }
    let asked = ASKED.load(Relaxed);
    let mut uma = false;
    l.figures = crate::host::host().and_then(|h| {
        let radeon_680m = h.is_radeon_680m();
        let is_uma = h.is_uma();
        let [[local_budget, local_used, ..], [shared_budget, shared_used, ..]] = h.video_memory_groups()?;
        let shared_cap = uma_shared_cap(is_uma, radeon_680m);
        uma = shared_cap.is_some();
        let shared_budget = shared_cap.map_or(0, |cap| shared_budget.min(cap));
        let shared_used = shared_cap.map_or(0, |_| shared_used);
        let system = local_budget.saturating_add(shared_budget);
        let used = local_used.saturating_add(shared_used);
        Some(Figures {
            budget: if asked == 0 { system } else { system.min(asked) },
            system,
            used,
            shared_budget,
            shared_used,
        })
    });
    l.heaps = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps);
    adapt_texture_detail(l.figures, uma);
    PLACED_SINCE.store(0, Relaxed);
    (l.frame, l.at) = (frame, Some(Instant::now()));
    add(LOOKS, 1);
    if l.figures.is_some_and(|f| f.used > f.target()) {
        add(LOOKS_OVER, 1);
    }
    (l.figures, l.heaps)
}

/// The card's memory as the layer goes by it this frame; `None`: the
/// system reports no figures.
pub(crate) fn figures() -> Option<Figures> {
    look().0
}

/// The texture detail the player asked for (`larp_game` `settings.rs`
/// `Target::TextureDetail`): how many levels below the title's choice every
/// streamed texture is asked for, 0 to 2. The title's own band choice is
/// replaced whole by one that takes this many bands off its answer
/// (`apps/larp` `hooks.rs` `stream_band`); the title then drops the
/// levels through its own jobs and sets its own views. Textures loaded
/// whole with their resource have no bands and keep every level.
static TEXTURE_DROP: AtomicU64 = AtomicU64::new(0);
/// Additional levels dropped automatically while UMA memory stays over budget;
/// normally used only when the player selects Full. Manual -1 stays exact;
/// manual -2 can use one emergency level after sustained pager budget refusals.
static ADAPTIVE_TEXTURE_DROP: AtomicU64 = AtomicU64::new(0);
/// A pager allocation refused by the fixed stream budget since the last memory look.
static STREAM_BUDGET_STARVED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether the title's band choice is the layer's (`stream_band` placed).
static TEXTURE_DROP_PLACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The player's texture detail: `levels` below the title's choice.
pub fn ask_texture_drop(levels: u32) {
    let levels = levels.min(MOST_TEXTURE_DROP);
    if TEXTURE_DROP.swap(u64::from(levels), Relaxed) != u64::from(levels) {
        tracing::info!("card memory: streamed textures {levels} levels below the title's choice");
    }
}

/// Repeated refusals are required before the emergency texture fallback acts.
pub(crate) fn note_stream_budget_starved() {
    STREAM_BUDGET_STARVED.store(true, Relaxed);
}

/// The most levels [`ask_texture_drop`] takes: the bands are four, and the
/// coarsest stays.
const MOST_TEXTURE_DROP: u32 = 2;

const TEXTURE_PRESSURE_FIRST_DELAY: Duration = Duration::from_secs(2);
const TEXTURE_PRESSURE_NEXT_DELAY: Duration = Duration::from_secs(4);
const TEXTURE_PRESSURE_RECOVERY_DELAY: Duration = Duration::from_secs(12);

#[derive(Default)]
struct TexturePressure {
    adaptive_levels: u32,
    manual_levels: u32,
    over_since: Option<Instant>,
    cool_since: Option<Instant>,
}

impl TexturePressure {
    fn clear_intervals(&mut self) {
        self.over_since = None;
        self.cool_since = None;
    }

    fn update(
        &mut self,
        figures: Figures,
        manual_levels: u32,
        stream_starved: bool,
        now: Instant,
    ) -> Option<u32> {
        if manual_levels != self.manual_levels {
            self.manual_levels = manual_levels;
            let changed = self.adaptive_levels != 0;
            self.adaptive_levels = 0;
            self.clear_intervals();
            if changed {
                return Some(0);
            }
        }
        let emergency = manual_levels == MOST_TEXTURE_DROP;
        if manual_levels > 0 && !emergency {
            let changed = self.adaptive_levels != 0;
            self.adaptive_levels = 0;
            self.clear_intervals();
            return changed.then_some(0);
        }

        // The menu exposes at most two levels. Manual -2 may take one extra
        // emergency step, which still leaves the coarsest band.
        let available = if emergency { 1 } else { MOST_TEXTURE_DROP };
        if self.adaptive_levels > available {
            self.adaptive_levels = available;
            self.over_since = None;
            self.cool_since = None;
            return Some(self.adaptive_levels);
        }

        let pressured = if emergency {
            stream_starved
        } else {
            figures.used > figures.target()
        };
        let recovered = if emergency {
            !stream_starved
        } else {
            figures.used.saturating_add(figures.reserve()) < figures.target()
        };
        if pressured {
            self.cool_since = None;
            let since = *self.over_since.get_or_insert(now);
            let delay = if self.adaptive_levels == 0 {
                TEXTURE_PRESSURE_FIRST_DELAY
            } else {
                TEXTURE_PRESSURE_NEXT_DELAY
            };
            if self.adaptive_levels < available && now.duration_since(since) >= delay {
                self.adaptive_levels += 1;
                self.over_since = Some(now);
                return Some(self.adaptive_levels);
            }
        } else if recovered {
            self.over_since = None;
            let since = *self.cool_since.get_or_insert(now);
            if self.adaptive_levels > 0 && now.duration_since(since) >= TEXTURE_PRESSURE_RECOVERY_DELAY {
                self.adaptive_levels -= 1;
                self.cool_since = Some(now);
                return Some(self.adaptive_levels);
            }
        } else {
            // The space between thresholds is a hysteresis band.
            self.over_since = None;
            self.cool_since = None;
        }
        None
    }
}

static TEXTURE_PRESSURE: Mutex<TexturePressure> = Mutex::new(TexturePressure {
    adaptive_levels: 0,
    manual_levels: 0,
    over_since: None,
    cool_since: None,
});

fn adapt_texture_detail(figures: Option<Figures>, uma: bool) {
    if !uma {
        STREAM_BUDGET_STARVED.store(false, Relaxed);
        TEXTURE_PRESSURE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear_intervals();
        return;
    }
    let Some(figures) = figures else {
        STREAM_BUDGET_STARVED.store(false, Relaxed);
        TEXTURE_PRESSURE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear_intervals();
        return;
    };
    let manual_levels = TEXTURE_DROP.load(Relaxed) as u32;
    let stream_starved = STREAM_BUDGET_STARVED.swap(false, Relaxed);
    let mut pressure = TEXTURE_PRESSURE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let old_levels = pressure.adaptive_levels;
    if let Some(levels) = pressure.update(figures, manual_levels, stream_starved, Instant::now()) {
        let old_total = total_texture_drop(manual_levels, old_levels);
        ADAPTIVE_TEXTURE_DROP.store(u64::from(levels), Relaxed);
        let new_total = total_texture_drop(manual_levels, levels);
        if new_total > old_total {
            if manual_levels == MOST_TEXTURE_DROP {
                tracing::warn!(
                    manual_levels,
                    adaptive_levels = levels,
                    stream_starved,
                    used_mb = figures.used >> 20,
                    target_mb = figures.target() >> 20,
                    shared_used_mb = figures.shared_used >> 20,
                    shared_budget_mb = figures.shared_budget >> 20,
                    "card memory: activated emergency streamed-texture fallback after sustained stream-budget starvation"
                );
            } else {
                tracing::warn!(
                    manual_levels,
                    adaptive_levels = levels,
                    used_mb = figures.used >> 20,
                    target_mb = figures.target() >> 20,
                    shared_used_mb = figures.shared_used >> 20,
                    shared_budget_mb = figures.shared_budget >> 20,
                    "card memory: reduced streamed-texture detail after sustained UMA pressure"
                );
            }
        } else if new_total < old_total {
            if manual_levels == MOST_TEXTURE_DROP {
                tracing::info!(
                    manual_levels,
                    adaptive_levels = levels,
                    stream_starved,
                    "card memory: restored the manual streamed-texture level after stream-budget refusals subsided"
                );
            } else {
                tracing::info!(
                    manual_levels,
                    adaptive_levels = levels,
                    used_mb = figures.used >> 20,
                    target_mb = figures.target() >> 20,
                    shared_used_mb = figures.shared_used >> 20,
                    shared_budget_mb = figures.shared_budget >> 20,
                    "card memory: restored streamed-texture detail after UMA memory recovered"
                );
            }
        }
    }
}

fn total_texture_drop(manual_levels: u32, adaptive_levels: u32) -> u32 {
    let manual = manual_levels.min(MOST_TEXTURE_DROP);
    if manual == MOST_TEXTURE_DROP {
        manual + adaptive_levels.min(1)
    } else if manual > 0 {
        manual
    } else {
        adaptive_levels.min(MOST_TEXTURE_DROP)
    }
}

/// The levels below the title's choice; read at every band the title
/// chooses.
pub fn texture_drop() -> u32 {
    total_texture_drop(TEXTURE_DROP.load(Relaxed) as u32, ADAPTIVE_TEXTURE_DROP.load(Relaxed) as u32)
}

/// The title's band choice is the layer's: [`ask_texture_drop`] reaches it.
pub fn texture_drop_placed() {
    TEXTURE_DROP_PLACED.store(true, Relaxed);
}

/// The texture detail's line for the menu: empty when it takes effect.
pub fn texture_drop_status() -> String {
    if TEXTURE_DROP_PLACED.load(Relaxed) {
        String::new()
    } else {
        larp_core::i18n::text("status.texture_drop_inactive").to_owned()
    }
}

/// Whether the streamed textures' heaps may grow by `bytes`: the use, with
/// what those heaps grew by since the frame's look, stays at or under the
/// target. With no figures, they may.
pub(crate) fn may_grow(bytes: u64) -> bool {
    let (Some(f), at_look) = look() else { return true };
    let grown = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps.saturating_sub(at_look));
    f.used + grown + bytes <= f.target()
}

/// Whether a copy of title memory of `bytes` may be made in the card's
/// memory instead of the PC's (`crate::shadow`): with it the use stays
/// under four fifths of the budget. Copies are made as the world loads,
/// before its textures and targets are on the card: the fifth is theirs.
/// With no figures, it may. What was allowed since the frame's look is
/// counted with the use: a load makes many copies between two looks.
pub(crate) fn may_place(bytes: u64) -> bool {
    let Some(f) = figures() else { return true };
    let may = f.used + PLACED_SINCE.load(Relaxed) + bytes <= f.budget / 10 * 8;
    if may {
        PLACED_SINCE.fetch_add(bytes, Relaxed);
    }
    may
}

/// Whether the host copies of the title's alias pool share memory as the
/// title's resources share pages (`crate::poolheap`): on a card whose
/// budget is under [`SHARE_UNDER`]. Sharing saves memory and nothing else,
/// so a card with room keeps a host copy of its own for each resource.
/// `LARP_ALIAS_SHARE=1` or `0` says it for the run, whatever the card.
pub(crate) fn share_pool() -> bool {
    static ASKED: std::sync::LazyLock<Option<bool>> =
        std::sync::LazyLock::new(|| match std::env::var("LARP_ALIAS_SHARE").as_deref() {
            Ok("1") => Some(true),
            Ok("0") => Some(false),
            _ => None,
        });
    // By the first figures there are, and then for the run: the budget
    // moves while the title runs, and a pool laid out is not taken apart.
    static BY_BUDGET: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    ASKED.unwrap_or_else(|| match BY_BUDGET.get() {
        Some(&share) => share,
        None => figures().is_some_and(|f| *BY_BUDGET.get_or_init(|| f.budget < SHARE_UNDER)),
    })
}

/// The budget under which the alias pool's host copies share memory
/// ([`share_pool`]): as a Series S, with a host copy each, the layer held
/// 9.4 to 9.7 GB on the card. (The system's budget is under the card's
/// size: a card of 10 GB has about 9.)
const SHARE_UNDER: u64 = 10 << 30;

/// The bytes [`may_place`] allowed since the last look at the system.
static PLACED_SINCE: AtomicU64 = AtomicU64::new(0);

// What was given up and what went past the target, since the last line.
const LOOKS: usize = 0;
const LOOKS_OVER: usize = 1;
/// Kept textures dropped for the target, and their bytes.
pub(crate) const KEPT_DROPPED: usize = 2;
pub(crate) const KEPT_DROPPED_BYTES: usize = 3;
/// Textures placed in a heap made past the target (no room in the heaps
/// there were), and textures larger than a heap, given one of their own.
pub(crate) const PAST_TARGET: usize = 4;
pub(crate) const OWN_HEAP: usize = 5;
/// Streamed textures placed; those of them placed on 4 KiB, and the bytes
/// that took less than the default alignment would have
/// (`crate::texheap`).
pub(crate) const PLACED: usize = 6;
pub(crate) const PLACED_SMALL: usize = 7;
pub(crate) const PLACED_SMALL_SAVED: usize = 8;
const COUNTS: usize = 9;

static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

/// Counts `n` of `what` (one of the constants above).
pub(crate) fn add(what: usize, n: u64) {
    COUNT[what].fetch_add(n, Relaxed);
}

/// The budget's part of the account's line (`crate::hostmem` `line`), with
/// `kept` bytes of kept textures and the account `a`; the counts are since
/// the last call.
pub(crate) fn line(a: &crate::hostmem::Account, kept: u64) -> String {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].swap(0, Relaxed));
    let mb = |b: u64| b >> 20;
    let Some(f) = figures() else {
        return "; the card's budget: the system reports no figures, so nothing is bounded".to_owned();
    };
    let mut by = [0u64; CLASSES.len()];
    for (pool, bytes) in a.largest(crate::hostmem::Place::Card) {
        by[class(pool) as usize] += bytes;
    }
    // The kept textures are the streamed pool's cache; the heaps' free
    // space is nobody's.
    let kept = kept.min(by[Class::TitleDemand as usize]);
    by[Class::TitleDemand as usize] -= kept;
    by[Class::Cache as usize] += kept + a.free[crate::hostmem::Place::Card as usize];
    let named: u64 = by.iter().sum();
    by[Class::Required as usize] += f.used.saturating_sub(named);
    let classes = CLASSES.iter().map(|&(class, name)| format!("{name} {}", mb(by[class as usize]))).collect::<Vec<_>>().join(", ");
    let heaps = crate::texheap::blocks().map_or(String::new(), |[blocks, pooled, all]| {
        format!(
            "; the streamed textures' heaps: {blocks} of {} MB, {} MB in heaps of one texture",
            mb(crate::texheap::BLOCK),
            mb(all.saturating_sub(pooled))
        )
    });
    format!(
        "; the card's budget: target {} of a budget of {}{}, {} MB free (shared {} of {} MB free), the use {} it by {}; by class: {classes} (what no pool names \
         is with the required){heaps}; since the last line: {} of {} looks over the target, {} kept textures dropped for \
         it ({} MB), {} textures placed in a heap made past it, {} given a heap of their own; of {} streamed textures \
         placed {} on 4 KiB, {} MB less than at 64 KiB",
        mb(f.target()),
        mb(f.budget),
        if f.budget < f.system { " (--card-budget)" } else { "" },
        mb(f.budget.saturating_sub(f.used)),
        mb(f.shared_budget.saturating_sub(f.shared_used)),
        mb(f.shared_budget),
        if f.used > f.target() { "over" } else { "under" },
        mb(f.used.abs_diff(f.target())),
        c[LOOKS_OVER],
        c[LOOKS],
        c[KEPT_DROPPED],
        mb(c[KEPT_DROPPED_BYTES]),
        c[PAST_TARGET],
        c[OWN_HEAP],
        c[PLACED],
        c[PLACED_SMALL],
        mb(c[PLACED_SMALL_SAVED]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_figures(used: u64) -> Figures {
        let budget = 2 << 30;
        Figures { budget, system: budget, used, shared_budget: 0, shared_used: 0 }
    }

    #[test]
    fn radeon_680m_pci_id_enables_uma_fallback() {
        assert!(!is_uma_adapter(false, false));
        assert!(is_uma_adapter(false, true));
    }

    #[test]
    fn discrete_adapter_is_not_misclassified_as_uma() {
        // Even a discrete GPU may report a very large non-local segment.
        assert!(!is_uma_adapter(false, false));
    }

    #[test]
    fn architecture_flag_detects_other_uma_adapters() {
        assert!(is_uma_adapter(true, false));
    }

    #[test]
    fn texture_pressure_requires_sustained_over_budget_use() {
        let mut pressure = TexturePressure::default();
        let start = Instant::now();
        let over = make_figures(make_figures(0).target() + 1);

        assert_eq!(pressure.update(over, 0, false, start), None);
        assert_eq!(pressure.update(over, 0, false, start + Duration::from_millis(1999)), None);
        assert_eq!(pressure.update(over, 0, false, start + Duration::from_secs(2)), Some(1));
        assert_eq!(pressure.update(over, 0, false, start + Duration::from_millis(5999)), None);
        assert_eq!(pressure.update(over, 0, false, start + Duration::from_secs(6)), Some(2));
    }

    #[test]
    fn texture_detail_recovers_one_level_at_a_time_after_cooldown() {
        let mut pressure = TexturePressure { adaptive_levels: 2, ..TexturePressure::default() };
        let start = Instant::now();
        let cool = make_figures(make_figures(0).target() - make_figures(0).reserve() - 1);

        assert_eq!(pressure.update(cool, 0, false, start), None);
        assert_eq!(pressure.update(cool, 0, false, start + Duration::from_millis(11_999)), None);
        assert_eq!(pressure.update(cool, 0, false, start + Duration::from_secs(12)), Some(1));
        assert_eq!(pressure.update(cool, 0, false, start + Duration::from_secs(24)), Some(0));
    }

    #[test]
    fn manual_texture_levels_are_exact_and_full_uses_adaptation() {
        assert_eq!(total_texture_drop(0, 2), 2);
        assert_eq!(total_texture_drop(1, 1), 1);
        assert_eq!(total_texture_drop(2, 0), 2);
        assert_eq!(total_texture_drop(2, 1), 3);
        assert_eq!(total_texture_drop(2, u32::MAX), 3);
        assert_eq!(total_texture_drop(u32::MAX, u32::MAX), 3);
    }

    #[test]
    fn manual_maximum_uses_one_emergency_level_only_after_sustained_budget_refusals() {
        let mut pressure = TexturePressure::default();
        let start = Instant::now();

        assert_eq!(pressure.update(make_figures(0), 2, true, start), None);
        assert_eq!(pressure.update(make_figures(0), 2, true, start + Duration::from_millis(1999)), None);
        assert_eq!(pressure.update(make_figures(0), 2, true, start + Duration::from_secs(2)), Some(1));
        assert_eq!(total_texture_drop(2, pressure.adaptive_levels), 3);
        assert_eq!(pressure.update(make_figures(0), 2, true, start + Duration::from_secs(4)), None);
        assert_eq!(pressure.adaptive_levels, 1);
    }

    #[test]
    fn emergency_level_recovers_after_budget_refusals_stop() {
        let mut pressure = TexturePressure { adaptive_levels: 1, manual_levels: 2, ..TexturePressure::default() };
        let start = Instant::now();

        assert_eq!(pressure.update(make_figures(0), 2, false, start), None);
        assert_eq!(pressure.update(make_figures(0), 2, false, start + Duration::from_millis(11_999)), None);
        assert_eq!(pressure.update(make_figures(0), 2, false, start + Duration::from_secs(12)), Some(0));
        assert_eq!(total_texture_drop(2, pressure.adaptive_levels), 2);
    }

    #[test]
    fn switching_from_full_does_not_inherit_an_automatic_drop_at_manual_maximum() {
        let mut pressure = TexturePressure { adaptive_levels: 1, ..TexturePressure::default() };
        let now = Instant::now();

        assert_eq!(pressure.update(make_figures(0), 2, false, now), Some(0));
        assert_eq!(total_texture_drop(2, pressure.adaptive_levels), 2);
        assert_eq!(pressure.update(make_figures(0), 2, false, now + Duration::from_secs(1)), None);
        assert_eq!(total_texture_drop(2, pressure.adaptive_levels), 2);
    }

    #[test]
    fn selecting_manual_texture_detail_clears_automatic_levels() {
        let mut pressure = TexturePressure { adaptive_levels: 2, ..TexturePressure::default() };
        let now = Instant::now();
        let over = make_figures(make_figures(0).target() + 1);

        assert_eq!(pressure.update(over, 1, true, now), Some(0));
        assert_eq!(pressure.adaptive_levels, 0);
        assert_eq!(total_texture_drop(1, pressure.adaptive_levels), 1);
        assert_eq!(
            pressure.update(over, 1, true, now + Duration::from_secs(10)),
            None
        );
        assert_eq!(pressure.adaptive_levels, 0);
    }

    #[test]
    fn missing_memory_samples_do_not_count_toward_pressure_duration() {
        let mut pressure = TexturePressure::default();
        let start = Instant::now();
        let over = make_figures(make_figures(0).target() + 1);

        assert_eq!(pressure.update(over, 0, false, start), None);
        pressure.clear_intervals();
        assert_eq!(pressure.update(over, 0, false, start + Duration::from_secs(5)), None);
        assert_eq!(pressure.update(over, 0, false, start + Duration::from_secs(7)), Some(1));
    }
}
