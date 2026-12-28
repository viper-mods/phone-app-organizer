//! Pure, `#![no_std]` phone home screen layout resolver, multi-page partitioner,
//! deduplication, collision auto-relocation, ordering operations, and persistence codecs.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// Verified GTA VI `1.0.2.1` DataModel & cellphone hashes.
pub const HASH_UI_HOMESCREEN_APP: u32 = 0x5AF9_E133; // joaat("UiHomeScreenApp")
pub const HASH_HOMESCREEN_DYNAMIC_APP_LIST: u32 = 0x5BB4_C195; // joaat("_homeScreenDynamicAppList")
pub const CHANNEL_CELLPHONE_CI: u32 = 0xC44A_10D7; // joaat("cellphone") / CELLPHONE CI
pub const CHANNEL_CELLPHONE_CS: u32 = 0xF8B7_61CE; // CELLPHONE CS
pub const EV_TYPE_ITEM_FOCUSED: u32 = 0x9847_50E7; // EVENT_FOCUS
pub const EV_TYPE_ITEM_FOCUS_LOST: u32 = 0xDA4D_50F6; // EVENT_FOCUS_LOST
pub const EV_TYPE_ITEM_SELECTED: u32 = 0xB841_988C; // EVENT_SELECT
pub const EV_TYPE_APP_LAUNCHED: u32 = 0xE15D_E0A1; // EVENT_LAUNCH
pub const EV_TYPE_PHONE_EXITED: u32 = 0xDE4D_21CB; // EVENT_EXIT

/// Default number of apps per phone home screen page (3x4 phone grid, fits stock + popular mod apps on Page 1).
pub const DEFAULT_APPS_PER_PAGE: usize = 12;
/// Maximum number of home screen pages supported.
pub const MAX_PAGES: usize = 16;
/// Maximum configurable apps per page (0 means unlimited / single-page mode).
pub const MAX_APPS_PER_PAGE: usize = 24;
/// Presets exposed in the in-game Mod Menu (`0` = Off / Single Page).
pub const APPS_PER_PAGE_PRESETS: &[usize] = &[12, 9, 6, 16, 0];

