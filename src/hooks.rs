//! Signature-verified chained DataModel & cellphone event detours for GTA VI `1.0.2.1`.
//!
//! Uses PEB-resolved Win32 APIs (`viper::host::api()`) with zero external PE imports
//! and chains cleanly onto existing detours placed by VISE, Panda Mart, Vice Hustle,
//! or BBC-mods (`E9 rel32` -> `FF 25` relay or inline `FF 25 00000000 <u64>`).

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

use viper::host::Mutex;

use crate::layout::{DiscoveredApp, LayoutConfig};

/// Shared runtime state synchronized between the UI thread hooks and the VIper menu/actions.
pub struct OrganizerState {
    pub config: LayoutConfig,
    pub discovered: Vec<DiscoveredApp>,
    pub active_page: usize,
    pub page_count: usize,
    pub page_counts: Vec<usize>,
    pub active_page_apps: Vec<u32>,
    pub last_relocated_count: usize,
    pub last_dedup_dropped: usize,
    pub refresh_count: u64,
    pub hooks_installed: usize,
    pub hook_summary: String,
}

impl OrganizerState {
    const fn new() -> Self {
        Self {
            config: LayoutConfig::default_const(),
            discovered: Vec::new(),
            active_page: 0,
            page_count: 1,
            page_counts: Vec::new(),
            active_page_apps: Vec::new(),
            last_relocated_count: 0,
            last_dedup_dropped: 0,
            refresh_count: 0,
            hooks_installed: 0,
            hook_summary: String::new(),
        }
    }
}

pub static STATE: Mutex<OrganizerState> = Mutex::new(OrganizerState::new());
static ACTIVE: AtomicBool = AtomicBool::new(false);
static FOCUSED_APP_ID: AtomicU32 = AtomicU32::new(0);
static FOCUSED_SLOT: AtomicI32 = AtomicI32::new(-1);
static ON_HOME_SCREEN: AtomicBool = AtomicBool::new(false);
static HOME_REFRESH_EPOCH: AtomicU32 = AtomicU32::new(0);
static VISE_DETECTED: AtomicBool = AtomicBool::new(false);
static DEFERRING_TO_VISE: AtomicBool = AtomicBool::new(false);

/// Returns `true` if `vise_core.dll` (`phone_grid_v1`) was detected in the host process.
pub fn is_vise_detected() -> bool {
    VISE_DETECTED.load(Ordering::Acquire)
}

/// Returns `true` when `phone-app-organizer` is currently passing phone UI hooks straight
/// through to VISE's native `phone_grid_v1` (no explicit user overrides configured).
pub fn is_deferring_to_vise() -> bool {
    DEFERRING_TO_VISE.load(Ordering::Acquire)
}

/// Returns the most recently focused `_cellphoneAppId` (lock-free).
pub fn focused_app_id() -> u32 {
    FOCUSED_APP_ID.load(Ordering::Acquire)
}

/// Returns the most recently focused 0-based tile slot index on the active page, or `-1` if unknown.
pub fn focused_slot() -> i32 {
    FOCUSED_SLOT.load(Ordering::Acquire)
}

/// Returns `true` when the player is currently viewing the phone home screen.
pub fn is_on_home_screen() -> bool {
    ON_HOME_SCREEN.load(Ordering::Acquire)
}

/// Updates whether the player is currently viewing the phone home screen.
pub fn set_on_home_screen(active: bool) {
    ON_HOME_SCREEN.store(active, Ordering::Release);
}

/// Monotonic counter incremented every time `UiHomeScreenApp._homeScreenDynamicAppList` refreshes.
pub fn home_refresh_epoch() -> u32 {
    HOME_REFRESH_EPOCH.load(Ordering::Acquire)
}

/// Deactivates hook processing on hot-reload unload (hooks become pure pass-throughs).
pub fn deactivate() {
    ACTIVE.store(false, Ordering::Release);
    ON_HOME_SCREEN.store(false, Ordering::Release);
}

