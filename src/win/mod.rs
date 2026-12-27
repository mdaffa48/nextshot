use crate::model::*;
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{DataExchange::*, LibraryLoader::*, Registry::*},
        UI::{
            Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
};
mod graphics;
use graphics::*;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
mod editor;
use editor::{Action, Editor};
const TRAY: u32 = WM_APP + 1;
const TRAY_EVENT: u32 = WM_APP + 4;
const REFRESH: u32 = WM_APP + 5;
const STOP: u32 = WM_APP + 2;
const CANCEL: u32 = WM_APP + 3;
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
unsafe fn register(hwnd: HWND, i: usize) -> bool {
    let (mods, key, _) = KEYS[i];
    RegisterHotKey(hwnd, i as i32 + 1, mods | MOD_NOREPEAT, key) != 0
}
unsafe fn tray(hwnd: HWND, cmd: u32, active: Option<usize>) {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: LoadIconW(GetModuleHandleW(null()), 1 as *const u16),
        ..zeroed()
    };
    let tip = wide(&format!(
        "nextshot  •  {}",
        active.map(|i| KEYS[i].2).unwrap_or("Click to capture")
    ));
    data.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(cmd, &data);
}
unsafe fn menu(hwnd: HWND, active: &mut Option<usize>, editing: bool) -> i32 {
    let menu = CreatePopupMenu();
    if !editing {
        menu_item(menu, 1, "Capture area", false);
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
    }
    for (i, (_, _, name)) in KEYS.iter().enumerate() {
        menu_item(menu, i + 10, name, *active == Some(i))
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    menu_item(menu, 2, "Start at sign-in", auto_start());
    menu_item(menu, 3, "Windows Print Screen settings…", false);
    if !editing {
        menu_item(menu, 4, "Exit nextshot", false)
    }
    let id = popup(hwnd, menu);
    match id {
        2 => toggle_start(hwnd),
        3 => {
            ShellExecuteW(
                hwnd,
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
                warn(hwnd,"Shortcut in use. Turn off the Windows Print Screen shortcut in Accessibility → Keyboard or select another shortcut.");
            } else {
                if let Some(old) = *active {
                    if old != index {
                        UnregisterHotKey(hwnd, old as i32 + 1);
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
        hIcon: LoadIconW(module, 1 as *const u16),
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

    tray(hwnd, NIM_ADD, active);
    if active != Some(want) {
        let alt = active.map(|i| KEYS[i].2).unwrap_or("the tray icon");
        warn(hwnd,&format!("{} is in use. Use {} for now. To free Print Screen, turn off its shortcut in Windows Settings → Accessibility → Keyboard and sign out, then back in.",KEYS[want].2,alt));
    }
    if arg.as_deref() == Some(std::ffi::OsStr::new("--capture")) {
        PostMessageW(hwnd, WM_HOTKEY, 0, 0);
    }
    let mut editor: Option<Editor> = None;
    let mut overlay: HWND = null_mut();
    let mut msg: MSG = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        let mut capture = false;
        let mut action = Action::None;
        match msg.message {
            STOP if msg.hwnd == overlay => action = Action::Exit,
            STOP => break,
            REFRESH if msg.hwnd == hwnd => {
                tray(hwnd, NIM_ADD, active);
                continue;
            }
            CANCEL => action = Action::Exit,
            WM_HOTKEY => capture = true,
            TRAY_EVENT => match msg.lParam as u32 {
                WM_LBUTTONUP => capture = true,
                WM_RBUTTONUP => match menu(hwnd, &mut active, editor.is_some()) {
                    1 => capture = true,
                    4 => break,
                    _ => continue,
                },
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
        if capture && editor.is_none() {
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
        if action == Action::Settings && menu(overlay, &mut active, true) == 3 {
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
        UnregisterHotKey(hwnd, i as i32 + 1);
    }
    DestroyWindow(hwnd);
}
