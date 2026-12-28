# Changelog

## v0.2.0-beta.7

- **Full VISE (`vise_core.dll`) `phone_grid_v1` Coexistence Fix**: Automatically detects `vise_core.dll` via PEB module lookup (zero PE imports). Because VISE 1.1.0+ provides its own native 4x4 multi-page phone grid (`phone_grid_v1` / `phone flow hook` / `phone item source hook`), slicing VISE's 16-slot grid with legacy saved `apps_per_page = 9` broke VISE's Page 2 (`PandaKea`, `TRAP`) and caused `PandaMart` to open invisibly behind a sliced grid. When `vise_core.dll` is loaded with no explicit custom order / hidden apps / page assignments, `phone-app-organizer` now yields as a zero-interference pass-through so `PandaMart`, `PandaKea`, `TRAP`, and `911` all appear and open natively; even with custom order/hide overrides, pagination defers to VISE's native 4x4 grid.

## v0.2.0-beta.6

- **Fixed Off-by-1 Label & Launch Mismatch on Relocated Tiles (e.g. `911` Showing `"Settings"`, Panda Mart Not Opening)**: When a colliding mod app was auto-relocated (e.g. from colliding slot `13` to visual slot `14`), `v0.2.0-beta.5` stored its colliding `requested_slot` (`13`) in `ActiveSlotMapping`, causing `PushEvent` to remap slot `14` right back onto slot `13` (`Settings`) and shift subsequent tiles. Relocated tiles now map to their unique `global_slot` via `LayoutResolution::replay_target_slots`, preserving 1:1 visual highlight, bottom label pill, and launch dispatch for every stock and VISE app across all pages.

## v0.2.0-beta.5

- **Fixed Custom VISE App (Panda Mart / Trap App) Invisible / Sporadic Launch**: Custom VISE apps open directly on `EVENT_SELECT` (`0xB841_988C`) without firing `EVENT_LAUNCH` (`0xE15D_E0A1`), which left `ON_HOME_SCREEN = true` while the app was open — causing `SwipePoller` to trigger `trigger_home_refresh()` over the opened app (hiding its overlay while its script stayed active and processed `A` presses) and causing `PushEvent` to remap the app's own internal UI events. `EVENT_SELECT` now immediately clears `ON_HOME_SCREEN` (with a one-shot `PendingLaunch` handoff so stock apps' `EVENT_LAUNCH` still remaps cleanly).
- **3x4 Default Page Size (`12` Apps Per Page)**: Raised default `apps_per_page` from `9` to `12` (`3x4` grid) so stock apps + popular mod apps like Panda Mart & Trap App appear together right on Page 1 without unnecessary pagination (while keeping `9`, `6`, `16`, and `Off` selectable).

## v0.2.0-beta.4

- **Critical Fix for Greyed-Out Saving & Blocked NPC/ATM Interactions (`UiScriptEvent` Truncation)**: In `v0.2.0-beta.3`, remapping `int_param` passed a 24-byte stack copy of `UiScriptEvent` to `UIScriptEventMgr::PushEvent`, truncating any trailing fields past `+0x18` and wedging GTA VI's cellphone script state (which greys out saving and blocks NPC talk / ATMs). `hook_event_push` now mutates only `int_param` (`+0x04`) in-place on the real `event_ptr`, calls `orig_fn` with all trailing bytes preserved verbatim, and restores `int_param` immediately on return.
- **Stricter Slot Bounds Guard**: `remap_event_slot` now refuses to overwrite sentinel (`-1`) or out-of-range `int_param` values even when `hash_param` matches an active-page app.

## v0.2.0-beta.3