/// Case-sensitive JOAAT32 hash (matches RAGE `atStringHash`).
pub const fn joaat(s: &[u8]) -> u32 {
    let mut h: u32 = 0;
    let mut i = 0;
    while i < s.len() {
        h = h.wrapping_add(s[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// FNV-1a 64-bit hash over a slice of `u32` path segments for stable `data_context` keys.
pub fn hash_path_u64(hashes: &[u32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &seg in hashes {
        for b in seg.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// Derives a stable `(app_id, data_context_key, is_custom)` from a `PathDataContext` hash path.
///
/// - Stock home screen tiles typically bind `[UiHomeScreenApp, _homeScreenDynamicAppList, <key>]`.
/// - Custom mod apps (Custom Radio, VISF Fappages/Pester, Panda Mart, Vice Hustle, etc.) bind
///   `[<ModRootHash>, <_homeTile>, ...]`.
pub fn classify_path(hashes: &[u32], fallback_slot: u32) -> (u32, u64, bool) {
    if hashes.is_empty() {
        let id = 0x5041_0000u32.wrapping_add(fallback_slot);
        return (id, id as u64, false);
    }
    let ctx_key = hash_path_u64(hashes);
    if hashes[0] == HASH_UI_HOMESCREEN_APP {
        if hashes.len() >= 3 && hashes[2] != 0 {
            (hashes[2], ctx_key, false)
        } else {
            // Generic home-list path without a distinct item segment: fold `fallback_slot`
            // into both ID and context key so distinct tiles are never falsely deduplicated.
            let app_id = 0x5041_0000u32.wrapping_add(fallback_slot);
            let slot_ctx = ctx_key ^ ((fallback_slot as u64).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            (app_id, slot_ctx, false)
        }
    } else {
        let app_id = if hashes[0] != 0 {
            hashes[0]
        } else {
            (ctx_key as u32).max(1)
        };
        (app_id, ctx_key, true)
    }
}

/// Human-friendly names for known stock GTA VI apps and popular community mod apps.
pub fn known_app_name(app_id: u32) -> Option<&'static str> {
    const KNOWN: &[(u32, &str)] = &[
        (joaat(b"contacts"), "Contacts"),
        (joaat(b"Contacts"), "Contacts"),
        (joaat(b"messages"), "Messages"),
        (joaat(b"Messages"), "Messages"),
        (joaat(b"whatup"), "WhatUp!"),
        (joaat(b"WhatUp"), "WhatUp!"),
        (joaat(b"camera"), "Camera"),
        (joaat(b"Camera"), "Camera"),
        (joaat(b"snapmatic"), "Snapmatic"),
        (joaat(b"settings"), "Settings"),
        (joaat(b"Settings"), "Settings"),
        (joaat(b"browser"), "Browser"),
        (joaat(b"Browser"), "Browser"),
        (joaat(b"internet"), "Internet"),
        (joaat(b"weather"), "Weather"),
        (joaat(b"Weather"), "Weather"),
        (joaat(b"calendar"), "Calendar"),
        (joaat(b"music"), "Music"),
        (joaat(b"bank"), "Bank"),
        (joaat(b"email"), "Email"),
        (joaat(b"gallery"), "Gallery"),
        (joaat(b"map"), "Map"),
        (joaat(b"notes"), "Notes"),
        (joaat(b"quickjoin"), "Quick Join"),
        (joaat(b"joblist"), "Job List"),
        // Popular community phone-app mods
        (joaat(b"customradio"), "Custom Radio"),
        (joaat(b"CustomRadioPhoneRoot"), "Custom Radio"),
        (0x8E8B_4A97, "Fappages"),
        (0x14B8_E63B, "Fappages"),
        (joaat(b"pester"), "Pester"),
        (joaat(b"PesterRoot"), "Pester"),
        (joaat(b"pandamart"), "Panda Mart"),
        (joaat(b"PandaMart"), "Panda Mart"),
        (joaat(b"PandaMartRoot"), "Panda Mart"),
        (joaat(b"panda_mart"), "Panda Mart"),
        (joaat(b"vicehustle"), "Vice Hustle"),
        (joaat(b"ViceHustle"), "Vice Hustle"),
        (joaat(b"ViceHustleRoot"), "Vice Hustle"),
        (joaat(b"vice_hustle"), "Vice Hustle"),
        (joaat(b"trap"), "Trap App"),
        (joaat(b"Trap"), "Trap App"),
        (joaat(b"TrapApp"), "Trap App"),
        (joaat(b"TrapAppRoot"), "Trap App"),
        (joaat(b"trap_app"), "Trap App"),
    ];

    for &(hash, name) in KNOWN {
        if hash == app_id {
            return Some(name);
        }
    }
    None
}

/// Formats an app ID into a readable menu label.
pub fn format_app_name(app_id: u32) -> String {
    if let Some(name) = known_app_name(app_id) {
        name.to_string()
    } else {
        format!("App {app_id:#010X}")
    }
}

/// Formats a crisp HUD/menu page indicator such as `"Phone Page 1/3  [1] 2 3  (LB/RB or Q/E)"`.
pub fn format_page_indicator(active_page: usize, page_count: usize, include_hint: bool) -> String {
    let total = page_count.max(1);
    let cur = active_page.min(total - 1);
    let mut dots = String::new();
    for p in 0..total {
        if p > 0 {
            dots.push(' ');
        }
        if p == cur {
            dots.push_str(&format!("[{}]", p + 1));
        } else {
            dots.push_str(&format!("{}", p + 1));
        }
    }
    if include_hint {
        format!("Phone Page {}/{}  {}  (LB/RB or Q/E)", cur + 1, total, dots)
    } else {
        format!("Phone Page {}/{}  {}", cur + 1, total, dots)
    }
}

/// Mapping from a visual 0-based slot on the currently displayed phone page back to the
/// tile's original index in `UiHomeScreenApp._homeScreenDynamicAppList`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveSlotMapping {
    pub app_id: u32,
    pub requested_slot: u32,
    pub is_custom: bool,
}

/// Returns `true` if `event_hash` is a home-screen tile event whose `int_param` carries
/// the 0-based tile slot index (`EVENT_FOCUS`, `EVENT_FOCUS_LOST`, `EVENT_SELECT`, `EVENT_LAUNCH`).
#[inline]
pub const fn is_home_tile_event(event_hash: u32) -> bool {
    matches!(
        event_hash,
        EV_TYPE_ITEM_FOCUSED
            | EV_TYPE_ITEM_FOCUS_LOST
            | EV_TYPE_ITEM_SELECTED
            | EV_TYPE_APP_LAUNCHED
    )
}

/// Remaps a visual 0-based tile index (`int_param`) on the active phone page back to the
/// tile's true original index (`requested_slot`) in `_homeScreenDynamicAppList`.
///
/// Why this is critical: when Page 2 (or a reordered Page 1) replays e.g. Panda Mart
/// (original VM slot 9) at visual slot 0, RAGE9's UI emits `EVENT_FOCUS`/`EVENT_SELECT`/
/// `EVENT_LAUNCH` with `int_param = 0`. Without remapping `0 -> 9`, GTA VI's native
/// `app_home_screen` script looks up `_homeScreenDynamicAppList[0]` (Phone Settings!)
/// while VISE launches Panda Mart by `hash_param`, causing Settings to immediately
/// conflict with and close Panda Mart.
///
/// Returns `Some(real_slot)` if `int_param` should be rewritten, or `None` if it already
/// matches or does not refer to an active-page slot.
pub fn remap_event_slot(
    visual_slot: i32,
    hash_param: u32,
    active_slots: &[ActiveSlotMapping],
) -> Option<i32> {
    // Only remap when `visual_slot` is a genuine 0-based index into the currently displayed page.
    // Never overwrite sentinel values (`-1`) or out-of-range parameters.
    if active_slots.is_empty() || visual_slot < 0 || (visual_slot as usize) >= active_slots.len() {
        return None;
    }

    // 1. Prefer exact `app_id == hash_param` match when `hash_param` is present and unique.
    if hash_param != 0 {
        let mut matched: Option<u32> = None;
        let mut unique = true;
        for entry in active_slots {
            if entry.app_id == hash_param {
                if matched.is_some() {
                    unique = false;
                    break;
                }
                matched = Some(entry.requested_slot);
            }
        }
        if unique {
            if let Some(real_slot) = matched {
                let real = real_slot as i32;
                return (real != visual_slot).then_some(real);
            }
        }
    }

    // 2. Fall back to visual container index (`0..active_slots.len()`).
    let entry = active_slots[visual_slot as usize];
    let real = entry.requested_slot as i32;
    (real != visual_slot).then_some(real)
}

/// Pending launch remapping saved when `EVENT_SELECT` closes `on_home_screen`.
///
/// Why this exists: custom VISE apps (such as Panda Mart and Trap App) open directly on
/// `EVENT_SELECT` (`0xB841_988C`) without ever emitting `EVENT_LAUNCH` (`0xE15D_E0A1`).
/// Therefore `EVENT_SELECT` MUST immediately set `on_home_screen = false` so `SwipePoller`
/// does not trigger `trigger_home_refresh()` over the opened custom app and `PushEvent` does
/// not remap the custom app's own internal list items. Meanwhile, stock apps emit
/// `EVENT_LAUNCH` right after `EVENT_SELECT`, so we preserve the pending `(visual_slot,
/// real_slot, hash_param)` for one `EVENT_LAUNCH` handoff.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PendingLaunch {
    pub active: bool,
    pub visual_slot: i32,
    pub real_slot: i32,
    pub hash_param: u32,
}

impl PendingLaunch {
    pub const fn empty() -> Self {
        Self {
            active: false,
            visual_slot: -1,
            real_slot: -1,
            hash_param: 0,
        }
    }

    /// Consumes a matching pending launch for `EVENT_LAUNCH`, returning `Some(real_slot)`
    /// if `int_param` should be rewritten.
    pub fn consume_for_launch(&mut self, visual_slot: i32, hash_param: u32) -> Option<i32> {
        if !self.active {
            return None;
        }
        let matches = (visual_slot >= 0 && visual_slot == self.visual_slot)
            || (hash_param != 0 && hash_param == self.hash_param);
        self.active = false;
        if matches && self.real_slot >= 0 && self.real_slot != visual_slot {
            Some(self.real_slot)
        } else {
            None
        }
    }
}

/// Outcome of processing one cellphone `PushEvent` through [`resolve_push_event`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PushEventOutcome {
    /// Updated `on_home_screen` state after this event.
    pub on_home_screen: bool,
    /// If `Some(real_slot)`, rewrite `UiScriptEvent.int_param` in-place to `real_slot`
    /// for the `orig_fn` call and restore immediately afterward.
    pub remap_int_param: Option<i32>,
    /// Whether `FOCUSED_APP_ID` / `FOCUSED_SLOT` should be updated from this event.
    pub update_focus: bool,
    /// Whether `hash_param` should be recorded as a known home-screen app hash.
    pub record_home_hash: bool,
}

/// Pure, unit-tested state transition for `UIScriptEventMgr::PushEvent` on cellphone channels.
pub fn resolve_push_event(
    event_hash: u32,
    int_param: i32,
    hash_param: u32,
    mut on_home_screen: bool,
    is_known_home_hash: bool,
    active_slots: &[ActiveSlotMapping],
    pending_launch: &mut PendingLaunch,
) -> PushEventOutcome {
    let mut update_focus = false;
    let mut record_home_hash = false;
    let mut remap_int_param = None;

    if event_hash == EV_TYPE_ITEM_FOCUSED {
        if on_home_screen {
            record_home_hash = true;
            update_focus = true;
            pending_launch.active = false;
        } else if is_known_home_hash {
            on_home_screen = true;
            update_focus = true;
            pending_launch.active = false;
        }
    }

    if on_home_screen && is_home_tile_event(event_hash) {
        remap_int_param = remap_event_slot(int_param, hash_param, active_slots);
    } else if event_hash == EV_TYPE_APP_LAUNCHED {
        // Stock app `EVENT_LAUNCH` arriving right after `EVENT_SELECT` cleared `on_home_screen`.
        remap_int_param = pending_launch.consume_for_launch(int_param, hash_param);
    }

    if event_hash == EV_TYPE_ITEM_SELECTED && on_home_screen {
        // Immediately leave home-screen mode on `EVENT_SELECT` so custom VISE apps (Panda Mart,
        // Trap App) that open on `EVENT_SELECT` without firing `EVENT_LAUNCH` are never
        // overwritten by `SwipePoller` refreshes or have their own UI events remapped.
        if let Some(real_slot) = remap_int_param {
            *pending_launch = PendingLaunch {
                active: true,
                visual_slot: int_param,
                real_slot,
                hash_param,
            };
        } else {
            pending_launch.active = false;
        }
        on_home_screen = false;
    } else if event_hash == EV_TYPE_APP_LAUNCHED || event_hash == EV_TYPE_PHONE_EXITED {
        pending_launch.active = false;
        on_home_screen = false;
    }

    PushEventOutcome {
        on_home_screen,
        remap_int_param,
        update_focus,
        record_home_hash,
    }
}

/// Minimum interval (ms) between consecutive page switches.
pub const PAGE_SWITCH_DEBOUNCE_MS: u64 = 220;

/// Combined physical controller, keyboard, and game-control inputs sampled on one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwipeInputs {
    /// Held state for previous-page triggers (LB/L1, Q, `[`, PageUp, or `INPUT_FRONTEND_LB`).
    pub prev_down: bool,
    /// Latch/tap signal from `GetAsyncKeyState` low bit for previous-page keys (never misses fast taps).
    pub prev_tapped: bool,
    /// Held state for next-page triggers (RB/R1, E, `]`, PageDown, or `INPUT_FRONTEND_RB`).
    pub next_down: bool,
    /// Latch/tap signal from `GetAsyncKeyState` low bit for next-page keys.
    pub next_tapped: bool,
    /// Held state for directional Left (D-pad/Stick Left, Left Arrow, or `INPUT_CELLPHONE_LEFT`).
    pub left_down: bool,
    /// Latch/tap signal for Left Arrow.
    pub left_tapped: bool,
    /// Held state for directional Right (D-pad/Stick Right, Right Arrow, or `INPUT_CELLPHONE_RIGHT`).
    pub right_down: bool,
    /// Latch/tap signal for Right Arrow.
    pub right_tapped: bool,
    /// Held state for phone cancel/close (B/Circle, Esc, Backspace, or `INPUT_CELLPHONE_CANCEL`).
    pub cancel_down: bool,
}

/// Home-screen context passed to [`SwipeDetector::poll`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwipeContext {
    pub now_ms: u64,
    pub menu_blocking: bool,
    pub on_home_screen: bool,
    pub swipe_enabled: bool,
    pub page_count: usize,
    pub active_page_len: usize,
    pub first_app: u32,
    pub last_app: u32,
    pub focused_app: u32,
    pub focused_slot: i32,
}

/// Outcome of one [`SwipeDetector::poll`] tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeDecision {
    None,
    /// Player pressed cancel while on the home screen -> close home-screen tracking.
    CancelHome,
    /// Switch active page by `delta` (`-1` or `+1`).
    SwitchPage(isize),
}

/// Stateful rising-edge + tap-latch detector for multi-page phone switching.
#[derive(Clone, Copy, Debug, Default)]
pub struct SwipeDetector {
    prev_prev: bool,
    prev_next: bool,
    prev_left: bool,
    prev_right: bool,
    prev_cancel: bool,
    last_switch_ms: u64,
}

impl SwipeDetector {
    pub const fn new() -> Self {
        Self {
            prev_prev: false,
            prev_next: false,
            prev_left: false,
            prev_right: false,
            prev_cancel: false,
            last_switch_ms: 0,
        }
    }

    pub const fn last_switch_ms(&self) -> u64 {
        self.last_switch_ms
    }

    /// Evaluates one input tick and returns whether to switch pages or clear home-screen state.
    pub fn poll(&mut self, input: SwipeInputs, ctx: SwipeContext) -> SwipeDecision {
        let prev_edge = (input.prev_down && !self.prev_prev) || (input.prev_tapped && !self.prev_prev);
        let next_edge = (input.next_down && !self.prev_next) || (input.next_tapped && !self.prev_next);
        let left_edge = (input.left_down && !self.prev_left) || (input.left_tapped && !self.prev_left);
        let right_edge = (input.right_down && !self.prev_right) || (input.right_tapped && !self.prev_right);
        let cancel_edge = input.cancel_down && !self.prev_cancel;

        self.prev_prev = input.prev_down;
        self.prev_next = input.next_down;
        self.prev_left = input.left_down;
        self.prev_right = input.right_down;
        self.prev_cancel = input.cancel_down;

        if ctx.menu_blocking || !ctx.on_home_screen {
            return SwipeDecision::None;
        }

        if cancel_edge {
            return SwipeDecision::CancelHome;
        }

        if !ctx.swipe_enabled || ctx.page_count <= 1 {
            return SwipeDecision::None;
        }

        if ctx.now_ms.saturating_sub(self.last_switch_ms) < PAGE_SWITCH_DEBOUNCE_MS {
            return SwipeDecision::None;
        }

        let at_first = ctx.focused_slot == 0
            || (ctx.focused_app != 0 && ctx.focused_app == ctx.first_app);
        let at_last = (ctx.active_page_len > 0
            && ctx.focused_slot >= 0
            && (ctx.focused_slot as usize) + 1 == ctx.active_page_len)
            || (ctx.focused_app != 0 && ctx.focused_app == ctx.last_app);

        let delta = if prev_edge && !next_edge {
            -1
        } else if next_edge && !prev_edge {
            1
        } else if left_edge && !right_edge && at_first {
            -1
        } else if right_edge && !left_edge && at_last {
            1
        } else {
            0
        };

        if delta != 0 {
            self.last_switch_ms = ctx.now_ms;
            SwipeDecision::SwitchPage(delta)
        } else {
            SwipeDecision::None
        }
    }
}

/// Computes the next active page when stepping by `delta` (`-1` or `+1`).
/// Returns `None` if there is only one page or stepping hits a non-wrapping boundary.
pub fn step_page(current: usize, page_count: usize, delta: isize, wrap: bool) -> Option<usize> {
    if page_count <= 1 || delta == 0 {
        return None;
    }
    let cur = current.min(page_count - 1);
    let next = if delta > 0 {
        let step = delta as usize;
        if wrap {
            (cur + step) % page_count
        } else {
            (cur + step).min(page_count - 1)
        }
    } else {
        let step = delta.unsigned_abs();
        if wrap {
            (cur + page_count - (step % page_count)) % page_count
        } else {
            cur.saturating_sub(step)
        }
    };
    (next != cur).then_some(next)
}

/// One incoming home-screen tile observed during `OnFullRefresh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IncomingTile {
    pub app_id: u32,
    pub data_context_key: u64,
    pub requested_slot: u32,
    pub is_custom: bool,
}

