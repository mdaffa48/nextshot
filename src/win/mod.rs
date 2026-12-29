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
unsafe fn preferred() -> usize {
    let mut n = 0u32;
    if RegGetValueW(
        HKEY_CURRENT_USER,
        KEY,
        w!("Hotkey"),
        RRF_RT_REG_DWORD,
        null_mut(),
        (&mut n as *mut u32).cast(),
        &mut 4,
    ) == 0
        && (n as usize) < KEYS.len()
    {
        n as usize
    } else {
        0
    }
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
unsafe fn register(hwnd: HWND, i: usize) -> bool {
    if i == 0 {
        let hook = SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(print_screen),
            GetModuleHandleW(null()),
            0,
        );
        PRINT_HOOK.set(hook);
        return !hook.is_null();
    }
    let (mods, key, _) = KEYS[i];
    RegisterHotKey(hwnd, i as i32 + 1, mods | MOD_NOREPEAT, key) != 0
}
unsafe fn unregister(hwnd: HWND, i: usize) {
    if i == 0 {
        UnhookWindowsHookEx(PRINT_HOOK.replace(null_mut()));
        PRINT_DOWN.set(false);
    } else {
        UnregisterHotKey(hwnd, i as i32 + 1);
    }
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
    active: &mut Option<usize>,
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
    for (i, (_, _, name)) in KEYS.iter().enumerate() {
        menu_item(menu, i + 10, name, *active == Some(i))
    }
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
        10..=14 => {
            let index = id as usize - 10;
            if *active != Some(index) && !register(hwnd, index) {
                warn(owner,"Shortcut in use. Turn off the Windows Print Screen shortcut in Accessibility → Keyboard or select another shortcut.");
            } else {
                if let Some(old) = *active {
                    if old != index {
                        unregister(hwnd, old);
                    }
                }
                *active = Some(index);
                let v = index as u32;
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    KEY,
                    w!("Hotkey"),
                    REG_DWORD,
                    (&v as *const u32).cast(),
                    4,
                );
                tray(hwnd, NIM_MODIFY, *active);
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
    let want = preferred();
    let mut active = std::iter::once(want)
        .chain(1..KEYS.len())
        .find(|&i| register(hwnd, i));
    let copy_registered = RegisterHotKey(
        hwnd,
        COPY_SCREEN,
        MOD_SHIFT | MOD_NOREPEAT,
        VK_SNAPSHOT as u32,
    ) != 0;

    tray(hwnd, NIM_ADD, active);
    if active != Some(want) {
        let alt = active.map(|i| KEYS[i].2).unwrap_or("the tray icon");
        warn(hwnd,&format!("{} is in use. Use {} for now. To free Print Screen, turn off its shortcut in Windows Settings → Accessibility → Keyboard and sign out, then back in.",KEYS[want].2,alt));
    }
    if !copy_registered {
        warn(
            hwnd,
            "Shift + Print Screen is in use. Choose Copy full screen from the tray menu instead.",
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
                tray(hwnd, NIM_ADD, active);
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
            WM_HOTKEY if msg.wParam == COPY_SCREEN as usize => action = Action::CopyScreen,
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
                    match menu(hwnd, overlay, &mut active, release.is_some()) {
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
        if action == Action::Settings && menu(hwnd, overlay, &mut active, false) == 3 {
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
    tray(hwnd, NIM_DELETE, active);
    if let Some(i) = active {
        unregister(hwnd, i);
    }
    if copy_registered {
        UnregisterHotKey(hwnd, COPY_SCREEN);
    }
    DestroyWindow(hwnd);
}