- **Fixed Page 2 / Reordered App Launch Conflict (Panda Mart Closing & Opening Phone Settings)**: When an app from Page 2 (e.g. Panda Mart at original VM slot `9`) or a reordered Page 1 app was replayed at visual slot `0`, RAGE9 emitted `EVENT_FOCUS` / `EVENT_SELECT` / `EVENT_LAUNCH` with `int_param = 0`. GTA VI's native `app_home_screen` script looked up `_homeScreenDynamicAppList[0]` (Phone Settings) at the same time VISE launched Panda Mart by `hash_param`, immediately closing Panda Mart and opening Settings on the next press. `PushEvent` now lock-free remaps `int_param` from the active page's visual slot back to the tile's true original `_homeScreenDynamicAppList` slot.
- **Scoped Home-Screen Tracking**: Sub-app `EVENT_FOCUS` events inside opened apps (Settings, Contacts, Panda Mart) no longer re-arm `ON_HOME_SCREEN`, preventing accidental remaps or page switches while inside an app.

## v0.2.0-beta.2

- **Fixed In-Game Page Switching (`LB/RB`, `L1/R1`, `Q/E`, `[/]`, `PageUp/PageDown`, & Edge-Swipe)**: GTA VI disables `INPUT_FRONTEND_LB` / `INPUT_FRONTEND_RB` while the phone is open, causing v0.2.0-beta.1 page-switch buttons to do nothing (making Page 2 apps like Panda Mart and Trap App unreachable). The poller now reads physical controllers directly via `viper::pad::read_game_pad` (Xbox `LB/RB` and PlayStation DualSense `L1/R1`), physical keyboard keys via `viper::host::async_key_state` (`Q/E`, `[/]`, `PageUp/PageDown`, and Arrow keys with tap-latch detection so fast taps are never missed), and tracks `EVENT_FOCUS` slot index + `EVENT_LAUNCH` / `EVENT_EXIT` lifecycle events accurately.
- **Improved Third-Party Phone App Compatibility (Panda Mart, Trap App / Vice Hustle, VISE)**: Prevents false deduplication of generic home-list or custom `DataContext` tiles, recognizes Trap App names in the Mod Menu, and logs tile capture / page switch / `can_notify` diagnostics cleanly.

## v0.2.0-beta.1

- **Multi-Page Phone Home Screen**: Automatically paginates overflowing phone apps across multiple pages (configurable `Apps Per Page`: `9 (3x3)`, `12 (3x4)`, `6 (3x2)`, `16 (4x4)`, or `Off (Single Page)`) AND lets you intentionally spread apps across pages with per-app page assignments (`app_pages`).
- **In-Game Page Switching & HUD Indicator**: Swipe between pages while on the phone home screen using **LB / RB** (or **Q / E**), **Left / Right** past the first/last app on the page, optional rebindable hotkeys (`next_page`, `prev_page`, `move_next_page`, `move_prev_page`), or the Mod Menu — with a live HUD page indicator (`Phone Page 1/2  [1] 2`).
- **Updated Mod Menu & Launcher UI**: Added page switching rows, Apps Per Page selector, Swipe & Wrap toggles, Move to Next/Previous Page actions, and per-app page assignment editor in `viper_phone_app_organizer.ui.html`.
- **100% Backwards-Compatible**: Existing `v0.1.0` saved layouts (`auto_relocate`, `custom_order`, `hidden_apps`) load seamlessly.

## v0.1.0

- Initial release of Phone App Organizer for GTA VI (`1.0.2.1`) on VIper.
- Signature-verified chained detours for `fwuiUIItemCreatorConversion::OnFullRefresh`, `CreateAndInsertUIItem`, and `UIScriptEventMgr::PushEvent` (`CELLPHONE` focus tracking).
- Automatic deduplication and collision relocation for mod phone apps (Panda Mart, Vice Hustle, Custom Radio, VISF, etc.).
- Interactive VIper Mod Menu with focused-app controls, discovered-app list (Move Up / Move Down / Move to Top / Hide / Show), and Reset to Stock Order.
- Unbound rebindable actions (`move_up`, `move_down`, `toggle_hide`, `reset_order`), persistent storage, and custom Launcher settings UI (`viper_phone_app_organizer.ui.html`).
