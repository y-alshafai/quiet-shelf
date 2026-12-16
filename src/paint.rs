use std::ptr::{null, null_mut};

use quiet_shelf::{model::Rect, palette::Palette};
use windows_sys::Win32::{
    Foundation::*,
    Globalization::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

use crate::shell::{Icon, wide};

pub fn color(rgb: u32) -> u32 {
    (rgb & 0x00ff00) | ((rgb & 0xff0000) >> 16) | ((rgb & 0xff) << 16)
}
pub fn win_rect(rect: Rect) -> RECT {
    RECT {
        left: rect.x,
        top: rect.y,
        right: rect.right(),
        bottom: rect.bottom(),
    }
}
pub fn rect(rect: RECT) -> Rect {
    Rect::new(
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}
pub fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}
pub fn pixels(area: Rect, dpi: u32) -> Rect {
    let (x, y) = (scale(area.x, dpi), scale(area.y, dpi));
    Rect::new(
        x,
        y,
        scale(area.right(), dpi) - x,
        scale(area.bottom(), dpi) - y,
    )
}
pub fn dpi(hwnd: HWND) -> u32 {
    unsafe { GetDpiForWindow(hwnd).max(96) }
}

pub fn client(hwnd: HWND) -> Rect {
    let mut bounds = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut bounds);
    }
    rect(bounds)
}

pub fn bounds(hwnd: HWND) -> Rect {
    let mut bounds = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut bounds);
    }
    rect(bounds)
}

pub fn shape(hwnd: HWND, size: Rect, dpi: u32) {
    unsafe {
        let preference = DWMWCP_DONOTROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&preference as *const i32).cast(),
            4,
        );
        let non_client = DWMNCRP_DISABLED;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY as u32,
            (&non_client as *const i32).cast(),
            4,
        );
        let radius = scale(24, dpi);
        // GDI excludes the lower and right edges when it creates a rounded region.
        let region = CreateRoundRectRgn(0, 0, size.w + 1, size.h + 1, radius, radius);
        if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
    }
}

pub struct Brush(pub HBRUSH);