/// One deduplicated app reported to the in-game Mod Menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredApp {
    pub app_id: u32,
    pub data_context_key: u64,
    /// Resolved 0-based page index, or `u32::MAX` when hidden.
    pub page: u32,
    /// Resolved 0-based slot within its page, or `u32::MAX` when hidden.
    pub slot: u32,
    /// Resolved 0-based global slot across all visible apps, or `u32::MAX` when hidden.
    pub global_slot: u32,
    pub requested_slot: u32,
    pub visible: bool,
    pub is_custom: bool,
    /// `true` if this tile requested an already-occupied slot and was auto-relocated.
    pub relocated: bool,
    pub label: String,
}

/// Persistent organizer configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutConfig {
    /// Automatically relocate colliding / newly added mod apps into free slots.
    pub auto_relocate: bool,
    /// Saved custom order of `app_id`s (first = slot 0).
    pub custom_order: Vec<u32>,
    /// Saved hidden `app_id`s.
    pub hidden_apps: Vec<u32>,
    /// Maximum auto-placed apps per home screen page (`0` = single-page / unlimited).
    pub apps_per_page: usize,
    /// Explicit per-app page assignments `(app_id, 0-based page)`.
    pub page_assignments: Vec<(u32, u32)>,
    /// Wrap around when switching past the first or last phone page.
    pub page_wrap: bool,
    /// Enable in-game LB/RB, Q/E, and left/right edge-swipe page switching while on the phone home screen.
    pub swipe_switch: bool,
}

impl LayoutConfig {
    /// Const constructor for static runtime state initialization.
    pub const fn default_const() -> Self {
        Self {
            auto_relocate: true,
            custom_order: Vec::new(),
            hidden_apps: Vec::new(),
            apps_per_page: DEFAULT_APPS_PER_PAGE,
            page_assignments: Vec::new(),
            page_wrap: true,
            swipe_switch: true,
        }
    }

    /// Returns the explicit 0-based page assignment for `app_id`, if any.
    pub fn assigned_page(&self, app_id: u32) -> Option<u32> {
        self.page_assignments
            .iter()
            .find(|&&(id, _)| id == app_id)
            .map(|&(_, p)| p)
    }

    /// Sanitizes `apps_per_page` into `0..=MAX_APPS_PER_PAGE`.
    pub fn sanitize_apps_per_page(n: usize) -> usize {
        if n == 0 {
            0
        } else {
            n.clamp(1, MAX_APPS_PER_PAGE)
        }
    }
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self::default_const()
    }
}

/// Resolved home-screen replay plan and menu snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutResolution {
    /// Indices into the original `incoming` slice for the ACTIVE page only, in the
    /// exact order to replay `CreateAndInsertUIItem` with sequential slots `0, 1, 2, ...`.
    pub replay_indices: Vec<usize>,
    /// Target `_homeScreenDynamicAppList` slot for each entry in `replay_indices`.
    /// Non-relocated tiles keep their unique `requested_slot`; relocated tiles use their
    /// unique `global_slot` so a colliding mod app NEVER remaps back onto the stock app
    /// (e.g. `Settings`) whose slot it originally collided with.
    pub replay_target_slots: Vec<u32>,
    /// Clamped 0-based active page index (`0..page_count`).
    pub active_page: usize,
    /// Total number of non-empty pages (`>= 1` whenever there is at least one visible app).
    pub page_count: usize,
    /// Number of visible apps on each page (`page_counts.len() == page_count` when non-empty).
    pub page_counts: Vec<usize>,
    /// Deduplicated apps across ALL pages (ordered by page & slot, then hidden apps).
    pub discovered: Vec<DiscoveredApp>,
    /// Number of duplicate `(app_id, data_context_key)` calls dropped.
    pub dedup_dropped: usize,
    /// Number of tiles that collided on `requested_slot` and were auto-relocated.
    pub relocated_count: usize,
}

/// Returns `true` when `vise_core.dll` (`phone_grid_v1`) is active and the user has no
/// explicit organizer overrides (`custom_order`, `hidden_apps`, `page_assignments`).
///
/// In this state, `phone-app-organizer` yields `OnFullRefresh`, `CreateAndInsertUIItem`,
/// and `PushEvent` as a zero-overhead pass-through so VISE's native 4x4 multi-page grid
/// (`phone_grid_v1` / `phone flow hook`) renders all VISE apps (`PandaMart`, `PandaKea`,
/// `TRAP`, `911`) and opens their UI views with zero interference — even if an older beta
/// saved `apps_per_page = 9` in settings.
#[inline]
pub fn should_defer_to_vise(vise_active: bool, cfg: &LayoutConfig) -> bool {
    vise_active
        && cfg.custom_order.is_empty()
        && cfg.hidden_apps.is_empty()
        && cfg.page_assignments.is_empty()
}

/// Computes the effective `apps_per_page` taking `vise_core.dll` into account.
/// When VISE's `phone_grid_v1` is active, organizer-side pagination is disabled (`0`)
/// unless the user explicitly configured per-app `page_assignments`, so VISE's own
/// 4x4 Page 2 (`PandaKea`, `TRAP`, etc.) is never sliced or made unreachable.
#[inline]
pub fn effective_apps_per_page(vise_active: bool, cfg: &LayoutConfig) -> usize {
    if vise_active && cfg.page_assignments.is_empty() {
        0
    } else {
        LayoutConfig::sanitize_apps_per_page(cfg.apps_per_page)
    }
}

/// Resolves the home screen layout for Page 0 (convenience wrapper).
pub fn resolve_layout(incoming: &[IncomingTile], cfg: &LayoutConfig) -> LayoutResolution {
    resolve_layout_for_page_with_vise(incoming, cfg, 0, false)
}

/// Resolves the home screen layout for `requested_page` (non-VISE default wrapper).
pub fn resolve_layout_for_page(
    incoming: &[IncomingTile],
    cfg: &LayoutConfig,
    requested_page: usize,
) -> LayoutResolution {
    resolve_layout_for_page_with_vise(incoming, cfg, requested_page, false)
}

