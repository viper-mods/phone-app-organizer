# Changelog

## v0.2.0

- **Multi-Page Phone Home Screen**: Automatically paginates overflowing phone apps across multiple pages (configurable `Apps Per Page`: `12 (3x4 Default)`, `9 (3x3)`, `6 (3x2)`, `16 (4x4)`, or `Off (Single Page)`) AND lets you intentionally spread apps across pages with per-app page assignments (`app_pages`).
- **Direct In-Game Page Switching & HUD Indicator**: Reads physical controllers (`LB/RB`, DualSense `L1/R1`) via `viper::pad::read_game_pad` and physical keyboard keys (`Q/E`, `[/]`, `PageUp/PageDown`, and Left/Right edge-swipe) via `viper::host::async_key_state` (with tap-latch detection so fast taps are never missed even while GTA VI disables frontend controls on the phone), plus optional rebindable hotkeys and Mod Menu page switching with a live HUD page indicator (`Phone Page 1/2  [1] 2`).
- **Full VISE (`vise_core.dll`) `phone_grid_v1` Coexistence**: Auto-detects `vise_core.dll` via PEB lookup (zero PE imports) and yields pagination/hooks cleanly to VISE's native 4x4 multi-page grid so VISE apps (`PandaMart`, `PandaKea`, `Trap App`, `911`) stay visible and launch cleanly across all VISE pages.
- **Safe In-Place `PushEvent` Slot Remapping & Scoped Home-Screen Lifecycle**: Remaps visual slot indices on Page 2 / reordered pages back to each tile's unique target VM slot in-place (preserving all trailing `UiScriptEvent` fields verbatim so saving, NPC talk, and ATMs are never affected), never remaps relocated tiles onto colliding stock slots, and immediately clears home-screen tracking on `EVENT_SELECT` (with a one-shot `PendingLaunch` handoff for stock `EVENT_LAUNCH`) so custom apps' internal UIs are never disturbed.
- **Updated Mod Menu & Launcher UI**: Added page switching rows, Apps Per Page selector, Swipe & Wrap toggles, Move to Next/Previous Page actions, VISE status display, and per-app page assignment editor in `viper_phone_app_organizer.ui.html`.
- **100% Backwards-Compatible**: Existing `v0.1.0` saved layouts (`auto_relocate`, `custom_order`, `hidden_apps`) load seamlessly.

## v0.1.0

- Initial release of Phone App Organizer for GTA VI (`1.0.2.1`) on VIper.
- Signature-verified chained detours for `fwuiUIItemCreatorConversion::OnFullRefresh`, `CreateAndInsertUIItem`, and `UIScriptEventMgr::PushEvent` (`CELLPHONE` focus tracking).
- Automatic deduplication and collision relocation for mod phone apps (Panda Mart, Vice Hustle, Custom Radio, VISF, etc.).
- Interactive VIper Mod Menu with focused-app controls, discovered-app list (Move Up / Move Down / Move to Top / Hide / Show), and Reset to Stock Order.
- Unbound rebindable actions (`move_up`, `move_down`, `toggle_hide`, `reset_order`), persistent storage, and custom Launcher settings UI (`viper_phone_app_organizer.ui.html`).
