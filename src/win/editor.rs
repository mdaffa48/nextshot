use super::*;
use Tool::*;
const TOOLS: [Tool; 6] = [Move, Pen, Arrow, Rect, Fill, Text];
const STEP: i32 = 40;
const BUTTONS: [i32; 6] = [40, 40, 44, 88, 90, 40];
const CENTER: u32 = DT_SINGLELINE | DT_CENTER | DT_VCENTER;
const HINT_BG: u32 = 0x2b221e;
const KEY_INK: u32 = 0xd8f16a;
enum Drag {
    Crop(Area, Option<usize>),
    All(Area),
    One(usize, P, Area),
    Draw(Mark),
}
struct Input {
    window: HWND,
    font: HFONT,
    index: Option<usize>,
    mark: Mark,
}
impl Drop for Input {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
            DeleteObject(self.font);
        }
    }
}
pub struct Editor {
    hwnd: HWND,
    screen: Area,
    src: Surface,
    back: Surface,
    doc: Document,
    tool: Tool,
    color: u32,
    stroke: i32,
    fontsize: i32,
    selected: Option<usize>,
    input: Option<Input>,
    drag: Option<Drag>,
    start: P,
    pointer: P,
}
impl Editor {
    pub unsafe fn start(hwnd: HWND) -> Option<Self> {
        let (src, area) = Surface::snapshot()?;
        let back = Surface::new(src.dc, area.w(), area.h().min(STRIP_HEIGHT))?;
        let ed = Self {
            hwnd,
            screen: Area::xy(0, 0, area.w(), area.h()),
            src,
            back,
            doc: Document::default(),
            tool: Move,
            color: 0x4536ff,
            stroke: 4,
            fontsize: 26,
            selected: None,
            input: None,
            drag: None,
            start: P(0, 0),
            pointer: P(0, 0),
        };
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            area.0 .0,
            area.0 .1,
            area.w(),
            area.h(),
            SWP_SHOWWINDOW,
        );
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        Some(ed)
    }
    fn ready(&self) -> bool {
        self.doc.crop.w() > 0 && self.doc.crop.h() > 0
    }
    fn buttons(&self) -> [(usize, Area); 14] {
        let r = self.doc.crop;
        let w = self.screen.w();
        let h = self.screen.h();
        let x = if r.1 .0 + 60 <= w {
            r.1 .0 + 12
        } else if r.0 .0 >= 60 {
            r.0 .0 - 60
        } else {
            w - 56
        };
        let y = r.0 .1.min(h - 340).max(4);
        let mut result = [(0, Area::default()); 14];
        for (i, button) in result[..8].iter_mut().enumerate() {
            *button = (i, Area::xy(x + 4, y + 4 + i as i32 * STEP, STEP, STEP));
        }
        let length = BUTTONS.iter().sum::<i32>();
        let mut ax = (r.1 .0 - length).clamp(6, (w - length - 6).max(6));
        let ay = if r.1 .1 + 60 <= h {
            r.1 .1 + 12
        } else if r.0 .1 > 60 {
            r.0 .1 - 56
        } else {
            h - 54
        };
        if ay < y + 340 && ay + 48 > y && ax < x + 52 && ax + length > x - 4 {
            ax = if x >= length + 16 {
                x - length - 12
            } else {
                x + 60
            };
        }
        for (i, width) in BUTTONS.into_iter().enumerate() {
            result[i + 8] = (i + 8, Area::xy(ax, ay, width, STEP));
            ax += width
        }
        result
    }
    fn button(&self, p: P) -> Option<usize> {
        self.buttons()
            .into_iter()
            .find(|(_, r)| r.has(p))
            .map(|(i, _)| i)
    }
    fn handle(&self, p: P) -> Option<usize> {
        self.doc
            .crop
            .handles()
            .iter()
            .position(|&a| (a.0 - p.0).abs() <= 6 && (a.1 - p.1).abs() <= 6)
    }
    fn pick(&self, p: P) -> Option<usize> {
        if matches!(self.tool, Move | Text) {
            self.doc.pick(p, self.tool == Text)
        } else {
            None
        }
    }
    unsafe fn toolbar(&self, dc: HDC, band: Area) {
        let buttons = self.buttons();
        for (a, b) in [(0, 7), (8, 13)] {
            let bounds = Area(buttons[a].1 .0, buttons[b].1 .1).inset(-4);
            if band.intersects(bounds) {
                panel(dc, bounds, DARK, 18)
            }
        }
        for (i, r) in buttons {
            if !band.intersects(r) {
                continue;
            }
            let selected = i < 6 && TOOLS[i] == self.tool;
            if selected || i == 12 {
                panel(dc, r.inset(2), ACTIVE, 13)
            } else if r.has(self.pointer) {
                panel(dc, r.inset(2), 0x453c38, 13)
            }
            let P(x, y) = r.0 + P(20, 20);
            let sym = |pts: &[P]| line(dc, P(x, y), pts, WHITE, 2);
            match i {
                0 => {
                    for (u, v) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        sym(&[P(0, 0), P(u * 10, v * 10)]);
                        sym(&[
                            P(6 * u + 4 * v, 6 * v + 4 * u),
                            P(10 * u, 10 * v),
                            P(6 * u - 4 * v, 6 * v - 4 * u),
                        ]);
                    }
                }
                1 => sym(&[P(-9, 9), P(-8, 4), P(5, -9), P(9, -5), P(-4, 8), P(-9, 9)]),
                2 => {
                    sym(&[P(-8, 8), P(8, -8)]);
                    sym(&[P(-4, -8), P(8, -8), P(8, 4)])
                }
                3 => outline(dc, Area::xy(x - 9, y - 7, 18, 14), WHITE, 2),
                4 => panel(dc, Area::xy(x - 9, y - 7, 18, 14), WHITE, 2),
                6 => {
                    panel(dc, r.inset(8), WHITE, 30);
                    panel(dc, r.inset(10), self.color, 26)
                }
                7 => {
                    let size = if self.tool == Text {
                        self.fontsize
                    } else {
                        self.stroke
                    };
                    label(dc, r, &format!("{} px", size), 12, WHITE, CENTER);
                }
                8 | 9 => {
                    let sign = if i == 8 { 1 } else { -1 };
                    sym(&[P(-3 * sign, -9), P(-9 * sign, -3), P(-3 * sign, 3)]);
                    sym(&[
                        P(-9 * sign, -3),
                        P(4 * sign, -3),
                        P(8 * sign, 0),
                        P(9 * sign, 7),
                    ]);
                }
                10 => {
                    for v in [-1, 1] {
                        sym(&[P(-9, v * 5), P(9, v * 5)])
                    }
                    for v in [-1, 1] {
                        panel(dc, Area::xy(x + 4 * v - 4, y - 5 * v - 4, 8, 8), WHITE, 8);
                        panel(dc, Area::xy(x + 4 * v - 2, y - 5 * v - 2, 4, 4), DARK, 4)
                    }
                }
                11 | 12 => {
                    if i == 11 {
                        outline(dc, Area::xy(x - 8, y - 7, 15, 15), WHITE, 2);
                        sym(&[P(-4, -6), P(-4, -2), P(3, -2), P(3, -6)]);
                        sym(&[P(-4, 7), P(-4, 3), P(3, 3), P(3, 7)])
                    } else {
                        outline(dc, Area::xy(x - 4, y - 4, 12, 13), WHITE, 2);
                        sym(&[P(-7, 4), P(-9, 4), P(-9, -9), P(3, -9), P(3, -7)])
                    }
                    label(
                        dc,
                        Area(r.0 + P(26, 0), r.1),
                        if i == 11 { "Save" } else { "Copy" },
                        15,
                        WHITE,
                        CENTER,
                    );
                }
                _ => {
                    label(dc, r, if i == 5 { "T" } else { "×" }, 23, WHITE, CENTER);
                }
            }
        }
    }
    unsafe fn capture_hint(&self) {
        let dc = self.back.dc;
        let prompt = "Drag to select an area";
        let instruction = label(dc, Area::default(), prompt, 15, WHITE, DT_CALCRECT).w();
        let cancel = label(dc, Area::default(), "Cancel", 14, WHITE, DT_CALCRECT).w();
        let width = 2 * (15 + 34 + 9 + 15) + 1 + instruction + cancel;
        let x = (self.screen.w() - width) / 2;
        let divider = x + 15 + 34 + 9 + instruction + 15;
        panel(dc, Area::xy(x, 28, width, 48), HINT_BG, 24);
        let drag_key = Area::xy(x + 15, 40, 34, 25);
        let esc_key = Area::xy(divider + 16, 40, 34, 25);
        for key in [drag_key, esc_key] {
            panel(dc, key, 0x6f7742, 12);
            panel(dc, key.inset(1), 0x3e3c20, 10);
        }
        let origin = drag_key.0 + P(8, 3);
        for stroke in [
            [P(5, 3), P(3, 3), P(3, 5)],
            [P(3, 12), P(3, 15), P(5, 15)],
            [P(12, 3), P(15, 3), P(15, 5)],
        ] {
            line(dc, origin, &stroke, KEY_INK, 2);
        }
        for p in [P(3, 8), P(8, 3)] {
            panel(
                dc,
                Area::xy(origin.0 + p.0 - 1, origin.1 + p.1 - 1, 2, 2),
                KEY_INK,
                2,
            );
        }
        let arrow = [P(8, 8), P(16, 11), P(12, 12), P(11, 16)].map(|p| {
            let P(x, y) = origin + p;
            POINT { x, y }
        });
        polygon(dc, &arrow, KEY_INK);
        label(
            dc,
            Area::xy(drag_key.1 .0 + 9, 28, instruction, 48),
            prompt,
            15,
            0xfcf8f6,
            CENTER,
        );
        line(dc, P(divider, 40), &[P(0, 0), P(0, 25)], 0x554b45, 1);
        label(dc, esc_key, "Esc", 12, KEY_INK, CENTER);
        label(
            dc,
            Area::xy(esc_key.1 .0 + 9, 28, cancel, 48),
            "Cancel",
            14,
            0xede6e2,
            CENTER,
        );
    }
    unsafe fn size_tag(&self, y: i32) {
        let dc = self.back.dc;
        let r = self.doc.crop;
        let dimensions = format!("{} × {}", r.w(), r.h());
        let text = label(dc, Area::default(), &dimensions, 14, WHITE, DT_CALCRECT).w();
        let width = 11 + 16 + 8 + text + 8 + 14 + 11;
        let x = r.0 .0.min(self.screen.w() - width - 6).max(0);
        panel(dc, Area::xy(x, y, width, 32), HINT_BG, 16);
        let origin = P(x + 11, y + 8);
        line(dc, origin, &[P(9, 3), P(13, 3), P(13, 7)], MINT, 2);
        line(dc, origin, &[P(3, 9), P(3, 13), P(7, 13)], MINT, 2);
        line(dc, origin, &[P(3, 13), P(13, 3)], MINT, 2);
        label(
            dc,
            Area::xy(x + 35, y, text, 32),
            &dimensions,
            14,
            0xfcf8f6,
            CENTER,
        );
        label(
            dc,
            Area::xy(x + 43 + text, y, 14, 32),
            "px",
            12,
            0xd9cfc9,
            CENTER,
        );
    }
    pub unsafe fn paint(&self) {
        let dc = self.back.dc;
        let w = self.screen.w();
        let h = self.screen.h();
        let dest = GetDC(self.hwnd);
        if dest.is_null() {
            return;
        }
        // Keep annotation coordinates in desktop space. GDI clips to the
        // scratch bitmap and only the valid rows of the last strip are copied.
        let focus = if self.input.is_none() {
            self.pick(self.pointer)
                .or(self.selected)
                .map(|i| self.doc.marks[i].bounds().inset(-4))
        } else {
            None
        };
        for y in (0..h).step_by(STRIP_HEIGHT as usize) {
            let height = STRIP_HEIGHT.min(h - y);
            SetViewportOrgEx(dc, 0, -y, null_mut());
            self.paint_strip(Area::xy(0, y, w, height), focus);
            BitBlt(dest, 0, y, w, height, dc, 0, y, SRCCOPY);
        }
        SetViewportOrgEx(dc, 0, 0, null_mut());
        ReleaseDC(self.hwnd, dest);
    }
    unsafe fn paint_strip(&self, band: Area, focus: Option<Area>) {
        let dc = self.back.dc;
        let w = band.w();
        let y = band.0 .1;
        let h = band.h();
        let r = self.doc.crop;
        PatBlt(dc, 0, y, w, h, BLACKNESS);
        GdiAlphaBlend(
            dc,
            0,
            y,
            w,
            h,
            self.src.dc,
            0,
            y,
            w,
            h,
            BLENDFUNCTION {
                BlendOp: 0,
                BlendFlags: 0,
                SourceConstantAlpha: 106,
                AlphaFormat: 0,
            },
        );
        if self.ready() {
            if band.intersects(r) {
                let top = y.max(r.0 .1);
                let rows = (y + h).min(r.1 .1) - top;
                BitBlt(
                    dc,
                    r.0 .0,
                    top,
                    r.w(),
                    rows,
                    self.src.dc,
                    r.0 .0,
                    top,
                    SRCCOPY,
                );
                let state = SaveDC(dc);
                IntersectClipRect(dc, r.0 .0, top, r.1 .0, top + rows);
                for (i, m) in self.doc.marks.iter().enumerate() {
                    if self.input.as_ref().and_then(|a| a.index) != Some(i)
                        && band.intersects(m.bounds().inset(-2))
                    {
                        draw(dc, m)
                    }
                }
                if let Some(Drag::Draw(m)) = &self.drag {
                    draw(dc, m)
                }
                if let Some(bounds) = focus {
                    DrawFocusRect(dc, &rect(bounds));
                }
                RestoreDC(dc, state);
            }
            if band.intersects(r.inset(-6)) {
                outline(dc, r.inset(-1), WHITE, 2);
                for P(x, y) in r.handles() {
                    panel(dc, Area::xy(x - 5, y - 5, 10, 10), WHITE, 12)
                }
            }
            let y = if r.0 .1 > 48 {
                r.0 .1 - 43
            } else {
                r.0 .1 + 10
            };
            if band.intersects(Area::xy(0, y, w, 32)) {
                self.size_tag(y);
            }
            if !matches!(self.drag, Some(Drag::Crop(..))) {
                self.toolbar(dc, band)
            }
        } else if band.intersects(Area::xy(0, 28, w, 48)) {
            self.capture_hint();
        }
    }
    unsafe fn edit(&mut self, p: P) {
        let mark = self
            .selected
            .map(|i| self.doc.marks[i].clone())
            .unwrap_or_else(|| Mark::new(Text, p, self.color, self.fontsize));
        self.color = mark.color;
        self.fontsize = mark.size;
        let window = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            w!("EDIT"),
            wide(&mark.text).as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | ES_MULTILINE as u32
                | ES_AUTOHSCROLL as u32
                | ES_AUTOVSCROLL as u32,
            mark.a.0 - 3,
            mark.a.1 - 3,
            (self.screen.w() - mark.a.0).min((mark.bounds().w() + 100).max(240)),
            (self.fontsize * 3).max(mark.bounds().h() + 12),
            self.hwnd,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if window.is_null() {
            warn(self.hwnd, "Cannot open text editor.");
            return;
        }
        let f = font(mark.size);
        SendMessageW(window, WM_SETFONT, f as usize, 1);
        SetFocus(window);
        SendMessageW(window, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
        self.input = Some(Input {
            window,
            font: f,
            index: self.selected,
            mark,
        });
    }
    unsafe fn finish(&mut self, cancel: bool) {
        let Some(mut input) = self.input.take() else {
            return;
        };
        if !cancel {
            let mut t = vec![0u16; GetWindowTextLengthW(input.window) as usize + 1];
            let n = GetWindowTextW(input.window, t.as_mut_ptr(), t.len() as i32);
            input.mark.text = String::from_utf16_lossy(&t[..n as usize]);
            measure(self.back.dc, &mut input.mark);
            if input.mark.text.trim().is_empty() {
                if let Some(i) = input.index {
                    self.doc.delete(i)
                }
                self.selected = None;
            } else if let Some(i) = input.index {
                self.doc.replace(i, input.mark.clone())
            } else {
                self.selected = Some(self.doc.marks.len());
                self.doc.add(input.mark.clone())
            }
        }
        drop(input);
        SetFocus(self.hwnd);
    }
    fn set_tool(&mut self, t: Tool) {
        self.tool = t;
        if t != Move
            && !(t == Text
                && self
                    .selected
                    .is_some_and(|i| self.doc.marks[i].tool == Text))
        {
            self.selected = None
        }
    }
    unsafe fn action(&mut self, i: usize) -> Action {
        match i {
            0..=5 => self.set_tool(TOOLS[i]),
            6 | 7 => {
                if i == 6 {
                    match choose_color(self.hwnd, self.color) {
                        Ok(Some(c)) => self.color = c,
                        Ok(None) => return Action::None,
                        Err(s) => {
                            warn(self.hwnd, s);
                            return Action::None;
                        }
                    }
                } else {
                    let sizes = if self.tool == Text {
                        [14, 18, 22, 26, 34, 48, 64]
                    } else {
                        [1, 2, 4, 6, 8, 12, 16]
                    };
                    let current = if self.tool == Text {
                        &mut self.fontsize
                    } else {
                        &mut self.stroke
                    };
                    let menu = CreatePopupMenu();
                    for n in sizes {
                        menu_item(menu, n as usize, &format!("{} px", n), *current == n)
                    }
                    let n = popup(self.hwnd, menu);
                    if n == 0 {
                        return Action::None;
                    }
                    *current = n;
                }
                if let Some(j) = self.selected {
                    let mut m = self.doc.marks[j].clone();
                    if i == 6 {
                        m.color = self.color
                    } else if m.tool == Text && self.tool == Text {
                        m.size = self.fontsize;
                        measure(self.back.dc, &mut m)
                    } else if m.tool != Text {
                        m.size = self.stroke
                    }
                    self.doc.replace(j, m);
                }
            }
            8 | 9 => {
                self.selected = None;
                self.doc.history(i == 9)
            }
            10 => return Action::Settings,
            11 | 12 => {
                if self.ready() {
                    match export(self.hwnd, &self.src, &self.doc, i == 11) {
                        Ok(true) => return Action::Exit,
                        Ok(false) => (),
                        Err(s) => warn(self.hwnd, s),
                    }
                }
            }
            13 => return Action::Exit,
            _ => (),
        }
        Action::None
    }
    unsafe fn down(&mut self, p: P) -> Action {
        self.finish(false);
        self.start = p;
        if self.ready() {
            if let Some(i) = self.button(p) {
                return self.action(i);
            }
        }
        self.selected = None;
        let r = self.doc.crop;
        let handle = if self.ready() { self.handle(p) } else { None };
        let drag = if handle.is_some() || !r.has(p) {
            if handle.is_none() {
                self.doc.crop = Area(p, p)
            }
            Drag::Crop(r, handle)
        } else if self.tool == Move {
            self.selected = self.pick(p);
            if let Some(i) = self.selected {
                let m = &self.doc.marks[i];
                self.color = m.color;
                if m.tool == Text {
                    self.fontsize = m.size
                } else {
                    self.stroke = m.size
                }
                Drag::One(i, m.a, m.bounds())
            } else {
                Drag::All(r)
            }
        } else if self.tool == Text {
            self.selected = self.pick(p);
            self.edit(p);
            return Action::None;
        } else {
            Drag::Draw(Mark::new(self.tool, p, self.color, self.stroke))
        };
        self.drag = Some(drag);
        SetCapture(self.hwnd);
        Action::None
    }
    unsafe fn motion(&mut self, p: P) {
        self.pointer = p;
        let d = p - self.start;
        let crop = self.doc.crop;
        match &mut self.drag {
            Some(Drag::Crop(old, index)) => {
                self.doc.crop = if let Some(i) = index {
                    old.resize(*i, p)
                } else {
                    Area::new(self.start, p)
                }
            }
            Some(Drag::Draw(m)) => m.extend(crop.limit(p)),
            Some(Drag::All(old)) => self
                .doc
                .shift(old.0 + old.constrain(d, self.screen) - crop.0),
            Some(Drag::One(i, origin, bounds)) => {
                let m = &mut self.doc.marks[*i];
                m.shift(*origin + bounds.constrain(d, crop) - m.a)
            }
            None => {
                let cursor = if !self.ready() {
                    IDC_CROSS
                } else if self.button(p).is_some() {
                    IDC_HAND
                } else if let Some(i) = self.handle(p) {
                    [IDC_SIZENWSE, IDC_SIZENS, IDC_SIZENESW, IDC_SIZEWE][i % 4]
                } else if !crop.has(p) {
                    IDC_CROSS
                } else if self.tool == Move {
                    if self.pick(p).is_some() {
                        IDC_HAND
                    } else {
                        IDC_SIZEALL
                    }
                } else if self.tool == Text {
                    IDC_IBEAM
                } else {
                    IDC_CROSS
                };
                SetCursor(LoadCursorW(null_mut(), cursor));
            }
        }
    }
    unsafe fn release(&mut self, cancel: bool) {
        let Some(drag) = self.drag.take() else { return };
        ReleaseCapture();
        let r = self.doc.crop;
        match drag {
            Drag::Crop(old, _) => {
                if cancel || !self.ready() {
                    self.doc.crop = old
                } else if old.w() > 0 && old != r {
                    self.doc.record(Change::Crop(old))
                }
            }
            Drag::Draw(m) => {
                if !cancel && (m.a != m.b || m.tool == Pen) {
                    self.doc.add(m)
                }
            }
            Drag::All(old) => {
                if cancel {
                    self.doc.shift(old.0 - r.0)
                } else if old != r {
                    self.doc.record(Change::MoveAll(old.0 - r.0))
                }
            }
            Drag::One(i, origin, _) => self.doc.finish_move(i, origin, cancel),
        }
    }
    pub unsafe fn event(&mut self, msg: &MSG) -> Option<Action> {
        let key = msg.wParam as u16;
        let shift = GetKeyState(VK_SHIFT as i32) < 0;
        if self.input.is_some() && msg.message == WM_KEYDOWN {
            if key == VK_ESCAPE || (key == VK_RETURN && !shift) {
                self.finish(key == VK_ESCAPE);
                return Some(Action::None);
            }
            return None;
        }
        if msg.hwnd != self.hwnd {
            return None;
        }
        let p = self.screen.limit(P(
            msg.lParam as i16 as i32,
            (msg.lParam >> 16) as i16 as i32,
        ));
        match msg.message {
            WM_LBUTTONDOWN => return Some(self.down(p)),
            WM_MOUSEMOVE => {
                let last = self.pointer;
                self.motion(p);
                if self.drag.is_none()
                    && (!self.ready()
                        || (self.button(last) == self.button(p) && self.pick(last) == self.pick(p)))
                {
                    return None;
                }
            }
            WM_LBUTTONUP => {
                if self.drag.is_some() {
                    self.motion(p);
                    self.release(false)
                }
            }
            WM_RBUTTONUP => return Some(Action::Exit),
            WM_KEYDOWN => {
                if key == VK_ESCAPE {
                    if self.drag.is_some() {
                        self.release(true)
                    } else if self.selected.take().is_none() {
                        return Some(Action::Exit);
                    }
                } else if self.drag.is_none() && self.ready() {
                    if GetKeyState(VK_CONTROL as i32) < 0 {
                        return Some(self.action(match key {
                            90 => 8,
                            89 => 9,
                            83 => 11,
                            67 => 12,
                            _ => return None,
                        }));
                    }
                    match key {
                        VK_RETURN => return Some(self.action(12)),
                        VK_DELETE => {
                            if let Some(i) = self.selected.take() {
                                self.doc.delete(i)
                            }
                        }
                        VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN => {
                            if let Some(i) = self.selected {
                                let n = if shift { 10 } else { 1 };
                                let d = match key {
                                    VK_LEFT => P(-n, 0),
                                    VK_RIGHT => P(n, 0),
                                    VK_UP => P(0, -n),
                                    _ => P(0, n),
                                };
                                self.doc.nudge(i, d);
                            }
                        }
                        86 => self.set_tool(Move),
                        80 => self.set_tool(Pen),
                        65 => self.set_tool(Arrow),
                        82 => self.set_tool(Rect),
                        70 => self.set_tool(Fill),
                        84 => self.set_tool(Text),
                        _ => return None,
                    }
                }
            }
            _ => return None,
        }
        Some(Action::None)
    }
}