/// Deduplicates incoming home-screen tiles, applies saved custom order and hidden
/// filters, automatically relocates colliding/new mod apps into free slots, partitions
/// visible apps into pages (deferring to VISE `phone_grid_v1` when `vise_active`),
/// and returns the exact replay order for `requested_page`.
pub fn resolve_layout_for_page_with_vise(
    incoming: &[IncomingTile],
    cfg: &LayoutConfig,
    requested_page: usize,
    vise_active: bool,
) -> LayoutResolution {
    if incoming.is_empty() {
        return LayoutResolution::default();
    }

    // 1. Deduplicate by `(app_id, data_context_key)` preserving first arrival.
    let mut unique_indices: Vec<usize> = Vec::with_capacity(incoming.len());
    let mut seen_keys: Vec<(u32, u64)> = Vec::with_capacity(incoming.len());
    let mut dedup_dropped = 0usize;

    for (idx, tile) in incoming.iter().enumerate() {
        let key = (tile.app_id, tile.data_context_key);
        if seen_keys.contains(&key) {
            dedup_dropped += 1;
            continue;
        }
        seen_keys.push(key);
        unique_indices.push(idx);
    }

    // 2. Split into visible vs hidden (with safety guard: never hide every single app).
    let mut visible_indices: Vec<usize> = Vec::with_capacity(unique_indices.len());
    let mut hidden_indices: Vec<usize> = Vec::new();

    for &idx in &unique_indices {
        let app_id = incoming[idx].app_id;
        if cfg.hidden_apps.contains(&app_id) {
            hidden_indices.push(idx);
        } else {
            visible_indices.push(idx);
        }
    }

    if visible_indices.is_empty() && !hidden_indices.is_empty() {
        // Safety guard: keep the first app visible so the phone home grid is never empty.
        let rescued = hidden_indices.remove(0);
        visible_indices.push(rescued);
    }

    // 3. Resolve global visible tile order & auto-relocate colliding slots.
    let vis_len = visible_indices.len();
    let mut ordered_visible: Vec<(usize, bool)> = Vec::with_capacity(vis_len); // (incoming_idx, relocated)
    let mut relocated_count = 0usize;

    if !cfg.custom_order.is_empty() {
        let mut placed = vec![false; vis_len];

        // 3a. Place visible apps that appear in `custom_order`, in saved order.
        for &saved_id in &cfg.custom_order {
            for (pos, &inc_idx) in visible_indices.iter().enumerate() {
                if !placed[pos] && incoming[inc_idx].app_id == saved_id {
                    placed[pos] = true;
                    ordered_visible.push((inc_idx, false));
                }
            }
        }

        // 3b. Place newly discovered / unranked apps into the next free slots.
        let occupied_before_new = ordered_visible.len();
        let mut seen_new_req_slots: Vec<u32> = Vec::new();
        for (pos, &inc_idx) in visible_indices.iter().enumerate() {
            if placed[pos] {
                continue;
            }
            let req = incoming[inc_idx].requested_slot;
            let collided =
                (req as usize) < occupied_before_new || seen_new_req_slots.contains(&req);
            seen_new_req_slots.push(req);
            let relocated = cfg.auto_relocate && collided;
            if relocated {
                relocated_count += 1;
            }
            ordered_visible.push((inc_idx, relocated));
        }
    } else if cfg.auto_relocate {
        // Honor non-colliding `requested_slot`s within `0..vis_len`, and relocate collisions.
        let mut slots: Vec<Option<(usize, bool)>> = vec![None; vis_len];
        let mut overflow: Vec<(usize, bool)> = Vec::new();

        for &inc_idx in &visible_indices {
            let req = incoming[inc_idx].requested_slot as usize;
            if req < vis_len && slots[req].is_none() {
                slots[req] = Some((inc_idx, false));
            } else {
                let collided = req < vis_len && slots[req].is_some();
                if collided {
                    relocated_count += 1;
                }
                overflow.push((inc_idx, collided));
            }
        }

        let mut ov_iter = overflow.into_iter();
        for slot in &mut slots {
            if slot.is_none() {
                if let Some(item) = ov_iter.next() {
                    *slot = Some(item);
                }
            }
        }

        for entry in slots.into_iter().flatten() {
            ordered_visible.push(entry);
        }
    } else {
        for &inc_idx in &visible_indices {
            ordered_visible.push((inc_idx, false));
        }
    }

    // 4. Partition visible apps into pages.
    let apps_per_page = effective_apps_per_page(vise_active, cfg);
    let mut buckets: Vec<Vec<(usize, bool, usize)>> = Vec::new();

    if apps_per_page == 0 && cfg.page_assignments.is_empty() {
        // Single-page mode: all visible apps on Page 0.
        let mut page0 = Vec::with_capacity(ordered_visible.len());
        for (global_slot, (inc_idx, relocated)) in ordered_visible.into_iter().enumerate() {
            page0.push((inc_idx, relocated, global_slot));
        }
        if !page0.is_empty() {
            buckets.push(page0);
        }
    } else {
        let effective_cap = if apps_per_page == 0 {
            usize::MAX
        } else {
            apps_per_page
        };

        // Pre-count explicitly assigned apps per page so auto-placed apps respect each page's capacity.
        let mut page_load = [0usize; MAX_PAGES];
        for &(inc_idx, _) in &ordered_visible {
            if let Some(p) = cfg.assigned_page(incoming[inc_idx].app_id) {
                let p_idx = (p as usize).min(MAX_PAGES - 1);
                page_load[p_idx] += 1;
            }
        }

        let mut raw_buckets: Vec<Vec<(usize, bool, usize)>> = vec![Vec::new(); MAX_PAGES];
        for (global_slot, (inc_idx, relocated)) in ordered_visible.into_iter().enumerate() {
            let app_id = incoming[inc_idx].app_id;
            let target_page = if let Some(p) = cfg.assigned_page(app_id) {
                (p as usize).min(MAX_PAGES - 1)
            } else {
                let mut chosen = MAX_PAGES - 1;
                for (p_idx, load) in page_load.iter_mut().enumerate() {
                    if *load < effective_cap {
                        *load += 1;
                        chosen = p_idx;
                        break;
                    }
                }
                chosen
            };
            raw_buckets[target_page].push((inc_idx, relocated, global_slot));
        }

        // Compact away empty pages so the player never lands on a blank phone screen.
        for b in raw_buckets {
            if !b.is_empty() {
                buckets.push(b);
            }
        }
    }

    let page_count = buckets.len().max(1);
    let active_page = requested_page.min(page_count - 1);
    let page_counts: Vec<usize> = buckets.iter().map(|b| b.len()).collect();

    // 5. Build active-page replay indices, unique target slots, & full discovered snapshot.
    let replay_indices: Vec<usize> = buckets
        .get(active_page)
        .map(|b| b.iter().map(|&(inc_idx, _, _)| inc_idx).collect())
        .unwrap_or_default();

    let replay_target_slots: Vec<u32> = buckets
        .get(active_page)
        .map(|b| {
            b.iter()
                .map(|&(inc_idx, relocated, global_slot)| {
                    if relocated {
                        global_slot as u32
                    } else {
                        incoming[inc_idx].requested_slot
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let total_visible: usize = buckets.iter().map(|b| b.len()).sum();
    let mut discovered = Vec::with_capacity(total_visible + hidden_indices.len());

    for (page_idx, bucket) in buckets.iter().enumerate() {
        for (slot_in_page, &(inc_idx, relocated, global_slot)) in bucket.iter().enumerate() {
            let tile = incoming[inc_idx];
            discovered.push(DiscoveredApp {
                app_id: tile.app_id,
                data_context_key: tile.data_context_key,
                page: page_idx as u32,
                slot: slot_in_page as u32,
                global_slot: global_slot as u32,
                requested_slot: tile.requested_slot,
                visible: true,
                is_custom: tile.is_custom,
                relocated,
                label: format_app_name(tile.app_id),
            });
        }
    }

    for inc_idx in hidden_indices {
        let tile = incoming[inc_idx];
        discovered.push(DiscoveredApp {
            app_id: tile.app_id,
            data_context_key: tile.data_context_key,
            page: u32::MAX,
            slot: u32::MAX,
            global_slot: u32::MAX,
            requested_slot: tile.requested_slot,
            visible: false,
            is_custom: tile.is_custom,
            relocated: false,
            label: format_app_name(tile.app_id),
        });
    }

    LayoutResolution {
        replay_indices,
        replay_target_slots,
        active_page,
        page_count,
        page_counts,
        discovered,
        dedup_dropped,
        relocated_count,
    }
}

impl LayoutConfig {
    /// Materializes the current discovered app order into `custom_order`
    /// if `custom_order` does not yet contain all discovered apps.
    pub fn sync_order_from_discovered(&mut self, discovered: &[DiscoveredApp]) {
        for app in discovered {
            if !self.custom_order.contains(&app.app_id) {
                self.custom_order.push(app.app_id);
            }
        }
    }

    /// Moves `app_id` one slot earlier (swapping with its predecessor).
    /// Returns `true` if the order changed.
    pub fn move_up(&mut self, app_id: u32, discovered: &[DiscoveredApp]) -> bool {
        if app_id == 0 {
            return false;
        }
        self.sync_order_from_discovered(discovered);
        let Some(pos) = self.custom_order.iter().position(|&id| id == app_id) else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        self.custom_order.swap(pos - 1, pos);
        true
    }

    /// Moves `app_id` one slot later (swapping with its successor).
    /// Returns `true` if the order changed.
    pub fn move_down(&mut self, app_id: u32, discovered: &[DiscoveredApp]) -> bool {
        if app_id == 0 {
            return false;
        }
        self.sync_order_from_discovered(discovered);
        let Some(pos) = self.custom_order.iter().position(|&id| id == app_id) else {
            return false;
        };
        if pos + 1 >= self.custom_order.len() {
            return false;
        }
        self.custom_order.swap(pos, pos + 1);
        true
    }

    /// Moves `app_id` to slot 0 (top of the home grid / Page 1).
    /// Returns `true` if the order changed.
    pub fn move_to_top(&mut self, app_id: u32, discovered: &[DiscoveredApp]) -> bool {
        if app_id == 0 {
            return false;
        }
        self.sync_order_from_discovered(discovered);
        let Some(pos) = self.custom_order.iter().position(|&id| id == app_id) else {
            return false;
        };
        let mut changed = false;
        if pos > 0 {
            let id = self.custom_order.remove(pos);
            self.custom_order.insert(0, id);
            changed = true;
        }
        if self.assigned_page(app_id).is_some_and(|p| p != 0) {
            self.set_app_page(app_id, 0);
            changed = true;
        }
        changed
    }

    /// Explicitly assigns `app_id` to 0-based `page` (clamped to `0..MAX_PAGES`).
    pub fn set_app_page(&mut self, app_id: u32, page: u32) -> bool {
        if app_id == 0 {
            return false;
        }
        let clamped = page.min((MAX_PAGES - 1) as u32);
        if let Some(entry) = self.page_assignments.iter_mut().find(|(id, _)| *id == app_id) {
            if entry.1 == clamped {
                return false;
            }
            entry.1 = clamped;
            true
        } else {
            self.page_assignments.push((app_id, clamped));
            true
        }
    }

    /// Removes any explicit page assignment for `app_id` so it auto-flows by `apps_per_page`.
    pub fn clear_app_page(&mut self, app_id: u32) -> bool {
        if let Some(pos) = self.page_assignments.iter().position(|&(id, _)| id == app_id) {
            self.page_assignments.remove(pos);
            true
        } else {
            false
        }
    }

    /// Moves `app_id` to the next page (`current_page + 1`), creating a new page if needed
    /// (up to `MAX_PAGES`). Returns `Some(new_0based_page)` on success, or `None` if the app
    /// is already alone on the last page or at `MAX_PAGES - 1`.
    pub fn move_to_next_page(&mut self, app_id: u32, discovered: &[DiscoveredApp]) -> Option<u32> {
        if app_id == 0 {
            return None;
        }
        let current = discovered
            .iter()
            .find(|a| a.app_id == app_id && a.visible)
            .map(|a| a.page)?;
        let next = current.saturating_add(1);
        if (next as usize) >= MAX_PAGES {
            return None;
        }
        let max_page = discovered
            .iter()
            .filter(|a| a.visible)
            .map(|a| a.page)
            .max()
            .unwrap_or(0);
        let apps_on_current = discovered
            .iter()
            .filter(|a| a.visible && a.page == current)
            .count();
        // Don't create a pointless new page if this app is already the sole occupant of the last page.
        if current == max_page && apps_on_current <= 1 {
            return None;
        }
        self.set_app_page(app_id, next);
        Some(next)
    }

    /// Moves `app_id` to the previous page (`current_page - 1`).
    /// Returns `Some(new_0based_page)` on success, or `None` if already on Page 1.
    pub fn move_to_prev_page(&mut self, app_id: u32, discovered: &[DiscoveredApp]) -> Option<u32> {
        if app_id == 0 {
            return None;
        }
        let current = discovered
            .iter()
            .find(|a| a.app_id == app_id && a.visible)
            .map(|a| a.page)?;
        if current == 0 {
            return None;
        }
        let prev = current - 1;
        self.set_app_page(app_id, prev);
        Some(prev)
    }

    /// Toggles hidden state for `app_id`. Returns `true` if the app is now hidden.
    pub fn toggle_hidden(&mut self, app_id: u32) -> bool {
        if app_id == 0 {
            return false;
        }
        if let Some(pos) = self.hidden_apps.iter().position(|&id| id == app_id) {
            self.hidden_apps.remove(pos);
            false
        } else {
            self.hidden_apps.push(app_id);
            true
        }
    }

    /// Returns `true` if `app_id` is currently marked hidden.
    pub fn is_hidden(&self, app_id: u32) -> bool {
        self.hidden_apps.contains(&app_id)
    }

    /// Clears custom slot order, hidden apps, and per-app page assignments, restoring stock layout.
    /// Preserves `auto_relocate`, `apps_per_page`, `page_wrap`, and `swipe_switch`.
    pub fn reset(&mut self) {
        self.custom_order.clear();
        self.hidden_apps.clear();
        self.page_assignments.clear();
    }
}

fn parse_app_token(t: &str) -> Option<u32> {
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    let parsed = if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else if t.bytes().all(|b| b.is_ascii_digit()) {
        t.parse::<u32>().ok()
    } else {
        let h = joaat(t.as_bytes());
        (h != 0).then_some(h)
    };
    parsed.filter(|&id| id != 0)
}

/// Encodes a slice of `u32` app IDs as a comma-separated hex string (e.g. `"0x5af9e133,0x8e8b4a97"`).
pub fn encode_hex_list(ids: &[u32]) -> String {
    let mut out = String::new();
    for (i, &id) in ids.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("{id:#010x}"));
    }
    out
}

/// Decodes a comma-separated list of `0x...` hex or decimal `u32` app IDs (or known names),
/// ignoring whitespace and malformed entries and deduplicating in order.
pub fn decode_hex_list(raw: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for token in raw.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        if let Some(id) = parse_app_token(token) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

/// Encodes explicit `(app_id, 0-based page)` assignments as `"0x5af9e133:2,0x8e8b4a97:3"`
/// (1-based page numbers for human readability in TOML and Launcher UI).
pub fn encode_page_assignments(entries: &[(u32, u32)]) -> String {
    let mut out = String::new();
    for (i, &(id, page0)) in entries.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let page1 = (page0 as usize).min(MAX_PAGES - 1) + 1;
        out.push_str(&format!("{id:#010x}:{page1}"));
    }
    out
}

/// Decodes `"<app_id_or_name>:<1-based page>"` pairs (also accepting `=` as separator),
/// ignoring malformed entries and keeping the last assignment if an app appears more than once.
pub fn decode_page_assignments(raw: &str) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for token in raw.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let t = token.trim();
        if t.is_empty() {
            continue;
        }
        let Some((lhs, rhs)) = t.split_once(':').or_else(|| t.split_once('=')) else {
            continue;
        };
        let Some(app_id) = parse_app_token(lhs) else {
            continue;
        };
        let Ok(page1) = rhs.trim().parse::<usize>() else {
            continue;
        };
        if page1 == 0 {
            continue;
        }
        let page0 = (page1 - 1).min(MAX_PAGES - 1) as u32;
        if let Some(existing) = out.iter_mut().find(|(id, _)| *id == app_id) {
            existing.1 = page0;
        } else {
            out.push((app_id, page0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(app_id: u32, ctx: u64, slot: u32, is_custom: bool) -> IncomingTile {
        IncomingTile {
            app_id,
            data_context_key: ctx,
            requested_slot: slot,
            is_custom,
        }
    }

    fn single_page_cfg() -> LayoutConfig {
        LayoutConfig {
            apps_per_page: 0,
            ..LayoutConfig::default()
        }
    }

    #[test]
    fn joaat_matches_verified_game_hashes() {
        assert_eq!(joaat(b"UiHomeScreenApp"), HASH_UI_HOMESCREEN_APP);
        assert_eq!(
            joaat(b"_homeScreenDynamicAppList"),
            HASH_HOMESCREEN_DYNAMIC_APP_LIST
        );
        assert_eq!(joaat(b"customradio"), joaat(b"customradio"));
    }

    #[test]
    fn deduplicates_by_app_id_and_data_context() {
        let incoming = [
            tile(0x1111, 100, 0, false),
            tile(0x2222, 200, 1, false),
            tile(0x1111, 100, 2, false), // exact duplicate -> dropped
            tile(0x1111, 101, 2, true),  // different data_context -> kept
        ];
        let cfg = LayoutConfig::default();
        let res = resolve_layout(&incoming, &cfg);
        assert_eq!(res.dedup_dropped, 1);
        assert_eq!(res.replay_indices, vec![0, 1, 3]);
        assert_eq!(res.discovered.len(), 3);
        assert_eq!(res.page_count, 1);
    }

    #[test]
    fn auto_relocates_colliding_panda_mart_and_vice_hustle_single_and_multipage() {
        let panda = joaat(b"PandaMartRoot");
        let vice = joaat(b"ViceHustleRoot");

        // 8 stock apps (slots 0..8), plus Panda Mart & Vice Hustle BOTH requesting slot 8!
        let mut incoming = Vec::new();
        for i in 0..8u32 {
            incoming.push(tile(0x1000 + i, 1000 + i as u64, i, false));
        }
        incoming.push(tile(panda, 0xAAAA, 8, true));
        incoming.push(tile(vice, 0xBBBB, 8, true)); // collides with Panda Mart on slot 8!

        // Explicit 9 apps per page: Page 1 gets 8 stock + Panda Mart, Page 2 gets Vice Hustle!
        let cfg = LayoutConfig {
            apps_per_page: 9,
            ..LayoutConfig::default()
        };
        assert!(cfg.auto_relocate);
        assert_eq!(cfg.apps_per_page, 9);

        let res_p0 = resolve_layout_for_page(&incoming, &cfg, 0);
        assert_eq!(res_p0.page_count, 2);
        assert_eq!(res_p0.page_counts, vec![9, 1]);
        assert_eq!(res_p0.replay_indices.len(), 9);
        assert_eq!(res_p0.relocated_count, 1);
        assert_eq!(res_p0.discovered[8].app_id, panda);
        assert_eq!(res_p0.discovered[8].page, 0);
        assert_eq!(res_p0.discovered[8].slot, 8);
        assert!(!res_p0.discovered[8].relocated);
        assert_eq!(res_p0.discovered[8].label, "Panda Mart");

        assert_eq!(res_p0.discovered[9].app_id, vice);
        assert_eq!(res_p0.discovered[9].page, 1);
        assert_eq!(res_p0.discovered[9].slot, 0);
        assert_eq!(res_p0.discovered[9].global_slot, 9);
        assert!(res_p0.discovered[9].relocated);
        assert_eq!(res_p0.discovered[9].label, "Vice Hustle");

        // Page 2 replays only Vice Hustle (incoming index 9).
        let res_p1 = resolve_layout_for_page(&incoming, &cfg, 1);
        assert_eq!(res_p1.active_page, 1);
        assert_eq!(res_p1.replay_indices, vec![9]);

        // Single-page mode (`apps_per_page = 0`) keeps all 10 on Page 1.
        let res_single = resolve_layout(&incoming, &single_page_cfg());
        assert_eq!(res_single.page_count, 1);
        assert_eq!(res_single.replay_indices.len(), 10);
    }

    #[test]
    fn auto_relocates_new_mod_app_when_saved_order_exists() {
        let stock_a = joaat(b"contacts");
        let stock_b = joaat(b"messages");
        let panda = joaat(b"PandaMartRoot");
        let vice = joaat(b"ViceHustleRoot");

        let incoming = [
            tile(stock_a, 1, 0, false),
            tile(stock_b, 2, 1, false),
            tile(panda, 3, 2, true),
            tile(vice, 4, 2, true), // collides with slot 2
        ];

        // Simulates a v0.1.0 saved config (no page_assignments, default apps_per_page).
        let cfg = LayoutConfig {
            auto_relocate: true,
            custom_order: vec![panda, stock_a, stock_b],
            hidden_apps: Vec::new(),
            ..LayoutConfig::default()
        };

        let res = resolve_layout(&incoming, &cfg);
        assert_eq!(res.replay_indices, vec![2, 0, 1, 3]);
        assert_eq!(res.relocated_count, 1);
        assert_eq!(res.discovered[0].app_id, panda);
        assert_eq!(res.discovered[3].app_id, vice);
        assert!(res.discovered[3].relocated);
    }

    #[test]
    fn multi_page_auto_pagination_across_three_pages() {
        // 15 apps with 6 per page -> Page 1 (6), Page 2 (6), Page 3 (3).
        let incoming: Vec<IncomingTile> = (0..15u32)
            .map(|i| tile(0x2000 + i, 2000 + i as u64, i, i >= 9))
            .collect();
        let cfg = LayoutConfig {
            apps_per_page: 6,
            ..LayoutConfig::default()
        };

        let p0 = resolve_layout_for_page(&incoming, &cfg, 0);
        assert_eq!(p0.page_count, 3);
        assert_eq!(p0.page_counts, vec![6, 6, 3]);
        assert_eq!(p0.active_page, 0);
        assert_eq!(p0.replay_indices, vec![0, 1, 2, 3, 4, 5]);

        let p1 = resolve_layout_for_page(&incoming, &cfg, 1);
        assert_eq!(p1.active_page, 1);
        assert_eq!(p1.replay_indices, vec![6, 7, 8, 9, 10, 11]);

        let p2 = resolve_layout_for_page(&incoming, &cfg, 2);
        assert_eq!(p2.active_page, 2);
        assert_eq!(p2.replay_indices, vec![12, 13, 14]);

        // Out-of-range page request clamps safely to last page.
        let p99 = resolve_layout_for_page(&incoming, &cfg, 99);
        assert_eq!(p99.active_page, 2);
        assert_eq!(p99.replay_indices, vec![12, 13, 14]);
    }

    #[test]
    fn intentional_page_spread_even_with_few_apps() {
        // Only 4 apps, well under 9 per page, but user puts 2 mod apps on Page 2!
        let incoming = [
            tile(0xA, 1, 0, false),
            tile(0xB, 2, 1, false),
            tile(0xC, 3, 2, true),
            tile(0xD, 4, 3, true),
        ];
        let mut cfg = LayoutConfig::default();
        let initial = resolve_layout(&incoming, &cfg);
        assert_eq!(initial.page_count, 1);

        // Move 0xC to next page (Page 2).
        assert_eq!(cfg.move_to_next_page(0xC, &initial.discovered), Some(1));
        let after_c = resolve_layout_for_page(&incoming, &cfg, 1);
        assert_eq!(after_c.page_count, 2);
        assert_eq!(after_c.page_counts, vec![3, 1]);
        assert_eq!(after_c.replay_indices, vec![2]); // 0xC alone on Page 2

        // Moving 0xC further when it's already alone on the last page is a no-op (no empty page).
        assert_eq!(cfg.move_to_next_page(0xC, &after_c.discovered), None);

        // Move 0xD to Page 2 as well.
        assert_eq!(cfg.move_to_next_page(0xD, &after_c.discovered), Some(1));
        let after_d = resolve_layout_for_page(&incoming, &cfg, 1);
        assert_eq!(after_d.page_count, 2);
        assert_eq!(after_d.page_counts, vec![2, 2]);
        assert_eq!(after_d.replay_indices, vec![2, 3]);

        // Now 0xD can move to Page 3 because Page 2 has 2 apps!
        assert_eq!(cfg.move_to_next_page(0xD, &after_d.discovered), Some(2));
        let after_p3 = resolve_layout_for_page(&incoming, &cfg, 2);
        assert_eq!(after_p3.page_count, 3);
        assert_eq!(after_p3.page_counts, vec![2, 1, 1]);
        assert_eq!(after_p3.replay_indices, vec![3]);

        // Move 0xD back to Page 2 -> Page 3 disappears cleanly.
        assert_eq!(cfg.move_to_prev_page(0xD, &after_p3.discovered), Some(1));
        let back_p2 = resolve_layout_for_page(&incoming, &cfg, 2);
        assert_eq!(back_p2.page_count, 2);
        assert_eq!(back_p2.active_page, 1); // clamped from 2 -> 1
        assert_eq!(back_p2.replay_indices, vec![2, 3]);
    }

    #[test]
    fn step_page_wrapping_and_clamping() {
        // Single page never steps.
        assert_eq!(step_page(0, 1, 1, true), None);
        assert_eq!(step_page(0, 1, -1, true), None);

        // Wrapping ON across 3 pages.
        assert_eq!(step_page(0, 3, 1, true), Some(1));
        assert_eq!(step_page(2, 3, 1, true), Some(0));
        assert_eq!(step_page(0, 3, -1, true), Some(2));
        assert_eq!(step_page(1, 3, -1, true), Some(0));

        // Wrapping OFF across 3 pages.
        assert_eq!(step_page(0, 3, -1, false), None);
        assert_eq!(step_page(2, 3, 1, false), None);
        assert_eq!(step_page(0, 3, 1, false), Some(1));
        assert_eq!(step_page(2, 3, -1, false), Some(1));
    }

    #[test]
    fn page_indicator_formatting() {
        assert_eq!(
            format_page_indicator(0, 3, false),
            "Phone Page 1/3  [1] 2 3"
        );
        assert_eq!(
            format_page_indicator(1, 3, true),
            "Phone Page 2/3  1 [2] 3  (LB/RB or Q/E)"
        );
    }

    #[test]
    fn move_up_down_to_top_and_boundaries() {
        let incoming = [
            tile(0xA, 1, 0, false),
            tile(0xB, 2, 1, false),
            tile(0xC, 3, 2, true),
        ];
        let mut cfg = LayoutConfig::default();
        let res = resolve_layout(&incoming, &cfg);

        // Moving first app up is a no-op.
        assert!(!cfg.move_up(0xA, &res.discovered));
        // Move 0xC up -> [0xA, 0xC, 0xB]
        assert!(cfg.move_up(0xC, &res.discovered));
        assert_eq!(cfg.custom_order, vec![0xA, 0xC, 0xB]);
        // Move 0xA down -> [0xC, 0xA, 0xB]
        assert!(cfg.move_down(0xA, &res.discovered));
        assert_eq!(cfg.custom_order, vec![0xC, 0xA, 0xB]);
        // Move 0xB to top -> [0xB, 0xC, 0xA]
        assert!(cfg.move_to_top(0xB, &res.discovered));
        assert_eq!(cfg.custom_order, vec![0xB, 0xC, 0xA]);
        // Moving last app down is a no-op.
        assert!(!cfg.move_down(0xA, &res.discovered));

        let res2 = resolve_layout(&incoming, &cfg);
        assert_eq!(res2.replay_indices, vec![1, 2, 0]);
    }

    #[test]
    fn hide_show_and_empty_grid_safety_guard() {
        let incoming = [
            tile(0x10, 1, 0, false),
            tile(0x20, 2, 1, false),
            tile(0x30, 3, 2, true),
        ];
        let mut cfg = LayoutConfig::default();

        // Hide 0x20.
        assert!(cfg.toggle_hidden(0x20));
        let res = resolve_layout(&incoming, &cfg);
        assert_eq!(res.replay_indices, vec![0, 2]);
        assert_eq!(res.discovered.len(), 3);
        assert!(res.discovered[0].visible);
        assert!(res.discovered[1].visible);
        assert!(!res.discovered[2].visible);
        assert_eq!(res.discovered[2].app_id, 0x20);
        assert_eq!(res.discovered[2].slot, u32::MAX);
        assert_eq!(res.discovered[2].page, u32::MAX);

        // Hide remaining apps -> safety guard keeps at least 1 visible.
        assert!(cfg.toggle_hidden(0x10));
        assert!(cfg.toggle_hidden(0x30));
        let res_all = resolve_layout(&incoming, &cfg);
        assert_eq!(res_all.replay_indices.len(), 1);

        // Un-hide 0x20.
        assert!(!cfg.toggle_hidden(0x20));
        let res_unhide = resolve_layout(&incoming, &cfg);
        assert_eq!(res_unhide.replay_indices, vec![1]);
    }

    #[test]
    fn persistence_round_trip_and_v010_backwards_compat() {
        let ids = vec![0x5AF9_E133, 0x8E8B_4A97, joaat(b"PandaMartRoot")];
        let encoded = encode_hex_list(&ids);
        let decoded = decode_hex_list(&encoded);
        assert_eq!(decoded, ids);

        // Also handles mixed whitespace, duplicates, and names.
        let messy = " 0x5af9e133 , 0x5AF9E133 ; contacts  , 42 ";
        let parsed = decode_hex_list(messy);
        assert_eq!(parsed, vec![0x5AF9_E133, joaat(b"contacts"), 42]);

        // Page assignment round-trip (1-based external format <-> 0-based internal).
        let pages = vec![(0x5AF9_E133, 1), (joaat(b"PandaMartRoot"), 2)];
        let enc_pages = encode_page_assignments(&pages);
        assert!(enc_pages.contains(":2"));
        assert!(enc_pages.contains(":3"));
        assert_eq!(decode_page_assignments(&enc_pages), pages);

        // Mixed names, `=` separator, duplicate override (last wins), invalid entries ignored.
        let messy_pages = "PandaMartRoot:2, contacts=3, PandaMartRoot:4, badtoken, zero:0";
        let dec_pages = decode_page_assignments(messy_pages);
        assert_eq!(
            dec_pages,
            vec![(joaat(b"PandaMartRoot"), 3), (joaat(b"contacts"), 2)]
        );

        // Backwards compatibility: empty page_assignments string (v0.1.0 config) decodes cleanly.
        assert!(decode_page_assignments("").is_empty());
    }

    #[test]
    fn reset_restores_stock_order_and_pages_keeps_preferences() {
        let mut cfg = LayoutConfig {
            auto_relocate: false,
            custom_order: vec![0x3, 0x1, 0x2],
            hidden_apps: vec![0x2],
            apps_per_page: 6,
            page_assignments: vec![(0x3, 1)],
            page_wrap: false,
            swipe_switch: false,
        };
        cfg.reset();
        assert!(cfg.custom_order.is_empty());
        assert!(cfg.hidden_apps.is_empty());
        assert!(cfg.page_assignments.is_empty());
        assert!(!cfg.auto_relocate);
        assert_eq!(cfg.apps_per_page, 6);
        assert!(!cfg.page_wrap);
        assert!(!cfg.swipe_switch);
    }

    #[test]
    fn generic_home_paths_are_not_falsely_deduplicated() {
        // Two distinct tiles whose PathDataContext only has [UiHomeScreenApp, _homeScreenDynamicAppList]
        // (no 3rd segment) must get distinct (app_id, data_context_key) so neither is dropped.
        let generic_path = [HASH_UI_HOMESCREEN_APP, HASH_HOMESCREEN_DYNAMIC_APP_LIST];
        let (id0, ctx0, custom0) = classify_path(&generic_path, 9);
        let (id1, ctx1, custom1) = classify_path(&generic_path, 10);
        assert!(!custom0 && !custom1);
        assert_ne!(id0, id1);
        assert_ne!(ctx0, ctx1);

        let incoming = [
            tile(id0, ctx0, 9, false),
            tile(id1, ctx1, 10, false),
        ];
        let res = resolve_layout(&incoming, &LayoutConfig::default());
        assert_eq!(res.dedup_dropped, 0);
        assert_eq!(res.replay_indices, vec![0, 1]);
    }

    #[test]
    fn trap_app_and_panda_mart_on_page_2_are_reachable_after_page_switch() {
        let panda = joaat(b"PandaMartRoot");
        let trap = joaat(b"TrapAppRoot");
        assert_eq!(format_app_name(panda), "Panda Mart");
        assert_eq!(format_app_name(trap), "Trap App");

        // 9 stock apps + Panda Mart + Trap App = 11 apps -> Page 1 (9), Page 2 (2).
        let mut incoming = Vec::new();
        for i in 0..9u32 {
            incoming.push(tile(0x3000 + i, 3000 + i as u64, i, false));
        }
        incoming.push(tile(panda, 0xCAFE_0001, 9, true));
        incoming.push(tile(trap, 0xCAFE_0002, 10, true));

        // Default 12 apps per page keeps 9 stock + Panda Mart + Trap App (11 total) right on Page 1.
        let default_cfg = LayoutConfig::default();
        assert_eq!(default_cfg.apps_per_page, 12);
        let default_p0 = resolve_layout_for_page(&incoming, &default_cfg, 0);
        assert_eq!(default_p0.page_count, 1);
        assert_eq!(default_p0.replay_indices.len(), 11);

        // With 9 apps per page, switching to Page 2 replays Panda Mart (idx 9) and Trap App (idx 10).
        let cfg = LayoutConfig {
            apps_per_page: 9,
            ..LayoutConfig::default()
        };
        let p0 = resolve_layout_for_page(&incoming, &cfg, 0);
        assert_eq!(p0.page_count, 2);
        assert_eq!(p0.page_counts, vec![9, 2]);
        assert_eq!(p0.replay_indices.len(), 9);

        // Switching to Page 2 replays Panda Mart (idx 9) and Trap App (idx 10).
        let next_page = step_page(p0.active_page, p0.page_count, 1, cfg.page_wrap).unwrap();
        assert_eq!(next_page, 1);
        let p1 = resolve_layout_for_page(&incoming, &cfg, next_page);
        assert_eq!(p1.active_page, 1);
        assert_eq!(p1.replay_indices, vec![9, 10]);
        assert_eq!(p1.discovered[9].app_id, panda);
        assert_eq!(p1.discovered[9].page, 1);
        assert_eq!(p1.discovered[9].slot, 0);
        assert_eq!(p1.discovered[10].app_id, trap);
        assert_eq!(p1.discovered[10].page, 1);
        assert_eq!(p1.discovered[10].slot, 1);
    }

    #[test]
    fn swipe_detector_handles_lb_rb_qe_fast_taps_and_debounce() {
        let mut det = SwipeDetector::new();
        let base_ctx = SwipeContext {
            now_ms: 1000,
            menu_blocking: false,
            on_home_screen: true,
            swipe_enabled: true,
            page_count: 2,
            active_page_len: 9,
            first_app: 0x1000,
            last_app: 0x1008,
            focused_app: 0x1004,
            focused_slot: 4,
        };

        // Press RB / E -> switches +1.
        assert_eq!(
            det.poll(
                SwipeInputs {
                    next_down: true,
                    ..Default::default()
                },
                base_ctx
            ),
            SwipeDecision::SwitchPage(1)
        );

        // Holding RB / E on next tick does NOT spam.
        assert_eq!(
            det.poll(
                SwipeInputs {
                    next_down: true,
                    ..Default::default()
                },
                SwipeContext {
                    now_ms: 1500,
                    ..base_ctx
                }
            ),
            SwipeDecision::None
        );

        // Release RB / E.
        assert_eq!(
            det.poll(
                SwipeInputs::default(),
                SwipeContext {
                    now_ms: 1550,
                    ..base_ctx
                }
            ),
            SwipeDecision::None
        );

        // Fast tap of Q between ticks (prev_down=false, prev_tapped=true) -> switches -1!
        assert_eq!(
            det.poll(
                SwipeInputs {
                    prev_tapped: true,
                    ..Default::default()
                },
                SwipeContext {
                    now_ms: 1600,
                    ..base_ctx
                }
            ),
            SwipeDecision::SwitchPage(-1)
        );

        // Debounce blocks another switch within 220ms.
        assert_eq!(
            det.poll(
                SwipeInputs {
                    next_tapped: true,
                    ..Default::default()
                },
                SwipeContext {
                    now_ms: 1700,
                    ..base_ctx
                }
            ),
            SwipeDecision::None
        );

        // Menu blocking suppresses switching.
        assert_eq!(
            det.poll(
                SwipeInputs {
                    next_down: true,
                    ..Default::default()
                },
                SwipeContext {
                    now_ms: 2500,
                    menu_blocking: true,
                    ..base_ctx
                }
            ),
            SwipeDecision::None
        );
    }

    #[test]
    fn swipe_detector_edge_swipe_by_slot_and_app_id_and_cancel() {
        let mut det = SwipeDetector::new();
        let mid_ctx = SwipeContext {
            now_ms: 1000,
            menu_blocking: false,
            on_home_screen: true,
            swipe_enabled: true,
            page_count: 2,
            active_page_len: 9,
            first_app: 0xA000,
            last_app: 0xA008,
            focused_app: 0x9999, // mismatched hash_param (different ID space from classify_path)
            focused_slot: 4,
        };

        // Middle tile: Right does NOT switch pages.
        assert_eq!(
            det.poll(
                SwipeInputs {
                    right_down: true,
                    ..Default::default()
                },
                mid_ctx
            ),
            SwipeDecision::None
        );
        det.poll(SwipeInputs::default(), SwipeContext { now_ms: 1050, ..mid_ctx });

        // Last tile by focused_slot (8 == active_page_len - 1), even when focused_app != last_app!
        assert_eq!(
            det.poll(
                SwipeInputs {
                    right_down: true,
                    ..Default::default()
                },
                SwipeContext {
                    now_ms: 1400,
                    focused_slot: 8,
                    ..mid_ctx
                }
            ),
            SwipeDecision::SwitchPage(1)
        );
        det.poll(SwipeInputs::default(), SwipeContext { now_ms: 1450, ..mid_ctx });

        // First tile by focused_slot (0): Left switches -1.
        assert_eq!(
            det.poll(
                SwipeInputs {
                    left_down: true,
                    ..Default::default()
                },
                SwipeContext {
                    now_ms: 1800,
                    focused_slot: 0,
                    ..mid_ctx
                }
            ),
            SwipeDecision::SwitchPage(-1)
        );

        // Cancel clears home-screen tracking.
        assert_eq!(
            det.poll(
                SwipeInputs {
                    cancel_down: true,
                    ..Default::default()
                },
                SwipeContext {
                    now_ms: 2100,
                    ..mid_ctx
                }
            ),
            SwipeDecision::CancelHome
        );
    }

    #[test]
    fn remap_event_slot_fixes_page2_panda_mart_and_trap_app_vs_settings_collision() {
        let panda = joaat(b"PandaMartRoot");
        let trap = joaat(b"TrapAppRoot");

        // Page 2 displays Panda Mart (original VM slot 9) at visual slot 0,
        // and Trap App (original VM slot 10) at visual slot 1.
        let page2_slots = [
            ActiveSlotMapping {
                app_id: panda,
                requested_slot: 9,
                is_custom: true,
            },
            ActiveSlotMapping {
                app_id: trap,
                requested_slot: 10,
                is_custom: true,
            },
        ];

        assert!(is_home_tile_event(EV_TYPE_ITEM_FOCUSED));
        assert!(is_home_tile_event(EV_TYPE_ITEM_FOCUS_LOST));
        assert!(is_home_tile_event(EV_TYPE_ITEM_SELECTED));
        assert!(is_home_tile_event(EV_TYPE_APP_LAUNCHED));
        assert!(!is_home_tile_event(EV_TYPE_PHONE_EXITED));

        // Clicking Panda Mart at visual slot 0 must remap 0 -> 9 (NOT 0 = Phone Settings!).
        assert_eq!(remap_event_slot(0, panda, &page2_slots), Some(9));
        // Even if PushEvent's hash_param differs from classify_path's app_id, visual slot 0 -> 9.
        assert_eq!(remap_event_slot(0, 0xDEAD_BEEF, &page2_slots), Some(9));
        // Clicking Trap App at visual slot 1 must remap 1 -> 10.
        assert_eq!(remap_event_slot(1, trap, &page2_slots), Some(10));
        // Out-of-bounds visual slot or sentinel `-1` is NEVER overwritten (even if hash matches!).
        assert_eq!(remap_event_slot(5, 0x1234, &page2_slots), None);
        assert_eq!(remap_event_slot(5, panda, &page2_slots), None);
        assert_eq!(remap_event_slot(-1, 0, &page2_slots), None);
        assert_eq!(remap_event_slot(-1, panda, &page2_slots), None);
    }

    #[test]
    fn remap_event_slot_handles_reordered_page1_and_stock_noop() {
        let settings = joaat(b"settings");
        let camera = joaat(b"camera");

        // Stock order on Page 1 -> no-op (returns None).
        let stock_page1 = [
            ActiveSlotMapping {
                app_id: settings,
                requested_slot: 0,
                is_custom: false,
            },
            ActiveSlotMapping {
                app_id: camera,
                requested_slot: 1,
                is_custom: false,
            },
        ];
        assert_eq!(remap_event_slot(0, settings, &stock_page1), None);
        assert_eq!(remap_event_slot(1, camera, &stock_page1), None);

        // User moved Camera (original slot 1) to visual slot 0 and Settings (original slot 0) to visual slot 1.
        let reordered_page1 = [
            ActiveSlotMapping {
                app_id: camera,
                requested_slot: 1,
                is_custom: false,
            },
            ActiveSlotMapping {
                app_id: settings,
                requested_slot: 0,
                is_custom: false,
            },
        ];
        assert_eq!(remap_event_slot(0, camera, &reordered_page1), Some(1));
        assert_eq!(remap_event_slot(1, settings, &reordered_page1), Some(0));
    }

    #[test]
    fn event_select_on_panda_mart_clears_home_screen_so_internal_app_ui_is_never_remapped() {
        let panda = joaat(b"PandaMartRoot");
        let trap = joaat(b"TrapAppRoot");
        let page2_slots = [
            ActiveSlotMapping {
                app_id: panda,
                requested_slot: 9,
                is_custom: true,
            },
            ActiveSlotMapping {
                app_id: trap,
                requested_slot: 10,
                is_custom: true,
            },
        ];

        let mut pending = PendingLaunch::empty();

        // 1. Focus Panda Mart at visual slot 0 on Page 2 -> remapped 0 -> 9, stays on home screen.
        let focus = resolve_push_event(
            EV_TYPE_ITEM_FOCUSED,
            0,
            panda,
            true,
            true,
            &page2_slots,
            &mut pending,
        );
        assert!(focus.on_home_screen);
        assert_eq!(focus.remap_int_param, Some(9));
        assert!(focus.update_focus);

        // 2. Press A (`EVENT_SELECT`) on Panda Mart -> remapped 0 -> 9, AND immediately leaves
        //    home-screen mode (`on_home_screen = false`) even though VISE never fires `EVENT_LAUNCH`!
        let select = resolve_push_event(
            EV_TYPE_ITEM_SELECTED,
            0,
            panda,
            true,
            true,
            &page2_slots,
            &mut pending,
        );
        assert!(!select.on_home_screen);
        assert_eq!(select.remap_int_param, Some(9));
        assert!(pending.active);

        // 3. Inside Panda Mart, user navigates product #0 and presses A -> `on_home_screen` is
        //    false and product hash is not a home-screen app, so events pass through UNTOUCHED!
        let prod_focus = resolve_push_event(
            EV_TYPE_ITEM_FOCUSED,
            0,
            0xCAFE_1111,
            select.on_home_screen,
            false,
            &page2_slots,
            &mut pending,
        );
        assert!(!prod_focus.on_home_screen);
        assert_eq!(prod_focus.remap_int_param, None);

        let prod_buy = resolve_push_event(
            EV_TYPE_ITEM_SELECTED,
            0,
            0xCAFE_1111,
            prod_focus.on_home_screen,
            false,
            &page2_slots,
            &mut pending,
        );
        assert!(!prod_buy.on_home_screen);
        assert_eq!(prod_buy.remap_int_param, None);

        // 4. Stock app handoff: if `EVENT_LAUNCH` fires right after `EVENT_SELECT`, `pending`
        //    still remaps `EVENT_LAUNCH` (0 -> 9) and keeps `on_home_screen = false`.
        let mut stock_pending = PendingLaunch::empty();
        let stock_sel = resolve_push_event(
            EV_TYPE_ITEM_SELECTED,
            0,
            panda,
            true,
            true,
            &page2_slots,
            &mut stock_pending,
        );
        assert!(!stock_sel.on_home_screen);
        assert_eq!(stock_sel.remap_int_param, Some(9));

        let stock_launch = resolve_push_event(
            EV_TYPE_APP_LAUNCHED,
            0,
            panda,
            stock_sel.on_home_screen,
            true,
            &page2_slots,
            &mut stock_pending,
        );
        assert!(!stock_launch.on_home_screen);
        assert_eq!(stock_launch.remap_int_param, Some(9));
        assert!(!stock_pending.active);

        // 5. Returning to home screen (focusing a known home app) re-arms `on_home_screen = true`.
        let back_home = resolve_push_event(
            EV_TYPE_ITEM_FOCUSED,
            1,
            trap,
            false,
            true,
            &page2_slots,
            &mut pending,
        );
        assert!(back_home.on_home_screen);
        assert_eq!(back_home.remap_int_param, Some(10));
    }

    #[test]
    fn sixteen_tile_grid_colliding_911_never_remaps_onto_settings_and_pandamart_opens() {
        // Exact scenario from seandiaz's screenshot:
        // 14 stock apps (0..=13, with Settings at 13), plus 911 colliding on slot 13,
        // Panda Mart at 15, and Page 2 holding Trap App (16) + PandaKea (17) in 4x4 (16/page).
        let settings = joaat(b"settings");
        let app_911 = joaat(b"app911");
        let panda = joaat(b"PandaMartRoot");
        let trap = joaat(b"TrapAppRoot");
        let pandakea = joaat(b"PandaKeaRoot");

        let mut incoming = Vec::new();
        for i in 0..13u32 {
            incoming.push(tile(0x4000 + i, 4000 + i as u64, i, false));
        }
        incoming.push(tile(settings, 4013, 13, false));
        incoming.push(tile(app_911, 4014, 13, true)); // collides with Settings on slot 13!
        incoming.push(tile(panda, 4015, 15, true));
        incoming.push(tile(trap, 4016, 16, true));
        incoming.push(tile(pandakea, 4017, 17, true));

        let cfg = LayoutConfig {
            apps_per_page: 16,
            auto_relocate: true,
            ..LayoutConfig::default()
        };

        // Page 1 (16 tiles): Settings=13, 911=14 (relocated!), Panda Mart=15.
        let p0 = resolve_layout_for_page(&incoming, &cfg, 0);
        assert_eq!(p0.page_count, 2);
        assert_eq!(p0.page_counts, vec![16, 2]);
        assert_eq!(p0.replay_target_slots[13], 13); // Settings -> 13
        assert_eq!(p0.replay_target_slots[14], 14); // 911 -> 14 (NOT 13 = Settings!)
        assert_eq!(p0.replay_target_slots[15], 15); // Panda Mart -> 15

        let p0_slots: Vec<ActiveSlotMapping> = p0
            .replay_indices
            .iter()
            .zip(p0.replay_target_slots.iter())
            .map(|(&idx, &target)| ActiveSlotMapping {
                app_id: incoming[idx].app_id,
                requested_slot: target,
                is_custom: incoming[idx].is_custom,
            })
            .collect();

        // Highlighting 911 (visual slot 14) must NOT remap to 13 (Settings)!
        assert_eq!(remap_event_slot(14, app_911, &p0_slots), None);
        // Clicking Panda Mart (visual slot 15) must NOT remap to 14 or 13!
        assert_eq!(remap_event_slot(15, panda, &p0_slots), None);

        // Page 2 (2 tiles): Trap App (visual 0 -> target 16), PandaKea (visual 1 -> target 17).
        let p1 = resolve_layout_for_page(&incoming, &cfg, 1);
        assert_eq!(p1.replay_target_slots, vec![16, 17]);
        let p1_slots: Vec<ActiveSlotMapping> = p1
            .replay_indices
            .iter()
            .zip(p1.replay_target_slots.iter())
            .map(|(&idx, &target)| ActiveSlotMapping {
                app_id: incoming[idx].app_id,
                requested_slot: target,
                is_custom: incoming[idx].is_custom,
            })
            .collect();
        assert_eq!(remap_event_slot(0, trap, &p1_slots), Some(16));
        assert_eq!(remap_event_slot(1, pandakea, &p1_slots), Some(17));
    }

    #[test]
    fn vise_mode_defers_pagination_and_passes_through_even_with_legacy_saved_9_per_page() {
        // Simulates seandiaz's exact saved v0.2.0-beta.1 config (`apps_per_page = 9`)
        // alongside vise_core.dll (16-slot phone_grid_v1 with 911 & PandaMart on Page 1
        // and PandaKea & TRAP on VISE's Page 2).
        let legacy_cfg = LayoutConfig {
            apps_per_page: 9,
            ..LayoutConfig::default()
        };

        // Without custom overrides, VISE mode yields completely (zero interference).
        assert!(should_defer_to_vise(true, &legacy_cfg));
        assert_eq!(effective_apps_per_page(true, &legacy_cfg), 0);

        // Non-VISE mode keeps organizer pagination active.
        assert!(!should_defer_to_vise(false, &legacy_cfg));
        assert_eq!(effective_apps_per_page(false, &legacy_cfg), 9);

        // Even if the user adds a custom order under VISE, pagination still defers to
        // VISE's 4x4 grid (all 16 tiles remain on Page 1 so VISE Page 2 stays reachable!).
        let custom_cfg = LayoutConfig {
            apps_per_page: 9,
            custom_order: vec![joaat(b"PandaMartRoot")],
            ..LayoutConfig::default()
        };
        assert!(!should_defer_to_vise(true, &custom_cfg));
        assert_eq!(effective_apps_per_page(true, &custom_cfg), 0);

        let incoming: Vec<IncomingTile> = (0..16u32)
            .map(|i| tile(0x5000 + i, 5000 + i as u64, i, i >= 14))
            .collect();
        let res = resolve_layout_for_page_with_vise(&incoming, &custom_cfg, 0, true);
        assert_eq!(res.page_count, 1);
        assert_eq!(res.replay_indices.len(), 16);
    }
}
