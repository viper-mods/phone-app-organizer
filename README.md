# Phone App Organizer (`viper_phone_app_organizer`)

Rearrange, hide, and automatically relocate colliding GTA VI in-game phone home screen app icons so multiple phone-app mods (such as **Panda Mart**, **Vice Hustle**, **Custom Radio**, and **VISF**) can run together without overwriting each other's slots.

## Features

- **Automatic Collision Relocation (ON by default)**: Detects when two mods request the same phone home screen slot and automatically relocates colliding or newly added mod apps into free slots.
- **Custom Slot Order & Hide/Show**: Move any stock or mod app earlier, later, or to slot #1, or hide unused stock apps to free up space.
- **Chained, Signature-Verified Hooks**: Chains cleanly onto existing detours placed by VISE, Panda Mart, Vice Hustle, or BBC-mods (`OnFullRefresh`, `CreateAndInsertUIItem`, `UIScriptEventMgr::PushEvent`) on build `1.0.2.1`.
- **In-Game Mod Menu**: Open via the auto-assigned key in the VIper Launcher **Key Bindings** tab (no hardcoded F-keys).
- **Optional Quick Actions**: Bind `move_up`, `move_down`, `toggle_hide`, or `reset_order` in **Key Bindings** to reorganize whichever app is currently focused on your phone.
- **Persistent Layout & Launcher UI**: Saves your custom order, hidden apps, and auto-relocate preference across restarts and exposes them in the Launcher's Installed Mods settings panel.
