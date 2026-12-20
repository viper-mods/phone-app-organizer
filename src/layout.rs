//! Pure, `#![no_std]` phone home screen layout resolver, deduplication,
//! collision auto-relocation, ordering operations, and persistence codecs.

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
        let app_id = if hashes.len() >= 3 && hashes[2] != 0 {
            hashes[2]
        } else {
            (ctx_key as u32) ^ ((ctx_key >> 32) as u32)
        };
        let app_id = if app_id == 0 {
            0x5041_0000u32.wrapping_add(fallback_slot)
        } else {
            app_id
        };
        (app_id, ctx_key, false)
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
    // Stock & common mod app hashes (checked against both lowercase and PascalCase where relevant).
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
    /// Resolved 0-based slot on the home grid, or `u32::MAX` when hidden.
    pub slot: u32,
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
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            auto_relocate: true,
            custom_order: Vec::new(),
            hidden_apps: Vec::new(),
        }
    }
}

/// Resolved home-screen replay plan and menu snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutResolution {
    /// Indices into the original `incoming` slice, in the exact order to replay
    /// `CreateAndInsertUIItem` with sequential slots `0, 1, 2, ...`.
    pub replay_indices: Vec<usize>,
    /// Deduplicated apps (visible first in slot order, then hidden apps).
    pub discovered: Vec<DiscoveredApp>,
    /// Number of duplicate `(app_id, data_context_key)` calls dropped.
    pub dedup_dropped: usize,
    /// Number of tiles that collided on `requested_slot` and were auto-relocated.
    pub relocated_count: usize,
}

/// Deduplicates incoming home-screen tiles, applies saved custom order and hidden
/// filters, automatically relocates colliding/new mod apps into free slots, and
/// returns the exact replay order.
pub fn resolve_layout(incoming: &[IncomingTile], cfg: &LayoutConfig) -> LayoutResolution {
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

    // 3. Resolve visible tile order & auto-relocate colliding slots.
    let vis_len = visible_indices.len();
    let mut ordered_visible: Vec<(usize, bool)> = Vec::with_capacity(vis_len); // (incoming_idx, relocated)
    let mut relocated_count = 0usize;

    if !cfg.custom_order.is_empty() {
        // Track which visible incoming indices have been placed.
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

        // 3b. Place newly discovered / unranked apps (e.g. newly installed Panda Mart / Vice Hustle)
        // into the next free slots — never overwriting any already-placed slot.
        let occupied_before_new = ordered_visible.len();
        let mut seen_new_req_slots: Vec<u32> = Vec::new();
        for (pos, &inc_idx) in visible_indices.iter().enumerate() {
            if placed[pos] {
                continue;
            }
            let req = incoming[inc_idx].requested_slot;
            let collided = (req as usize) < occupied_before_new
                || seen_new_req_slots.contains(&req);
            seen_new_req_slots.push(req);
            let relocated = cfg.auto_relocate && collided;
            if relocated {
                relocated_count += 1;
            }
            ordered_visible.push((inc_idx, relocated));
        }
    } else if cfg.auto_relocate {
        // No custom order yet, with auto-relocation ON:
        // Honor non-colliding `requested_slot`s within `0..vis_len`, and automatically
        // relocate any colliding or out-of-range tiles into the remaining free slots!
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
        // Auto-relocate OFF and no custom order: preserve arrival order sequentially.
        for &inc_idx in &visible_indices {
            ordered_visible.push((inc_idx, false));
        }
    }

    // 4. Build replay indices & discovered snapshot.
    let mut replay_indices = Vec::with_capacity(ordered_visible.len());
    let mut discovered = Vec::with_capacity(ordered_visible.len() + hidden_indices.len());

    for (slot, (inc_idx, relocated)) in ordered_visible.into_iter().enumerate() {
        let tile = incoming[inc_idx];
        replay_indices.push(inc_idx);
        discovered.push(DiscoveredApp {
            app_id: tile.app_id,
            data_context_key: tile.data_context_key,
            slot: slot as u32,
            requested_slot: tile.requested_slot,
            visible: true,
            is_custom: tile.is_custom,
            relocated,
            label: format_app_name(tile.app_id),
        });
    }

    for inc_idx in hidden_indices {
        let tile = incoming[inc_idx];
        discovered.push(DiscoveredApp {
            app_id: tile.app_id,
            data_context_key: tile.data_context_key,
            slot: u32::MAX,
            requested_slot: tile.requested_slot,
            visible: false,
            is_custom: tile.is_custom,
            relocated: false,
            label: format_app_name(tile.app_id),
        });
    }

    LayoutResolution {
        replay_indices,
        discovered,
        dedup_dropped,
        relocated_count,
    }
}