/// Returns `true` if our hooks are currently active.
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod imp {
    use super::*;
    use alloc::boxed::Box;
    use alloc::format;
    use core::ffi::c_void;
    use core::sync::atomic::AtomicUsize;

    use viper::host::{
        self, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
        PAGE_READWRITE,
    };

    use crate::layout::{
        classify_path, resolve_layout_for_page_with_vise, resolve_push_event,
        should_defer_to_vise, ActiveSlotMapping, IncomingTile, PendingLaunch,
        CHANNEL_CELLPHONE_CI, CHANNEL_CELLPHONE_CS, EV_TYPE_APP_LAUNCHED, EV_TYPE_ITEM_SELECTED,
        HASH_HOMESCREEN_DYNAMIC_APP_LIST, HASH_UI_HOMESCREEN_APP,
    };

    // =========================================================================
    // Verified 1.0.2.1 RVAs & Entry Signatures
    // =========================================================================

    const RVA_UI_ITEM_CREATOR_FULL_REFRESH: usize = 0x0100_C570;
    const ENTRY_FULL_REFRESH: &[u8] = &[
        0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x4C, 0x8D, 0x74, 0x24, 0x28,
    ];
    // Whole instructions: push r14; push rsi; push rdi; push rbp; push rbx (6 bytes).
    const STEAL_FULL_REFRESH: usize = 6;

    const RVA_UI_ITEM_CREATOR_CREATE_ITEM: usize = 0x0199_8390;
    const ENTRY_CREATE_ITEM: &[u8] = &[
        0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x41, 0x8A, 0x58, 0x28,
    ];
    // Whole instructions: push rsi; push rdi; push rbx; sub rsp, 0x30 (7 bytes).
    const STEAL_CREATE_ITEM: usize = 7;

    const RVA_UI_SCRIPT_EVENT_PUSH: usize = 0x01B9_6760;
    const ENTRY_EVENT_PUSH: &[u8] = &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC,
        0x78, 0x01, 0x00, 0x00,
    ];
    // Whole instructions: push r15; push r14; push r13 (6 bytes).
    const STEAL_EVENT_PUSH: usize = 6;

    const RVA_UI_GET_CONTAINER_IFACE_ID: usize = 0x0066_A3D0;
    const ENTRY_GET_CONTAINER_IFACE_ID: &[u8] =
        &[0x8B, 0x05, 0x12, 0xA7, 0x30, 0x06, 0x89, 0x01, 0xC3];

    const RVA_UI_PATH_DATA_CONTEXT_VTABLE: usize = 0x0631_8D70;

    const RVA_UI_DATAMODEL_MGR_PTR: usize = 0x09E2_4DA8;
    const RVA_UI_DATAMODEL_BUILD_PATH: usize = 0x0038_77D0;
    const ENTRY_BUILD_PATH: &[u8] = &[
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xD7, 0x48, 0x89, 0xCE,
    ];
    const RVA_UI_DATAMODEL_NOTIFY_PROP: usize = 0x0078_7A70;
    const ENTRY_NOTIFY_PROP: &[u8] = &[
        0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x38, 0x80, 0xB9, 0x10, 0x2B, 0x08, 0x00, 0x01,
    ];

    // =========================================================================
    // RAGE UI DataModel ABI Structures
    // =========================================================================

    #[repr(C, align(8))]
    #[derive(Clone, Copy)]
    struct UiDataModelPathBuf {
        span_ptr: usize,
        span_len: usize,
        hashes: [u32; 48],
        count: i32,
        _pad: i32,
    }

    impl UiDataModelPathBuf {
        fn empty() -> Self {
            Self {
                span_ptr: 0,
                span_len: 0,
                hashes: [0u32; 48],
                count: 0,
                _pad: 0,
            }
        }

        #[inline]
        fn fix_span_ptr(&mut self) {
            self.span_ptr = self.hashes.as_ptr() as usize;
            self.span_len = (self.count.max(0) as usize).min(48);
        }
    }

    #[repr(C, align(8))]
    #[derive(Clone, Copy)]
    struct PathDataContext {
        vtable: usize,
        refcount: i32,
        _pad: i32,
        path: UiDataModelPathBuf,
    }

    #[repr(C, align(8))]
    #[derive(Clone, Copy)]
    struct UiItemDesc {
        _unused: [usize; 3],
        data_context: usize,
        template_hash: u32,
        _pad: u32,
        is_selected: u8,
        _pad2: [u8; 7],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct UiScriptEvent {
        event_hash: u32,
        int_param: i32,
        hash_param: u32,
        _pad0: u32,
        data_context_handle: u32,
        _pad1: u32,
    }

    const _: () = {
        assert!(core::mem::offset_of!(UiDataModelPathBuf, hashes) == 0x10);
        assert!(core::mem::offset_of!(UiDataModelPathBuf, count) == 0xD0);
        assert!(core::mem::offset_of!(PathDataContext, path) == 0x10);
        assert!(core::mem::offset_of!(UiItemDesc, data_context) == 0x18);
        assert!(core::mem::offset_of!(UiItemDesc, template_hash) == 0x20);
        assert!(core::mem::offset_of!(UiItemDesc, is_selected) == 0x28);
    };

    // =========================================================================
    // Hook Statics & Capture Buffer
    // =========================================================================

    static BASE: AtomicUsize = AtomicUsize::new(0);
    static HOOKED: AtomicBool = AtomicBool::new(false);
    static CAN_NOTIFY: AtomicBool = AtomicBool::new(false);
    static LOGGED_NOTIFY_ERR: AtomicBool = AtomicBool::new(false);
    static LAST_LOGGED_PAGES: AtomicU32 = AtomicU32::new(0);
    static REMAP_LOG_COUNT: AtomicU32 = AtomicU32::new(0);
    static LOGGED_VISE_DEFER: AtomicBool = AtomicBool::new(false);

    #[inline]
    fn detect_vise_core() -> bool {
        if VISE_DETECTED.load(Ordering::Acquire) {
            return true;
        }
        let found = unsafe { host::find_module("vise_core.dll").is_some() };
        if found {
            VISE_DETECTED.store(true, Ordering::Release);
        }
        found
    }

    // Lock-free pending launch handoff (`EVENT_SELECT` -> immediate `EVENT_LAUNCH` for stock apps).
    static PENDING_LAUNCH_ACTIVE: AtomicBool = AtomicBool::new(false);
    static PENDING_LAUNCH_VISUAL: AtomicI32 = AtomicI32::new(-1);
    static PENDING_LAUNCH_REAL: AtomicI32 = AtomicI32::new(-1);
    static PENDING_LAUNCH_HASH: AtomicU32 = AtomicU32::new(0);

    // Lock-free active-page visual-slot -> original `_homeScreenDynamicAppList` slot table,
    // written on `OnFullRefresh` and read in `PushEvent` without touching `STATE`.
    const MAX_TRACKED_SLOTS: usize = 64;
    static ACTIVE_SLOT_COUNT: AtomicUsize = AtomicUsize::new(0);
    static ACTIVE_SLOT_APP_IDS: [AtomicU32; MAX_TRACKED_SLOTS] =
        [const { AtomicU32::new(0) }; MAX_TRACKED_SLOTS];
    static ACTIVE_SLOT_REQ_SLOTS: [AtomicU32; MAX_TRACKED_SLOTS] =
        [const { AtomicU32::new(0) }; MAX_TRACKED_SLOTS];
    static ACTIVE_SLOT_CUSTOM: [AtomicBool; MAX_TRACKED_SLOTS] =
        [const { AtomicBool::new(false) }; MAX_TRACKED_SLOTS];

    // Lock-free set of `hash_param` / `app_id` values known to belong to the phone home screen
    // (prevents sub-app focus events inside Settings/Contacts/Panda Mart from re-arming
    // `ON_HOME_SCREEN` and triggering spurious remaps or page switches).
    static HOME_KNOWN_COUNT: AtomicUsize = AtomicUsize::new(0);
    static HOME_KNOWN_HASHES: [AtomicU32; MAX_TRACKED_SLOTS] =
        [const { AtomicU32::new(0) }; MAX_TRACKED_SLOTS];

    fn record_home_known_hash(h: u32) {
        if h == 0 {
            return;
        }
        let count = HOME_KNOWN_COUNT.load(Ordering::Acquire).min(MAX_TRACKED_SLOTS);
        for slot in &HOME_KNOWN_HASHES[..count] {
            if slot.load(Ordering::Relaxed) == h {
                return;
            }
        }
        if count < MAX_TRACKED_SLOTS {
            HOME_KNOWN_HASHES[count].store(h, Ordering::Release);
            HOME_KNOWN_COUNT.store(count + 1, Ordering::Release);
        }
    }

    fn is_home_known_hash(h: u32) -> bool {
        if h == 0 {
            return false;
        }
        let count = HOME_KNOWN_COUNT.load(Ordering::Acquire).min(MAX_TRACKED_SLOTS);
        for slot in &HOME_KNOWN_HASHES[..count] {
            if slot.load(Ordering::Relaxed) == h {
                return true;
            }
        }
        false
    }

    fn snapshot_active_slots(out: &mut [ActiveSlotMapping; MAX_TRACKED_SLOTS]) -> usize {
        let count = ACTIVE_SLOT_COUNT.load(Ordering::Acquire).min(MAX_TRACKED_SLOTS);
        for (i, dst) in out[..count].iter_mut().enumerate() {
            *dst = ActiveSlotMapping {
                app_id: ACTIVE_SLOT_APP_IDS[i].load(Ordering::Relaxed),
                requested_slot: ACTIVE_SLOT_REQ_SLOTS[i].load(Ordering::Relaxed),
                is_custom: ACTIVE_SLOT_CUSTOM[i].load(Ordering::Relaxed),
            };
        }
        count
    }

    static ORIG_FULL_REFRESH: AtomicUsize = AtomicUsize::new(0);
    static ORIG_CREATE_ITEM: AtomicUsize = AtomicUsize::new(0);
    static ORIG_EVENT_PUSH: AtomicUsize = AtomicUsize::new(0);

    static IN_CAPTURE: AtomicBool = AtomicBool::new(false);
    static REPLAYING: AtomicBool = AtomicBool::new(false);
    static ACTIVE_CREATOR: AtomicUsize = AtomicUsize::new(0);
    static ACTIVE_CONTAINER: AtomicUsize = AtomicUsize::new(0);

    struct BufferedTile {
        incoming: IncomingTile,
        desc: UiItemDesc,
        cloned_ctx: Option<Box<PathDataContext>>,
    }

    // SAFETY: only accessed on the UI thread inside `OnFullRefresh` while `IN_CAPTURE` is held.
    unsafe impl Send for BufferedTile {}

    static CAPTURE_BUF: Mutex<Vec<BufferedTile>> = Mutex::new(Vec::new());

    // =========================================================================
    // Safe Memory Helpers
    // =========================================================================

    #[inline]
    fn is_valid_ptr(p: usize) -> bool {
        (0x1_0000..0x7FFF_FFFF_FFFF).contains(&p)
    }

    #[inline]
    fn read_mem<T: Copy>(addr: usize) -> Option<T> {
        if !is_valid_ptr(addr) {
            return None;
        }
        Some(unsafe { core::ptr::read_unaligned(addr as *const T) })
    }

    fn check_bytes(addr: usize, expected: &[u8]) -> bool {
        if !is_valid_ptr(addr) {
            return false;
        }
        let slice = unsafe { core::slice::from_raw_parts(addr as *const u8, expected.len()) };
        slice == expected
    }

    /// Reads `(hashes[0], hashes[1], count)` of a DataModel node's path (`vtable + 0x80`).
    unsafe fn read_node_path(node: usize) -> Option<(u32, u32, i32)> {
        if !is_valid_ptr(node) {
            return None;
        }
        let vt = read_mem::<usize>(node).filter(|&p| is_valid_ptr(p))?;
        let get_path = read_mem::<usize>(vt + 0x80).filter(|&p| is_valid_ptr(p))?;
        let mut buf = UiDataModelPathBuf::empty();
        let f: unsafe extern "win64" fn(usize, *mut UiDataModelPathBuf) =
            core::mem::transmute(get_path);
        f(node, &mut buf);
        match buf.count {
            c if c >= 2 => Some((buf.hashes[0], buf.hashes[1], c)),
            1 => Some((buf.hashes[0], 0, 1)),
            _ => None,
        }
    }

    /// Queries the `fwuiUIItemContainer` interface of `target_ui_obj`.
    unsafe fn query_target_container(b: usize, target_ui_obj: usize) -> Option<usize> {
        if !is_valid_ptr(target_ui_obj) {
            return None;
        }
        let mut iface_id = 0u32;
        let get_iface: unsafe extern "win64" fn(*mut u32) =
            core::mem::transmute(b + RVA_UI_GET_CONTAINER_IFACE_ID);
        get_iface(&mut iface_id);
        let vt = read_mem::<usize>(target_ui_obj).filter(|&p| is_valid_ptr(p))?;
        let qi = read_mem::<usize>(vt + 8).filter(|&p| is_valid_ptr(p))?;
        let qi_fn: unsafe extern "win64" fn(usize, *const u32) -> usize =
            core::mem::transmute(qi);
        let container = qi_fn(target_ui_obj, &iface_id);
        is_valid_ptr(container).then_some(container)
    }

    // =========================================================================
    // Chained Detour Installer (Zero PE Imports, Uses `viper::host::api()`)
    // =========================================================================

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum DetourOutcome {
        Detoured,
        Chained,
    }

    fn alloc_near(image_base: usize, image_size: usize) -> Result<*mut u8, String> {
        let api = host::api().ok_or_else(|| String::from("host Win32 APIs unavailable"))?;
        const STEP: usize = 64 * 1024;
        const MAX_DIST: usize = 0x7000_0000;
        const PAGE_LEN: usize = 4096;
        let start_hi = (image_base.saturating_add(image_size) + STEP - 1) & !(STEP - 1);
        for step in 0..(MAX_DIST / STEP) {
            let addr = start_hi.saturating_add(step * STEP);
            let p = unsafe {
                (api.virtual_alloc)(
                    addr as *const c_void,
                    PAGE_LEN,
                    MEM_RESERVE | MEM_COMMIT,
                    PAGE_READWRITE,
                )
            };
            if !p.is_null() {
                return Ok(p.cast());
            }
            if let Some(lo) = image_base.checked_sub((step + 1) * STEP) {
                if lo >= 0x1_0000 {
                    let p = unsafe {
                        (api.virtual_alloc)(
                            lo as *const c_void,
                            PAGE_LEN,
                            MEM_RESERVE | MEM_COMMIT,
                            PAGE_READWRITE,
                        )
                    };
                    if !p.is_null() {
                        return Ok(p.cast());
                    }
                }
            }
        }
        Err(String::from("no executable relay page within 2 GiB"))
    }

    fn encode_abs_jmp(to: usize) -> [u8; 14] {
        let mut out = [0u8; 14];
        out[..6].copy_from_slice(&[0xFF, 0x25, 0x00, 0x00, 0x00, 0x00]);
        out[6..14].copy_from_slice(&(to as u64).to_le_bytes());
        out
    }

    fn encode_rel32_jmp(from: usize, to: usize) -> Option<[u8; 5]> {
        let next = from.checked_add(5)?;
        let disp = i32::try_from(to as i128 - next as i128).ok()?;
        let mut out = [0xE9u8; 5];
        out[1..5].copy_from_slice(&disp.to_le_bytes());
        Some(out)
    }

    /// Signature-verified chained detour:
    /// - If `target` matches `expected_entry`, installs an `E9 rel32` -> `FF 25` relay
    ///   with a trampoline executing the `steal_len` stolen prologue bytes.
    /// - If `target` is already detoured (`FF 25 00000000 <u64>` or `E9 rel32` -> `FF 25`),
    ///   chains onto the existing detour by replacing its 8-byte target pointer and saving
    ///   the previous hook into `original`.
    unsafe fn detour_or_chain(
        image_base: usize,
        image_size: usize,
        rva: usize,
        expected_entry: &[u8],
        steal_len: usize,
        hook: usize,
        original: &AtomicUsize,
    ) -> Result<DetourOutcome, String> {
        const ABS_JMP: &[u8] = &[0xFF, 0x25, 0x00, 0x00, 0x00, 0x00];
        const PAGE_LEN: usize = 4096;

        let api = host::api().ok_or_else(|| String::from("host Win32 APIs unavailable"))?;
        if steal_len < 5 || steal_len > expected_entry.len() {
            return Err(String::from("invalid steal_len"));
        }
        if rva.saturating_add(expected_entry.len()) > image_size {
            return Err(format!("RVA {rva:#x} outside image"));
        }
        let target = image_base + rva;

        // Path 1: Unpatched stock 1.0.2.1 entry bytes -> install E9 -> FF 25 relay + trampoline.
        if check_bytes(target, expected_entry) {
            let page = alloc_near(image_base, image_size)?;
            let relay_addr = page as usize;
            let tramp_addr = page as usize + 32;

            // Relay at +0: FF 25 00 00 00 00 <hook>
            let relay_bytes = encode_abs_jmp(hook);
            core::ptr::copy_nonoverlapping(relay_bytes.as_ptr(), relay_addr as *mut u8, 14);

            // Trampoline at +32: [stolen bytes] + FF 25 00 00 00 00 <target + steal_len>
            core::ptr::copy_nonoverlapping(
                expected_entry.as_ptr(),
                tramp_addr as *mut u8,
                steal_len,
            );
            let back_bytes = encode_abs_jmp(target + steal_len);
            core::ptr::copy_nonoverlapping(
                back_bytes.as_ptr(),
                (tramp_addr + steal_len) as *mut u8,
                14,
            );

            let Some(entry_jmp) = encode_rel32_jmp(target, relay_addr) else {
                (api.virtual_free)(page.cast(), 0, MEM_RELEASE);
                return Err(String::from("relay out of rel32 range"));
            };

            let mut old_p = 0u32;
            if (api.virtual_protect)(page.cast(), PAGE_LEN, PAGE_EXECUTE_READ, &mut old_p) == 0 {
                (api.virtual_free)(page.cast(), 0, MEM_RELEASE);
                return Err(String::from("VirtualProtect(RX) on relay page failed"));
            }
            (api.flush_instruction_cache)((api.get_current_process)(), page.cast(), PAGE_LEN);

            // Publish trampoline BEFORE patching entry so live callers never see 0.
            original.store(tramp_addr, Ordering::Release);

            let mut old_t = 0u32;
            if (api.virtual_protect)(
                target as *const c_void,
                steal_len,
                PAGE_EXECUTE_READWRITE,
                &mut old_t,
            ) == 0
            {
                return Err(String::from("VirtualProtect(RWX) on target failed"));
            }
            core::ptr::copy_nonoverlapping(entry_jmp.as_ptr(), target as *mut u8, 5);
            for i in 5..steal_len {
                core::ptr::write_volatile((target + i) as *mut u8, 0x90);
            }
            let mut ignored = 0u32;
            (api.virtual_protect)(target as *const c_void, steal_len, old_t, &mut ignored);
            (api.flush_instruction_cache)(
                (api.get_current_process)(),
                target as *const c_void,
                steal_len,
            );

            return Ok(DetourOutcome::Detoured);
        }

        // Path 2: Already detoured by VISE, Panda Mart, Vice Hustle, or BBC-mods -> chain!
        let jmp_site = if check_bytes(target, ABS_JMP) {
            target
        } else if read_mem::<u8>(target) == Some(0xE9) {
            let rel = read_mem::<i32>(target + 1)
                .ok_or_else(|| String::from("unreadable E9 rel32"))?;
            let relay = (target + 5).wrapping_add_signed(rel as isize);
            if !is_valid_ptr(relay) || !check_bytes(relay, ABS_JMP) {
                return Err(format!("E9 relay {relay:#x} is not an FF 25 jump"));
            }
            relay
        } else {
            return Err(String::from("entry is neither 1.0.2.1 stock nor a known detour"));
        };

        let prev = read_mem::<usize>(jmp_site + 6).unwrap_or(0);
        if !is_valid_ptr(prev) {
            return Err(format!("existing detour target {prev:#x} is invalid"));
        }

        // Publish previous hook BEFORE redirecting the jump slot.
        original.store(prev, Ordering::Release);

        let slot = (jmp_site + 6) as *mut usize;
        let mut old = 0u32;
        if (api.virtual_protect)(slot as *const c_void, 8, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(String::from("VirtualProtect(RWX) on chain slot failed"));
        }
        core::ptr::write_volatile(slot, hook);
        let mut ignored = 0u32;
        (api.virtual_protect)(slot as *const c_void, 8, old, &mut ignored);
        (api.flush_instruction_cache)((api.get_current_process)(), jmp_site as *const c_void, 14);

        Ok(DetourOutcome::Chained)
    }

    // =========================================================================
    // Detour Handlers
    // =========================================================================

    /// `fwuiUIItemCreatorConversion::OnFullRefresh(creator, source_node, target_ui_obj) -> u32`.
    unsafe extern "win64" fn hook_full_refresh(
        creator: usize,
        source_node: usize,
        target_ui_obj: usize,
    ) -> u32 {
        let orig = ORIG_FULL_REFRESH.load(Ordering::Acquire);
        let orig_fn: unsafe extern "win64" fn(usize, usize, usize) -> u32 =
            core::mem::transmute(orig);

        if !ACTIVE.load(Ordering::Acquire) {
            return orig_fn(creator, source_node, target_ui_obj);
        }

        let b = BASE.load(Ordering::Acquire);
        let Some((h0, h1, _)) = read_node_path(source_node) else {
            return orig_fn(creator, source_node, target_ui_obj);
        };
        if h0 != HASH_UI_HOMESCREEN_APP || h1 != HASH_HOMESCREEN_DYNAMIC_APP_LIST {
            return orig_fn(creator, source_node, target_ui_obj);
        }

        let Some(container) = query_target_container(b, target_ui_obj) else {
            return orig_fn(creator, source_node, target_ui_obj);
        };

        // Check whether `vise_core.dll` (`phone_grid_v1`) is loaded. When VISE is present
        // and the user has no explicit organizer overrides (custom order / hidden apps /
        // explicit page assignments), pass straight through with ZERO hook interference so
        // VISE's native 4x4 multi-page grid + custom apps (PandaMart, PandaKea, TRAP, 911)
        // render and launch 100% natively!
        let vise_active = detect_vise_core();
        let defer_to_vise = {
            let st = STATE.lock();
            should_defer_to_vise(vise_active, &st.config)
        };
        DEFERRING_TO_VISE.store(defer_to_vise, Ordering::Release);
        if defer_to_vise {
            if !LOGGED_VISE_DEFER.swap(true, Ordering::AcqRel) {
                viper::log!(
                    "phone-app-organizer: VISE (vise_core.dll) detected — deferring to VISE phone_grid_v1 (pass-through mode; configure custom order or hide apps in Mod Menu to override)"
                );
            }
            ACTIVE_SLOT_COUNT.store(0, Ordering::Release);
            PENDING_LAUNCH_ACTIVE.store(false, Ordering::Release);
            ON_HOME_SCREEN.store(false, Ordering::Release);
            return orig_fn(creator, source_node, target_ui_obj);
        }

        // Guard against nested refresh re-entrancy.
        if IN_CAPTURE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return orig_fn(creator, source_node, target_ui_obj);
        }

        ACTIVE_CREATOR.store(creator, Ordering::Release);
        ACTIVE_CONTAINER.store(container, Ordering::Release);
        CAPTURE_BUF.lock().clear();

        // Run stock OnFullRefresh + any chained mod OnFullRefresh hooks (Panda Mart,
        // Vice Hustle, Custom Radio, VISF). All their CreateAndInsertUIItem calls on
        // this home-screen container are buffered in `CAPTURE_BUF`.
        let ret = orig_fn(creator, source_node, target_ui_obj);

        let mut buffered: Vec<BufferedTile> = {
            let mut guard = CAPTURE_BUF.lock();
            core::mem::take(&mut *guard)
        };
        ACTIVE_CREATOR.store(0, Ordering::Release);
        ACTIVE_CONTAINER.store(0, Ordering::Release);
        IN_CAPTURE.store(false, Ordering::Release);

        if !buffered.is_empty() {
            let incoming: Vec<IncomingTile> = buffered.iter().map(|t| t.incoming).collect();
            let resolution = {
                let mut st = STATE.lock();
                let res =
                    resolve_layout_for_page_with_vise(&incoming, &st.config, st.active_page, vise_active);
                st.active_page = res.active_page;
                st.page_count = res.page_count;
                st.page_counts = res.page_counts.clone();
                st.active_page_apps = res
                    .discovered
                    .iter()
                    .filter(|a| a.visible && a.page as usize == res.active_page)
                    .map(|a| a.app_id)
                    .collect();
                st.discovered = res.discovered.clone();
                st.last_relocated_count = res.relocated_count;
                st.last_dedup_dropped = res.dedup_dropped;
                st.refresh_count = st.refresh_count.saturating_add(1);
                res
            };

            // Publish lock-free visual-slot -> unique target VM slot mapping for `PushEvent` remapping.
            // Relocated tiles use their unique `global_slot` (`replay_target_slots`) rather than
            // their colliding `requested_slot`, so a relocated mod app never remaps onto another app!
            for app in &resolution.discovered {
                record_home_known_hash(app.app_id);
            }
            let slot_count = resolution
                .replay_indices
                .len()
                .min(resolution.replay_target_slots.len())
                .min(MAX_TRACKED_SLOTS);
            for (replay_slot, (&buf_idx, &target_slot)) in resolution.replay_indices[..slot_count]
                .iter()
                .zip(resolution.replay_target_slots[..slot_count].iter())
                .enumerate()
            {
                if let Some(tile) = buffered.get(buf_idx) {
                    ACTIVE_SLOT_APP_IDS[replay_slot]
                        .store(tile.incoming.app_id, Ordering::Relaxed);
                    ACTIVE_SLOT_REQ_SLOTS[replay_slot].store(target_slot, Ordering::Relaxed);
                    ACTIVE_SLOT_CUSTOM[replay_slot]
                        .store(tile.incoming.is_custom, Ordering::Relaxed);
                }
            }
            ACTIVE_SLOT_COUNT.store(slot_count, Ordering::Release);

            ON_HOME_SCREEN.store(true, Ordering::Release);
            PENDING_LAUNCH_ACTIVE.store(false, Ordering::Release);
            FOCUSED_SLOT.store(0, Ordering::Release);
            HOME_REFRESH_EPOCH.fetch_add(1, Ordering::AcqRel);

            let prev_pages = LAST_LOGGED_PAGES.swap(resolution.page_count as u32, Ordering::AcqRel);
            if prev_pages != resolution.page_count as u32 {
                viper::log!(
                    "phone-app-organizer: captured {} tile(s) -> {} page(s), showing page {}/{} ({} tiles, {} reloc, can_notify={})",
                    incoming.len(),
                    resolution.page_count,
                    resolution.active_page + 1,
                    resolution.page_count,
                    resolution.replay_indices.len(),
                    resolution.relocated_count,
                    CAN_NOTIFY.load(Ordering::Acquire),
                );
            }

            let create_orig = ORIG_CREATE_ITEM.load(Ordering::Acquire);
            if create_orig != 0 {
                let create_fn: unsafe extern "win64" fn(usize, usize, *const UiItemDesc, u32) =
                    core::mem::transmute(create_orig);
                REPLAYING.store(true, Ordering::Release);
                for (replay_slot, &buf_idx) in resolution.replay_indices.iter().enumerate() {
                    if let Some(tile) = buffered.get_mut(buf_idx) {
                        let mut desc = tile.desc;
                        if let Some(ref mut ctx) = tile.cloned_ctx {
                            ctx.path.fix_span_ptr();
                            desc.data_context = (&**ctx as *const PathDataContext) as usize;
                        }
                        create_fn(creator, container, &desc, replay_slot as u32);
                    }
                }
                REPLAYING.store(false, Ordering::Release);
            }
        }

        ret
    }

    /// `CreateAndInsertUIItem(creator, target_container, item_desc, insert_idx)`.
    unsafe extern "win64" fn hook_create_item(
        creator: usize,
        container: usize,
        desc_ptr: usize,
        insert_idx: u32,
    ) {
        if ACTIVE.load(Ordering::Acquire)
            && IN_CAPTURE.load(Ordering::Acquire)
            && !REPLAYING.load(Ordering::Acquire)
            && creator == ACTIVE_CREATOR.load(Ordering::Acquire)
            && container == ACTIVE_CONTAINER.load(Ordering::Acquire)
            && is_valid_ptr(desc_ptr)
        {
            if let Some(desc) = read_mem::<UiItemDesc>(desc_ptr) {
                let b = BASE.load(Ordering::Acquire);
                let path_vt = b + RVA_UI_PATH_DATA_CONTEXT_VTABLE;
                let mut cloned_ctx: Option<Box<PathDataContext>> = None;

                let (app_id, data_context_key, is_custom) =
                    if is_valid_ptr(desc.data_context)
                        && read_mem::<usize>(desc.data_context) == Some(path_vt)
                    {
                        if let Some(ctx) = read_mem::<PathDataContext>(desc.data_context) {
                            let len = (ctx.path.count.max(0) as usize).min(48);
                            let key_info = classify_path(&ctx.path.hashes[..len], insert_idx);
                            cloned_ctx = Some(Box::new(ctx));
                            key_info
                        } else {
                            let fallback_id = 0x5041_0000u32.wrapping_add(insert_idx);
                            (fallback_id, desc.data_context as u64, false)
                        }
                    } else {
                        let fallback_id = if desc.template_hash != 0 {
                            desc.template_hash ^ insert_idx
                        } else {
                            0x5041_0000u32.wrapping_add(insert_idx)
                        };
                        let fallback_ctx = (desc.data_context as u64)
                            ^ ((insert_idx as u64).wrapping_shl(32))
                            ^ (desc.template_hash as u64);
                        (fallback_id, fallback_ctx, true)
                    };

                CAPTURE_BUF.lock().push(BufferedTile {
                    incoming: IncomingTile {
                        app_id,
                        data_context_key,
                        requested_slot: insert_idx,
                        is_custom,
                    },
                    desc,
                    cloned_ctx,
                });
                return;
            }
        }

        let orig = ORIG_CREATE_ITEM.load(Ordering::Acquire);
        let orig_fn: unsafe extern "win64" fn(usize, usize, usize, u32) =
            core::mem::transmute(orig);
        orig_fn(creator, container, desc_ptr, insert_idx);
    }

    /// `UIScriptEventMgr::PushEvent(mgr, channel_hash, event_ptr)`.
    unsafe extern "win64" fn hook_event_push(mgr: usize, channel_hash: u32, event_ptr: usize) {
        let orig = ORIG_EVENT_PUSH.load(Ordering::Acquire);
        let orig_fn: unsafe extern "win64" fn(usize, u32, usize) = core::mem::transmute(orig);

        if ACTIVE.load(Ordering::Acquire)
            && !DEFERRING_TO_VISE.load(Ordering::Acquire)
            && (channel_hash == CHANNEL_CELLPHONE_CI || channel_hash == CHANNEL_CELLPHONE_CS)
            && is_valid_ptr(event_ptr)
        {
            if let Some(ev) = read_mem::<UiScriptEvent>(event_ptr) {
                let on_home = ON_HOME_SCREEN.load(Ordering::Acquire);
                let mut slots = [ActiveSlotMapping::default(); MAX_TRACKED_SLOTS];
                let n = snapshot_active_slots(&mut slots);
                let mut pending = PendingLaunch {
                    active: PENDING_LAUNCH_ACTIVE.load(Ordering::Acquire),
                    visual_slot: PENDING_LAUNCH_VISUAL.load(Ordering::Relaxed),
                    real_slot: PENDING_LAUNCH_REAL.load(Ordering::Relaxed),
                    hash_param: PENDING_LAUNCH_HASH.load(Ordering::Relaxed),
                };

                let outcome = resolve_push_event(
                    ev.event_hash,
                    ev.int_param,
                    ev.hash_param,
                    on_home,
                    is_home_known_hash(ev.hash_param),
                    &slots[..n],
                    &mut pending,
                );

                if outcome.record_home_hash {
                    record_home_known_hash(ev.hash_param);
                }
                if outcome.update_focus {
                    if ev.hash_param != 0 {
                        FOCUSED_APP_ID.store(ev.hash_param, Ordering::Release);
                    }
                    if ev.int_param >= 0 {
                        FOCUSED_SLOT.store(ev.int_param, Ordering::Release);
                    }
                }

                PENDING_LAUNCH_VISUAL.store(pending.visual_slot, Ordering::Relaxed);
                PENDING_LAUNCH_REAL.store(pending.real_slot, Ordering::Relaxed);
                PENDING_LAUNCH_HASH.store(pending.hash_param, Ordering::Relaxed);
                PENDING_LAUNCH_ACTIVE.store(pending.active, Ordering::Release);

                // Mutate ONLY `+0x04` (`int_param`) in-place on the real `event_ptr`
                // (preserving all trailing fields verbatim), then restore immediately.
                if let Some(real_slot) = outcome.remap_int_param {
                    if ev.event_hash == EV_TYPE_ITEM_SELECTED
                        || ev.event_hash == EV_TYPE_APP_LAUNCHED
                    {
                        let logged = REMAP_LOG_COUNT.fetch_add(1, Ordering::Relaxed);
                        if logged < 12 {
                            viper::log!(
                                "phone-app-organizer: remapped event {:#010x} slot {} -> {} (hash={:#010x})",
                                ev.event_hash,
                                ev.int_param,
                                real_slot,
                                ev.hash_param
                            );
                        }
                    }
                    let slot_ptr = (event_ptr + core::mem::offset_of!(UiScriptEvent, int_param))
                        as *mut i32;
                    core::ptr::write_unaligned(slot_ptr, real_slot);
                    orig_fn(mgr, channel_hash, event_ptr);
                    core::ptr::write_unaligned(slot_ptr, ev.int_param);
                } else {
                    orig_fn(mgr, channel_hash, event_ptr);
                }

                ON_HOME_SCREEN.store(outcome.on_home_screen, Ordering::Release);
                return;
            }
        }

        orig_fn(mgr, channel_hash, event_ptr);
    }

    /// Installs (or chains onto) the 3 verified `1.0.2.1` phone UI hooks.
    pub fn install() -> Result<(usize, String), String> {
        if HOOKED.swap(true, Ordering::AcqRel) {
            ACTIVE.store(true, Ordering::Release);
            let st = STATE.lock();
            return Ok((st.hooks_installed, st.hook_summary.clone()));
        }

        let base = viper::hooks::game_base();
        let size = viper::hooks::game_size();
        if base == 0 || size == 0 {
            HOOKED.store(false, Ordering::Release);
            return Err(String::from("game image base unavailable"));
        }
        BASE.store(base, Ordering::Release);

        // Verify required helper function signature before installing hooks.
        if !check_bytes(base + RVA_UI_GET_CONTAINER_IFACE_ID, ENTRY_GET_CONTAINER_IFACE_ID) {
            HOOKED.store(false, Ordering::Release);
            return Err(String::from(
                "GetUIContainerInterfaceId (+0x66A3D0) signature mismatch (not 1.0.2.1)",
            ));
        }

        // Check optional live-refresh notification helpers.
        let can_notify = check_bytes(base + RVA_UI_DATAMODEL_BUILD_PATH, ENTRY_BUILD_PATH)
            && check_bytes(base + RVA_UI_DATAMODEL_NOTIFY_PROP, ENTRY_NOTIFY_PROP);
        CAN_NOTIFY.store(can_notify, Ordering::Release);

        let specs: [(&str, usize, &[u8], usize, usize, &AtomicUsize); 3] = [
            (
                "OnFullRefresh",
                RVA_UI_ITEM_CREATOR_FULL_REFRESH,
                ENTRY_FULL_REFRESH,
                STEAL_FULL_REFRESH,
                hook_full_refresh as *const () as usize,
                &ORIG_FULL_REFRESH,
            ),
            (
                "CreateAndInsertUIItem",
                RVA_UI_ITEM_CREATOR_CREATE_ITEM,
                ENTRY_CREATE_ITEM,
                STEAL_CREATE_ITEM,
                hook_create_item as *const () as usize,
                &ORIG_CREATE_ITEM,
            ),
            (
                "PushEvent",
                RVA_UI_SCRIPT_EVENT_PUSH,
                ENTRY_EVENT_PUSH,
                STEAL_EVENT_PUSH,
                hook_event_push as *const () as usize,
                &ORIG_EVENT_PUSH,
            ),
        ];

        let mut installed = 0usize;
        let mut parts: Vec<String> = Vec::new();

        for (name, rva, entry, steal, hook_addr, orig) in specs {
            match unsafe { detour_or_chain(base, size, rva, entry, steal, hook_addr, orig) } {
                Ok(DetourOutcome::Detoured) => {
                    installed += 1;
                    parts.push(format!("{name}:ok"));
                    viper::log!("phone-app-organizer: {name} (+{rva:#x}) detoured");
                }
                Ok(DetourOutcome::Chained) => {
                    installed += 1;
                    parts.push(format!("{name}:chained"));
                    viper::log!(
                        "phone-app-organizer: {name} (+{rva:#x}) chained onto existing detour"
                    );
                }
                Err(e) => {
                    parts.push(format!("{name}:err"));
                    viper::log!("phone-app-organizer: {name} (+{rva:#x}) failed: {e}");
                }
            }
        }

        let vise = detect_vise_core();
        if vise {
            parts.push(String::from("vise:detected"));
        }
        parts.push(if can_notify {
            String::from("notify:ok")
        } else {
            String::from("notify:off")
        });
        let summary = parts.join(", ");
        {
            let mut st = STATE.lock();
            st.hooks_installed = installed;
            st.hook_summary = summary.clone();
        }
        ACTIVE.store(installed > 0, Ordering::Release);
        Ok((installed, summary))
    }

    /// Requests a live refresh of `UiHomeScreenApp._homeScreenDynamicAppList` when
    /// `UIDataModelMgr` is ready. Returns `true` if a notification was dispatched.
    pub fn trigger_home_refresh() -> bool {
        if !CAN_NOTIFY.load(Ordering::Acquire) {
            if !LOGGED_NOTIFY_ERR.swap(true, Ordering::AcqRel) {
                viper::log!("phone-app-organizer: trigger_home_refresh skipped (CAN_NOTIFY=false)");
            }
            return false;
        }
        let b = BASE.load(Ordering::Acquire);
        if b == 0 {
            return false;
        }
        let Some(ui_mgr) = read_mem::<usize>(b + RVA_UI_DATAMODEL_MGR_PTR) else {
            if !LOGGED_NOTIFY_ERR.swap(true, Ordering::AcqRel) {
                viper::log!("phone-app-organizer: trigger_home_refresh skipped (ui_mgr unreadable)");
            }
            return false;
        };
        if !is_valid_ptr(ui_mgr) || read_mem::<u8>(ui_mgr + 0x82B10) != Some(1) {
            if !LOGGED_NOTIFY_ERR.swap(true, Ordering::AcqRel) {
                viper::log!(
                    "phone-app-organizer: trigger_home_refresh skipped (ui_mgr={:#x}, ready={:?})",
                    ui_mgr,
                    read_mem::<u8>(ui_mgr + 0x82B10)
                );
            }
            return false;
        }
        let path = [HASH_UI_HOMESCREEN_APP, HASH_HOMESCREEN_DYNAMIC_APP_LIST];
        let mut pair = [0u32; 2];
        unsafe {
            let build_path: unsafe extern "win64" fn(*mut [u32; 2], *const u32, usize) =
                core::mem::transmute(b + RVA_UI_DATAMODEL_BUILD_PATH);
            build_path(&mut pair, path.as_ptr(), path.len());
            let notify: unsafe extern "win64" fn(usize, *const [u32; 2]) =
                core::mem::transmute(b + RVA_UI_DATAMODEL_NOTIFY_PROP);
            notify(ui_mgr, &pair);
        }
        true
    }
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;

    pub fn install() -> Result<(usize, String), String> {
        Err(String::from("phone hooks require Windows x86_64"))
    }

    pub fn trigger_home_refresh() -> bool {
        false
    }
}

pub use imp::{install, trigger_home_refresh};