impl Brush {
    pub fn new(ink: u32) -> Self {
        Self(unsafe { CreateSolidBrush(color(ink)) })
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

pub struct Font(pub HFONT);

impl Font {
    pub fn new(dpi: u32, size: i32, weight: i32) -> Self {
        Self(unsafe {
            CreateFontW(
                -scale(size, dpi),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                wide("Segoe UI").as_ptr(),
            )
        })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

pub fn fill(dc: HDC, area: Rect, ink: u32) {
    let brush = Brush::new(ink);
    unsafe {
        FillRect(dc, &win_rect(area), brush.0);
    }
}

pub fn rounded(dc: HDC, area: Rect, diameter: i32, fill: u32, outline: u32) {
    let brush = Brush::new(fill);
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color(outline));
        let old_brush = SelectObject(dc, brush.0);
        let old_pen = SelectObject(dc, pen);
        RoundRect(
            dc,
            area.x,
            area.y,
            area.right(),
            area.bottom(),
            diameter,
            diameter,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        DeleteObject(pen);
    }
}

pub fn surface(dc: HDC, area: Rect, dpi: u32, palette: Palette) {
    fill(dc, area, palette.surface);
    let brush = Brush::new(palette.edge());
    let radius = scale(24, dpi);
    unsafe {
        let region = CreateRoundRectRgn(
            area.x,
            area.y,
            area.right() + 1,
            area.bottom() + 1,
            radius,
            radius,
        );
        if !region.is_null() {
            FrameRgn(dc, region, brush.0, 1, 1);
            DeleteObject(region);
        }
    }
}

pub fn line(dc: HDC, x: i32, y: i32, end_x: i32, end_y: i32, ink: u32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color(ink));
        let old = SelectObject(dc, pen);
        MoveToEx(dc, x, y, null_mut());
        LineTo(dc, end_x, end_y);
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}

pub fn text(dc: HDC, area: Rect, label: &str, font: HFONT, ink: u32, flags: u32) {
    let mut area = win_rect(area);
    let label = wide(label);
    unsafe {
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color(ink));
        DrawTextW(
            dc,
            label.as_ptr(),
            label.len() as i32 - 1,
            &mut area,
            flags | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
}

pub fn reading_order(label: &str) -> u32 {
    if label.is_ascii() {
        return 0;
    }
    let units = wide(label);
    let count = units.len() - 1;
    let mut classes = vec![0u16; count];
    if count > 0
        && unsafe {
            GetStringTypeW(
                CT_CTYPE2,
                units.as_ptr(),
                count as i32,
                classes.as_mut_ptr(),
            )
        } != 0
        && classes
            .into_iter()
            .map(u32::from)
            .find(|kind| matches!(*kind, C2_LEFTTORIGHT | C2_RIGHTTOLEFT))
            == Some(C2_RIGHTTOLEFT)
    {
        DT_RTLREADING
    } else {
        0
    }
}

pub fn paragraph(dc: HDC, area: Rect, label: &str, font: HFONT, ink: u32, rtl: bool) {
    let text = wide(label);
    let mut rest = &text[..text.len() - 1];
    unsafe {
        let saved = SaveDC(dc);
        if saved == 0 {
            return;
        }
        SelectObject(dc, font);
        SetTextColor(dc, color(ink));
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextAlign(dc, TA_TOP | TA_LEFT);
        let mut metrics = TEXTMETRICW::default();
        GetTextMetricsW(dc, &mut metrics);
        let height = (metrics.tmHeight + metrics.tmExternalLeading).max(1);
        let region = win_rect(area);
        let mut row_y = area.y;
        while !rest.is_empty() && row_y + height <= area.bottom() {
            let mut fit = 0;
            let mut size = SIZE::default();
            GetTextExtentExPointW(
                dc,
                rest.as_ptr(),
                rest.len() as i32,
                area.w,
                &mut fit,
                null_mut(),
                &mut size,
            );
            let mut count = (fit.max(1) as usize).min(rest.len());
            if count < rest.len()
                && let Some(boundary) = rest[..=count]
                    .iter()
                    .rposition(|ch| *ch == 32)
                    .filter(|index| *index > 0)
            {
                count = boundary;
            }
            let mut shaped = null_mut();
            let mut drawn = false;
            if count < rest.len() {
                let flags = SSA_GLYPHS | SSA_FALLBACK | SSA_FIT | if rtl { SSA_RTL } else { 0 };
                if ScriptStringAnalyse(
                    dc,
                    rest.as_ptr().cast(),
                    count as i32,
                    0,
                    -1,
                    flags,
                    area.w,
                    null(),
                    null(),
                    null(),
                    null(),
                    null(),
                    &mut shaped,
                ) >= 0
                {
                    drawn =
                        ScriptStringOut(shaped, area.x, row_y, ETO_CLIPPED, &region, 0, 0, 0) >= 0;
                    ScriptStringFree(&mut shaped);
                }
            }
            if !drawn {
                let mut row = win_rect(Rect::new(area.x, row_y, area.w, height));
                DrawTextW(
                    dc,
                    rest.as_ptr(),
                    count as i32,
                    &mut row,
                    DT_SINGLELINE
                        | DT_NOPREFIX
                        | if rtl {
                            DT_RTLREADING | DT_RIGHT
                        } else {
                            DT_LEFT
                        },
                );
            }
            rest = &rest[count..];
            rest = &rest[rest.iter().position(|ch| *ch != 32).unwrap_or(rest.len())..];
            row_y += height;
        }
        RestoreDC(dc, saved);
    }
}

pub fn app_icon(dc: HDC, icon: Option<&Icon>, area: Rect, dpi: u32, palette: Palette) {
    if let Some(icon) = icon {
        unsafe {
            let saved = SaveDC(dc);
            if saved != 0 {
                let radius = scale(8, dpi);
                let clip =
                    CreateRoundRectRgn(area.x, area.y, area.right(), area.bottom(), radius, radius);
                ExtSelectClipRgn(dc, clip, RGN_AND);
                DeleteObject(clip);
                let success = match icon {
                    Icon::Native(icon) => DrawIconEx(
                        dc,
                        area.x,
                        area.y,
                        *icon,
                        area.w,
                        area.h,
                        0,
                        null_mut(),
                        DI_NORMAL,
                    ),
                    Icon::Bitmap(bitmap) => {
                        let source = CreateCompatibleDC(dc);
                        let mut info = BITMAP::default();
                        if source.is_null()
                            || GetObjectW(
                                *bitmap,
                                size_of::<BITMAP>() as i32,
                                (&mut info as *mut BITMAP).cast(),
                            ) == 0
                        {
                            if !source.is_null() {
                                DeleteDC(source);
                            }
                            0
                        } else {
                            let previous = SelectObject(source, *bitmap);
                            let blend = BLENDFUNCTION {
                                BlendOp: AC_SRC_OVER as u8,
                                BlendFlags: 0,
                                SourceConstantAlpha: 255,
                                AlphaFormat: AC_SRC_ALPHA as u8,
                            };
                            let result = AlphaBlend(
                                dc,
                                area.x,
                                area.y,
                                area.w,
                                area.h,
                                source,
                                0,
                                0,
                                info.bmWidth,
                                info.bmHeight,
                                blend,
                            );
                            SelectObject(source, previous);
                            DeleteDC(source);
                            result
                        }
                    }
                };
                RestoreDC(dc, saved);
                if success != 0 {
                    return;
                }
            }
        }
    }
    rounded(dc, area, scale(9, dpi), palette.raised, palette.edge());
    let gap = (area.w / 10).max(1);
    let tile = (area.w / 5).max(1);
    let (x, y) = (
        area.x + (area.w - 2 * tile - gap) / 2,
        area.y + (area.h - 2 * tile - gap) / 2,
    );
    for row in 0..2 {
        for column in 0..2 {
            let square = Rect::new(
                x + column * (tile + gap),
                y + row * (tile + gap),
                tile,
                tile,
            );
            rounded(dc, square, gap + 1, palette.primary, palette.primary);
        }
    }
}
