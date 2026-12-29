use super::*;
use windows_sys::{
    core::GUID,
    Win32::Graphics::GdiPlus::{
        self, EncoderParameters, GdiplusStartupInput, GdiplusStartupOutput, GpBitmap, GpImage,
        Status,
    },
};

pub const WHITE: u32 = 0xffffff;
pub const DARK: u32 = 0x2b2320;
pub const ACTIVE: u32 = 0xe56e24;
pub const MINT: u32 = 0xc4e800;

// The original desktop must survive until export. Compositing only requires a
// strip of it at a time. At 32 bpp the scratch bitmap costs 512 bytes per column.
pub const STRIP_HEIGHT: i32 = 128;

pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}
impl Surface {
    pub unsafe fn new(src: HDC, w: i32, h: i32) -> Option<Self> {
        let dc = CreateCompatibleDC(src);
        if dc.is_null() {
            return None;
        }
        let bitmap = CreateCompatibleBitmap(src, w, h);
        if bitmap.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bitmap);
        if old.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return None;
        }
        SetBkMode(dc, TRANSPARENT as i32);
        Some(Self { dc, bitmap, old })
    }
    pub unsafe fn snapshot() -> Option<(Self, Area)> {
        let area = Area::xy(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        );
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let result = (|| {
            let src = Self::new(screen, area.w(), area.h())?;
            if BitBlt(
                src.dc,
                0,
                0,
                area.w(),
                area.h(),
                screen,
                area.0 .0,
                area.0 .1,
                SRCCOPY | CAPTUREBLT,
            ) == 0
            {
                return None;
            }
            Some((src, area))
        })();
        ReleaseDC(null_mut(), screen);
        result
    }
    pub unsafe fn copy_to_clipboard(mut self, hwnd: HWND) -> Result<(), &'static str> {
        self.detach();
        if OpenClipboard(hwnd) == 0 {
            return Err("Clipboard busy. Try again.");
        }
        const CF_BITMAP: u32 = 2;
        let ok = EmptyClipboard() != 0 && !SetClipboardData(CF_BITMAP, self.bitmap).is_null();
        if ok {
            self.bitmap = null_mut();
        }
        CloseClipboard();
        if !ok {
            return Err("Could not copy the image.");
        }
        Ok(())
    }
    unsafe fn detach(&mut self) {
        if !self.old.is_null() {
            SelectObject(self.dc, self.old);
            self.old = null_mut()
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            self.detach();
            DeleteDC(self.dc);
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}
pub fn rect(r: Area) -> RECT {
    RECT {
        left: r.0 .0,
        top: r.0 .1,
        right: r.1 .0,
        bottom: r.1 .1,
    }
}
pub unsafe fn font(n: i32) -> HFONT {
    CreateFontW(-n, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI"))
}
pub unsafe fn label(dc: HDC, r: Area, s: &str, n: i32, color: u32, flags: u32) -> Area {
    let h = font(n);
    let old = SelectObject(dc, h);
    SetTextColor(dc, color);
    let t = wide(s);
    let mut out = rect(r);
    DrawTextW(dc, t.as_ptr(), -1, &mut out, flags | DT_NOPREFIX);
    SelectObject(dc, old);
    DeleteObject(h);
    Area(P(out.left, out.top), P(out.right, out.bottom))
}
pub unsafe fn measure(dc: HDC, m: &mut Mark) {
    m.b = label(dc, Area(m.a, m.a), &m.text, m.size, m.color, DT_CALCRECT).1;
}
pub unsafe fn panel(dc: HDC, r: Area, c: u32, radius: i32) {
    let b = SelectObject(dc, GetStockObject(DC_BRUSH));
    let p = SelectObject(dc, GetStockObject(NULL_PEN));
    SetDCBrushColor(dc, c);
    RoundRect(dc, r.0 .0, r.0 .1, r.1 .0 + 1, r.1 .1 + 1, radius, radius);
    SelectObject(dc, p);
    SelectObject(dc, b);
}
pub unsafe fn line(dc: HDC, origin: P, pts: &[P], c: u32, n: i32) {
    let pen = CreatePen(PS_SOLID, n, c);
    let old = SelectObject(dc, pen);
    let start = pts[0] + origin;
    MoveToEx(dc, start.0, start.1, null_mut());
    for &point in &pts[1..] {
        let p = origin + point;
        LineTo(dc, p.0, p.1);
    }
    SelectObject(dc, old);
    DeleteObject(pen);
}
pub unsafe fn outline(dc: HDC, r: Area, c: u32, n: i32) {
    let P(x, y) = r.0;
    let P(a, b) = r.1;
    line(dc, P(0, 0), &[r.0, P(a, y), r.1, P(x, b), r.0], c, n);
}
pub unsafe fn polygon(dc: HDC, points: &[POINT], color: u32) {
    let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    SetDCBrushColor(dc, color);
    Polygon(dc, points.as_ptr(), points.len() as i32);
    SelectObject(dc, pen);
    SelectObject(dc, brush);
}
pub unsafe fn draw(dc: HDC, m: &Mark) {
    let (a, b, n, c) = (m.a, m.b, m.size, m.color);
    let r = Area::new(a, b);
    match m.tool {
        Tool::Move => (),
        Tool::Rect => outline(dc, r, c, n),
        Tool::Fill => {
            let brush = CreateSolidBrush(c);
            FillRect(dc, &rect(r), brush);
            DeleteObject(brush);
        }
        Tool::Pen => {
            let pen = CreatePen(PS_SOLID, n, c);
            let old = SelectObject(dc, pen);
            MoveToEx(dc, a.0, a.1, null_mut());
            for p in &m.path {
                LineTo(dc, p.0, p.1);
            }
            if m.path.is_empty() {
                panel(dc, Area::xy(a.0 - n / 2, a.1 - n / 2, n, n), c, n)
            }
            SelectObject(dc, old);
            DeleteObject(pen);
        }
        Tool::Arrow => {
            let head = m.head().map(|P(x, y)| POINT { x, y });
            let center = P((head[1].x + head[2].x) / 2, (head[1].y + head[2].y) / 2);
            line(dc, P(0, 0), &[a, center], c, n);
            polygon(dc, &head, c);
        }
        Tool::Text => {
            label(dc, r, &m.text, n, c, DT_NOCLIP);
        }
    }
}
// The tray and clipboard path need neither the common dialogs nor GDI+.
// Keep the module alive until the dialog closes or the PNG encoder shuts down.
struct Library(HMODULE);
impl Library {
    unsafe fn system(name: *const u16) -> Result<Self, &'static str> {
        let module = LoadLibraryExW(name, null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            Err("Windows graphics component unavailable.")
        } else {
            Ok(Self(module))
        }
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

// Check each dynamically loaded export's signature against windows-sys at
// compile time, without adding it to the executable's static import table.
macro_rules! bind {
    ($lib:ident, $api:ident::$func:ident, ($($arg:ty),*) -> $ret:ty) => {{
        type Signature = unsafe extern "system" fn($($arg),*) -> $ret;
        const _: Signature = $api::$func;
        let proc = GetProcAddress($lib.0, concat!(stringify!($func), "\0").as_ptr())
            .ok_or("Windows graphics function unavailable.")?;
        std::mem::transmute::<unsafe extern "system" fn()->isize, Signature>(proc)
    }};
}

pub unsafe fn choose_color(hwnd: HWND, color: u32) -> Result<Option<u32>, &'static str> {
    use windows_sys::Win32::UI::Controls::Dialogs;
    let dialogs = Library::system(w!("comdlg32.dll"))?;
    let choose = bind!(dialogs, Dialogs::ChooseColorW, (*mut CHOOSECOLORW) -> BOOL);
    let mut colors = [
        0xffffff, 0x4536ff, 0x329aff, 0x33ddff, MINT, ACTIVE, 0xe25493, 0, 0xff, 0xff00, 0xff0000,
        0, 0, 0, 0, 0,
    ];
    let mut opt = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: color,
        lpCustColors: colors.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..zeroed()
    };
    Ok((choose(&mut opt) != 0).then_some(opt.rgbResult))
}
pub unsafe fn export(
    hwnd: HWND,
    src: &Surface,
    doc: &Document,
    save: bool,
) -> Result<bool, &'static str> {
    let r = doc.crop;
    let mut name = [0u16; 1024];
    if save {
        use windows_sys::Win32::UI::Controls::Dialogs;
        let dialogs = Library::system(w!("comdlg32.dll"))?;
        let choose = bind!(dialogs, Dialogs::GetSaveFileNameW, (*mut OPENFILENAMEW) -> BOOL);
        let error = bind!(dialogs, Dialogs::CommDlgExtendedError, () -> u32);
        let file = wide("nextshot.png");
        name[..file.len()].copy_from_slice(&file);
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: hwnd,
            lpstrFile: name.as_mut_ptr(),
            nMaxFile: name.len() as u32,
            lpstrFilter: w!("PNG image\0*.png\0"),
            lpstrDefExt: w!("png"),
            Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..zeroed()
        };
        if choose(&mut dialog) == 0 {
            return if error() == 0 {
                Ok(false)
            } else {
                Err("Cannot open Save As.")
            };
        }
    }
    // Render from the unmodified desktop, excluding handles, selection and toolbars.
    let mut out = Surface::new(src.dc, r.w(), r.h()).ok_or("Cannot allocate the image.")?;
    if BitBlt(out.dc, 0, 0, r.w(), r.h(), src.dc, r.0 .0, r.0 .1, SRCCOPY) == 0 {
        return Err("Cannot copy the selected area.");
    }
    SetViewportOrgEx(out.dc, -r.0 .0, -r.0 .1, null_mut());
    for m in &doc.marks {
        draw(out.dc, m)
    }
    if save {
        out.detach();
        let encoder = Library::system(w!("gdiplus.dll"))?;
        let start = bind!(encoder, GdiPlus::GdiplusStartup, (*mut usize, *const GdiplusStartupInput, *mut GdiplusStartupOutput) -> Status);
        let stop = bind!(encoder, GdiPlus::GdiplusShutdown, (usize) -> ());
        let create = bind!(encoder, GdiPlus::GdipCreateBitmapFromHBITMAP, (HBITMAP, HPALETTE, *mut *mut GpBitmap) -> Status);
        let write = bind!(encoder, GdiPlus::GdipSaveImageToFile, (*mut GpImage, *const u16, *const GUID, *const EncoderParameters) -> Status);
        let dispose = bind!(encoder, GdiPlus::GdipDisposeImage, (*mut GpImage) -> Status);
        let mut token = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            SuppressExternalCodecs: 1,
            ..zeroed()
        };
        if start(&mut token, &input, null_mut()) != 0 {
            return Err("Windows PNG encoder unavailable.");
        }
        let png = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        let mut img = null_mut();
        let ok = create(out.bitmap, null_mut(), &mut img) == 0
            && write(img.cast(), name.as_ptr(), &png, null()) == 0;
        if !img.is_null() {
            dispose(img.cast());
        }
        stop(token);
        if !ok {
            return Err("Could not write the PNG. Choose another location.");
        }
    } else {
        out.copy_to_clipboard(hwnd)?;
    }
    Ok(true)
}