impl LayoutConfig {
    /// Materializes the current discovered visible app order into `custom_order`
    /// if `custom_order` does not yet contain all discovered visible apps.
    pub fn sync_order_from_discovered(&mut self, discovered: &[DiscoveredApp]) {
        if self.custom_order.is_empty() {
            for app in discovered {
                if !self.custom_order.contains(&app.app_id) {
                    self.custom_order.push(app.app_id);
                }
            }
        } else {
            for app in discovered {
                if !self.custom_order.contains(&app.app_id) {
                    self.custom_order.push(app.app_id);
                }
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

    /// Moves `app_id` to slot 0 (top of the home grid).
    /// Returns `true` if the order changed.
    pub fn move_to_top(&mut self, app_id: u32, discovered: &[DiscoveredApp]) -> bool {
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
        let id = self.custom_order.remove(pos);
        self.custom_order.insert(0, id);
        true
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

    /// Clears custom slot order and hidden apps, restoring stock order.
    /// Preserves `auto_relocate`.
    pub fn reset(&mut self) {
        self.custom_order.clear();
        self.hidden_apps.clear();
    }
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
        let t = token.trim();
        if t.is_empty() {
            continue;
        }
        let parsed = if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).ok()
        } else if t.bytes().all(|b| b.is_ascii_digit()) {
            t.parse::<u32>().ok()
        } else {
            // Allow typing an app name in launcher UI (hashed with JOAAT).
            let h = joaat(t.as_bytes());
            (h != 0).then_some(h)
        };
        if let Some(id) = parsed {
            if id != 0 && !out.contains(&id) {
                out.push(id);
            }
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

    #[test]
    fn joaat_matches_verified_game_hashes() {
        assert_eq!(joaat(b"UiHomeScreenApp"), HASH_UI_HOMESCREEN_APP);
        assert_eq!(joaat(b"_homeScreenDynamicAppList"), HASH_HOMESCREEN_DYNAMIC_APP_LIST);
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
    }

    #[test]
    fn auto_relocates_colliding_panda_mart_and_vice_hustle() {
        let panda = joaat(b"PandaMartRoot");
        let vice = joaat(b"ViceHustleRoot");

        // 8 stock apps (slots 0..8), plus Panda Mart & Vice Hustle BOTH requesting slot 8!
        let mut incoming = Vec::new();
        for i in 0..8u32 {
            incoming.push(tile(0x1000 + i, 1000 + i as u64, i, false));
        }
        incoming.push(tile(panda, 0xAAAA, 8, true));
        incoming.push(tile(vice, 0xBBBB, 8, true)); // collides with Panda Mart on slot 8!

        let cfg = LayoutConfig::default();
        assert!(cfg.auto_relocate);
        let res = resolve_layout(&incoming, &cfg);

        assert_eq!(res.replay_indices.len(), 10);
        assert_eq!(res.relocated_count, 1);
        assert_eq!(res.discovered[8].app_id, panda);
        assert_eq!(res.discovered[8].slot, 8);
        assert!(!res.discovered[8].relocated);
        assert_eq!(res.discovered[8].label, "Panda Mart");

        assert_eq!(res.discovered[9].app_id, vice);
        assert_eq!(res.discovered[9].slot, 9);
        assert!(res.discovered[9].relocated);
        assert_eq!(res.discovered[9].label, "Vice Hustle");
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

        // User previously moved Panda Mart to slot 0, then installed Vice Hustle.
        let cfg = LayoutConfig {
            auto_relocate: true,
            custom_order: vec![panda, stock_a, stock_b],
            hidden_apps: Vec::new(),
        };

        let res = resolve_layout(&incoming, &cfg);
        assert_eq!(res.replay_indices, vec![2, 0, 1, 3]);
        assert_eq!(res.relocated_count, 1);
        assert_eq!(res.discovered[0].app_id, panda);
        assert_eq!(res.discovered[3].app_id, vice);
        assert!(res.discovered[3].relocated);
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
    fn persistence_round_trip() {
        let ids = vec![0x5AF9_E133, 0x8E8B_4A97, joaat(b"PandaMartRoot")];
        let encoded = encode_hex_list(&ids);
        let decoded = decode_hex_list(&encoded);
        assert_eq!(decoded, ids);

        // Also handles mixed whitespace, duplicates, and names.
        let messy = " 0x5af9e133 , 0x5AF9E133 ; contacts  , 42 ";
        let parsed = decode_hex_list(messy);
        assert_eq!(parsed, vec![0x5AF9_E133, joaat(b"contacts"), 42]);
    }

    #[test]
    fn reset_restores_stock_order_and_keeps_auto_relocate() {
        let mut cfg = LayoutConfig {
            auto_relocate: false,
            custom_order: vec![0x3, 0x1, 0x2],
            hidden_apps: vec![0x2],
        };
        cfg.reset();
        assert!(cfg.custom_order.is_empty());
        assert!(cfg.hidden_apps.is_empty());
        assert!(!cfg.auto_relocate);
    }
}
