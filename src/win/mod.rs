use crate::model::*;
use std::{
    cell::Cell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut, without_provenance},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{DataExchange::*, LibraryLoader::*, Registry::*, Threading::GetCurrentThreadId},
        UI::{
            Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
};
mod graphics;
mod update;
use graphics::*;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
mod editor;
use editor::Editor;
#[derive(Clone, Copy, PartialEq)]
enum Action {
    None,
    Capture,
    CopyScreen,
    Exit,
    Settings,
}
const TRAY: u32 = WM_APP + 1;
const TRAY_EVENT: u32 = WM_APP + 4;
const REFRESH: u32 = WM_APP + 5;
const STOP: u32 = WM_APP + 2;
const CANCEL: u32 = WM_APP + 3;
const UPDATE_FAILED: u32 = WM_APP + 6;
const COPY_SCREEN: i32 = 100;
const AREA_FIRST: i32 = 10;
const AREA_LAST: i32 = AREA_FIRST + KEYS.len() as i32 - 1;
const FULL_FIRST: i32 = 20;
const FULL_LAST: i32 = FULL_FIRST + FULL_KEYS.len() as i32 - 1;
const AREA_PREF: *const u16 = w!("Hotkey");
const FULL_PREF: *const u16 = w!("FullScreenHotkey");
const APP_ICON: *const u16 = without_provenance(1);
const CLASS: *const u16 = w!("nextshot.TrayWindow.1");
const KEY: *const u16 = w!("Software\\nextshot");
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const KEYS: [(u32, u32, &str); 5] = [
    (0, VK_SNAPSHOT as u32, "Print Screen"),
    (MOD_CONTROL | MOD_SHIFT, 0x34, "Ctrl + Shift + 4"),
    (MOD_CONTROL | MOD_SHIFT, 0x58, "Ctrl + Shift + X"),
    (MOD_CONTROL | MOD_ALT, 0x53, "Ctrl + Alt + S"),
    (0, VK_F8 as u32, "F8"),
];
const FULL_KEYS: [(u32, u32, &str); 2] = [
    (MOD_CONTROL, VK_SNAPSHOT as u32, "Ctrl + Print Screen"),
    (MOD_SHIFT, VK_SNAPSHOT as u32, "Shift + Print Screen"),
];
struct Shortcuts {
    area: Option<usize>,
    full: Option<usize>,
}
unsafe fn warn(hwnd: HWND, s: &str) {
    MessageBoxW(
        hwnd,
        wide(s).as_ptr(),
        w!("nextshot"),
        MB_OK | MB_ICONWARNING | MB_TOPMOST,
    );
}
unsafe fn menu_item(menu: HMENU, id: usize, s: &str, checked: bool) {
    AppendMenuW(
        menu,
        if checked { MF_CHECKED } else { MF_STRING },
        id,
        wide(s).as_ptr(),
    );
}
unsafe fn popup(hwnd: HWND, menu: HMENU) -> i32 {
    let mut p = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    id
}
unsafe fn auto_start() -> bool {
    RegGetValueW(
        HKEY_CURRENT_USER,
        RUN,
        w!("nextshot"),
        RRF_RT_REG_SZ,
        null_mut(),
        null_mut(),
        null_mut(),
    ) == 0
}
unsafe fn toggle_start(hwnd: HWND) {
    let err = if auto_start() {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("nextshot"))
    } else {
        use std::os::windows::ffi::OsStrExt;
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let path: Vec<u16> = std::iter::once(34)
            .chain(exe.as_os_str().encode_wide())
            .chain([34, 0])
            .collect();
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("nextshot"),
            REG_SZ,
            path.as_ptr().cast(),
            (path.len() * 2) as u32,
        )
    };
    if err != 0 {
        warn(hwnd, "Could not update the sign-in setting.")
    }
}
unsafe fn preferred(value: *const u16, count: usize) -> usize {
    let mut n = 0u32;
    if RegGetValueW(
        HKEY_CURRENT_USER,
        KEY,
        value,
        RRF_RT_REG_DWORD,
        null_mut(),
        (&mut n as *mut u32).cast(),
        &mut 4,
    ) == 0
        && (n as usize) < count
    {
        n as usize
    } else {
        0
    }
}
unsafe fn save_shortcut(owner: HWND, value: *const u16, index: usize) -> bool {
    let n = index as u32;
    if RegSetKeyValueW(
        HKEY_CURRENT_USER,
        KEY,
        value,
        REG_DWORD,
        (&n as *const u32).cast(),
        4,
    ) != 0
    {
        warn(
            owner,
            "Could not save the shortcut. The previous shortcut is still active.",
        );
        return false;
    }
    true
}
thread_local! {
    static PRINT_HOOK: Cell<HHOOK> = const { Cell::new(null_mut()) };
    static PRINT_DOWN: Cell<bool> = const { Cell::new(false) };
}
unsafe extern "system" fn print_screen(code: i32, wp: usize, lp: isize) -> isize {
    if code == HC_ACTION as i32 && (*(lp as *const KBDLLHOOKSTRUCT)).vkCode == VK_SNAPSHOT as u32 {
        match wp as u32 {
            WM_KEYUP | WM_SYSKEYUP if PRINT_DOWN.replace(false) => return 1,
            WM_KEYDOWN if PRINT_DOWN.get() => return 1,
            WM_KEYDOWN
                if [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
                    .iter()
                    .all(|&key| GetAsyncKeyState(key as i32) >= 0) =>
            {
                PRINT_DOWN.set(true);
                PostThreadMessageW(GetCurrentThreadId(), WM_HOTKEY, 0, 0);
                return 1;
            }
            _ => (),
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}
unsafe fn register(hwnd: HWND, id: i32, (mods, key, _): (u32, u32, &str)) -> bool {
    if id == AREA_FIRST {
        let hook = SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(print_screen),
            GetModuleHandleW(null()),
            0,
        );
        PRINT_HOOK.set(hook);
        return !hook.is_null();
    }
    RegisterHotKey(hwnd, id, mods | MOD_NOREPEAT, key) != 0
}
unsafe fn unregister(hwnd: HWND, id: i32) {
    if id == AREA_FIRST {
        UnhookWindowsHookEx(PRINT_HOOK.replace(null_mut()));
        PRINT_DOWN.set(false);
    } else {
        UnregisterHotKey(hwnd, id);
    }
}
unsafe fn shortcut_menu(
    menu: HMENU,
    name: &str,
    base: i32,
    keys: &[(u32, u32, &str)],
    active: Option<usize>,
) {
    let choices = CreatePopupMenu();
    for (i, (_, _, label)) in keys.iter().enumerate() {
        menu_item(choices, base as usize + i, label, active == Some(i));
    }
    AppendMenuW(menu, MF_POPUP, choices as usize, wide(name).as_ptr());
}
unsafe fn tray(hwnd: HWND, cmd: u32, active: Option<usize>) {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: LoadIconW(GetModuleHandleW(null()), APP_ICON),
        ..zeroed()
    };
    let tip = wide(&format!(
        "nextshot  •  {}",
        active.map(|i| KEYS[i].2).unwrap_or("Click to capture")
    ));
    data.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(cmd, &data);
}
unsafe fn menu(
    hwnd: HWND,
    overlay: HWND,
    shortcuts: &mut Shortcuts,
    update_available: bool,
) -> i32 {
    let editing = !overlay.is_null();
    let owner = if editing { overlay } else { hwnd };
    let menu = CreatePopupMenu();
    if !editing {
        menu_item(menu, 1, "Capture area", false);
        menu_item(menu, COPY_SCREEN as usize, "Copy full screen", false);
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
    }
    shortcut_menu(menu, "Area shortcut", AREA_FIRST, &KEYS, shortcuts.area);
    shortcut_menu(
        menu,
        "Full-screen shortcut",
        FULL_FIRST,
        &FULL_KEYS,
        shortcuts.full,
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    menu_item(menu, 2, "Start at sign-in", auto_start());
    menu_item(menu, 3, "Windows Print Screen settings…", false);
    if !editing {
        if update_available {
            menu_item(menu, 5, "Update available", false);
        }
        menu_item(menu, 4, "Exit", false)
    }
    let id = popup(owner, menu);
    match id {
        2 => toggle_start(owner),
        3 => {
            ShellExecuteW(
                owner,
                w!("open"),
                w!("ms-settings:easeofaccess-keyboard"),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
        }
        AREA_FIRST..=AREA_LAST | FULL_FIRST..=FULL_LAST => {
            let (base, active, keys, value) = if id <= AREA_LAST {
                (AREA_FIRST, &mut shortcuts.area, KEYS.as_slice(), AREA_PREF)
            } else {
                (
                    FULL_FIRST,
                    &mut shortcuts.full,
                    FULL_KEYS.as_slice(),
                    FULL_PREF,
                )
            };
            let index = (id - base) as usize;
            let changed = *active != Some(index);
            if changed && !register(hwnd, id, keys[index]) {
                warn(owner, "Shortcut in use. Select another shortcut.");
            } else if save_shortcut(owner, value, index) {
                if let Some(old) = active.replace(index).filter(|_| changed) {
                    unregister(hwnd, base + old as i32);
                }
                tray(hwnd, NIM_MODIFY, shortcuts.area);
            } else if changed {
                unregister(hwnd, id);
            }
        }
        _ => (),
    }
    id
}
// The window procedure can be reentered by native dialogs. Keep mutable editor state
// in the outer message loop and post commands to it from synchronous callbacks.
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        TRAY => {
            if lp as u32 == WM_LBUTTONUP || lp as u32 == WM_RBUTTONUP {
                PostMessageW(hwnd, TRAY_EVENT, wp, lp);
            }
            0
        }
        m if m >= 0xc000 && m == RegisterWindowMessageW(w!("TaskbarCreated")) => {
            PostMessageW(hwnd, REFRESH, 0, 0);
            0
        }
        WM_CLOSE => {
            PostMessageW(hwnd, STOP, 0, 0);
            0
        }
        WM_DISPLAYCHANGE => {
            PostMessageW(hwnd, CANCEL, 0, 0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SETCURSOR if lp as u16 == HTCLIENT as u16 => 1,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
pub unsafe fn run() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let prior = FindWindowW(CLASS, w!("nextshot"));
    let arg = std::env::args_os().nth(1);
    if !prior.is_null() {
        PostMessageW(
            prior,
            if arg.as_deref() == Some(std::ffi::OsStr::new("--quit")) {
                STOP
            } else {
                WM_HOTKEY
            },
            0,
            0,
        );
        return;
    }
    if arg.as_deref() == Some(std::ffi::OsStr::new("--quit")) {
        return;
    }
    let module = GetModuleHandleW(null());
    let class = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: module,
        lpszClassName: CLASS,
        hIcon: LoadIconW(module, APP_ICON),
        ..zeroed()
    };
    RegisterClassW(&class);
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        CLASS,
        w!("nextshot"),
        WS_POPUP | WS_CLIPCHILDREN,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        module,
        null(),
    );
    if hwnd.is_null() {
        warn(hwnd, "Failed to initialize nextshot.");
        return;
    }
    let want = preferred(AREA_PREF, KEYS.len());
    let area = std::iter::once(want)
        .chain(1..KEYS.len())
        .find(|&i| register(hwnd, AREA_FIRST + i as i32, KEYS[i]));
    let full = preferred(FULL_PREF, FULL_KEYS.len());
    let mut shortcuts = Shortcuts {
        area,
        full: register(hwnd, FULL_FIRST + full as i32, FULL_KEYS[full]).then_some(full),
    };

    tray(hwnd, NIM_ADD, area);
    if area != Some(want) {
        let alt = area.map(|i| KEYS[i].2).unwrap_or("the tray icon");
        warn(hwnd,&format!("{} is in use. Use {} for now. To free Print Screen, turn off its shortcut in Windows Settings → Accessibility → Keyboard and sign out, then back in.",KEYS[want].2,alt));
    }
    if shortcuts.full.is_none() {
        warn(
            hwnd,
            &format!(
                "{} is in use. Choose another full-screen shortcut in the tray menu.",
                FULL_KEYS[full].2
            ),
        );
    }
    if arg.as_deref() == Some(std::ffi::OsStr::new("--capture")) {
        PostMessageW(hwnd, WM_HOTKEY, 0, 0);
    }
    let mut editor: Option<Editor> = None;
    let mut overlay: HWND = null_mut();
    let checks = update::checks();
    let mut release = None;
    let mut updating = false;
    let mut msg: MSG = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        let mut action;
        match msg.message {
            STOP if msg.hwnd == overlay => action = Action::Exit,
            STOP => break,
            REFRESH if msg.hwnd == hwnd => {
                tray(hwnd, NIM_ADD, shortcuts.area);
                continue;
            }
            CANCEL => action = Action::Exit,
            UPDATE_FAILED if updating => {
                updating = false;
                warn(
                    hwnd,
                    "Could not download, verify or start the update. Try again later.",
                );
                continue;
            }
            WM_HOTKEY if updating => continue,
            WM_HOTKEY if matches!(msg.wParam as i32, FULL_FIRST..=FULL_LAST) => {
                action = Action::CopyScreen
            }
            WM_HOTKEY => action = Action::Capture,
            TRAY_EVENT => match msg.lParam as u32 {
                WM_LBUTTONUP if !updating => action = Action::Capture,
                WM_RBUTTONUP => {
                    if updating {
                        let progress = CreatePopupMenu();
                        AppendMenuW(progress, MF_GRAYED, 0, w!("Updating…"));
                        popup(hwnd, progress);
                        continue;
                    }
                    for result in checks.try_iter() {
                        release = result;
                    }
                    match menu(hwnd, overlay, &mut shortcuts, release.is_some()) {
                        1 => action = Action::Capture,
                        COPY_SCREEN => action = Action::CopyScreen,
                        4 => break,
                        5 => {
                            if let Some(update) = release.clone() {
                                updating = true;
                                let target = hwnd as usize;
                                std::thread::spawn(move || {
                                    let message = if update.install().is_some() {
                                        STOP
                                    } else {
                                        UPDATE_FAILED
                                    };
                                    PostMessageW(target as HWND, message, 0, 0);
                                });
                            }
                            continue;
                        }
                        _ => continue,
                    }
                }
                _ => continue,
            },
            WM_PAINT if msg.hwnd == overlay => {
                ValidateRect(overlay, null());
                if let Some(ed) = &editor {
                    ed.paint()
                }
                continue;
            }
            _ => {
                if let Some(a) = editor.as_mut().and_then(|ed| ed.event(&msg)) {
                    action = a
                } else {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    continue;
                }
            }
        }
        if action == Action::CopyScreen && editor.is_none() {
            if let Err(error) = Surface::snapshot()
                .ok_or("Cannot capture the desktop.")
                .and_then(|(src, _)| src.copy_to_clipboard(hwnd))
            {
                warn(hwnd, error);
            }
            continue;
        }
        if action == Action::Capture && editor.is_none() {
            overlay = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                w!("nextshot capture"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if !overlay.is_null() {
                editor = Editor::start(overlay);
            }
            if editor.is_none() {
                action = Action::Exit;
                warn(hwnd, "Cannot capture the desktop.");
            }
        }
        if action == Action::Settings && menu(hwnd, overlay, &mut shortcuts, false) == 3 {
            action = Action::Exit
        }
        if action == Action::Exit {
            editor = None;
            if !overlay.is_null() {
                DestroyWindow(overlay);
                overlay = null_mut();
                // Finish queued GDI cleanup before blocking on the next hotkey.
                GdiFlush();
            }
        } else if editor.is_some() {
            InvalidateRect(overlay, null(), 0);
        }
    }
    drop(editor);
    if !overlay.is_null() {
        DestroyWindow(overlay);
    }
    tray(hwnd, NIM_DELETE, shortcuts.area);
    if let Some(i) = shortcuts.area {
        unregister(hwnd, AREA_FIRST + i as i32);
    }
    if let Some(i) = shortcuts.full {
        unregister(hwnd, FULL_FIRST + i as i32);
    }
    DestroyWindow(hwnd);
}
