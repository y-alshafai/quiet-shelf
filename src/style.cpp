#include "style.hpp"

#include <dwmapi.h>
#include <shellscalingapi.h>
#include <usp10.h>
#include <algorithm>

namespace shelf {
namespace {

COLORREF rgb(unsigned color) {
    return RGB(color >> 16, (color >> 8) & 255, color & 255);
}

bool personalize(const wchar_t* name, bool fallback) {
    DWORD value = 0, size = sizeof(value);
    if (RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
        name, RRF_RT_REG_DWORD, nullptr, &value, &size) != ERROR_SUCCESS)
        return fallback;
    return value != 0;
}

} // namespace

int scale(int value, UINT dpi) {
    return MulDiv(value, static_cast<int>(dpi), 96);
}

RECT centered_surface(int width, int height) {
    POINT pointer{};
    GetCursorPos(&pointer);
    const HMONITOR monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTOPRIMARY);
    MONITORINFO area{};
    area.cbSize = sizeof(area);
    GetMonitorInfoW(monitor, &area);
    UINT dpi = 96, vertical_dpi = 96;
    GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &dpi, &vertical_dpi);
    width = scale(width, dpi);
    height = scale(height, dpi);
    const int left = std::max(area.rcWork.left, (area.rcWork.left + area.rcWork.right - width) / 2);
    const int top = std::max(area.rcWork.top, (area.rcWork.top + area.rcWork.bottom - height) / 2);
    return {left, top, left + width, top + height};
}

Palette palette(Theme theme) {
    HIGHCONTRASTW contrast{sizeof(contrast), 0, nullptr};
    SystemParametersInfoW(SPI_GETHIGHCONTRAST, sizeof(contrast), &contrast, 0);
    if (contrast.dwFlags & HCF_HIGHCONTRASTON) {
        const auto window = GetSysColor(COLOR_WINDOW), text = GetSysColor(COLOR_WINDOWTEXT);
        return {window, window, GetSysColor(COLOR_BTNFACE), GetSysColor(COLOR_BTNFACE), text, text, text,
            GetSysColor(COLOR_HIGHLIGHT), GetSysColor(COLOR_GRAYTEXT),
            GetSysColor(COLOR_WINDOW), false, true, false};
    }
    const bool transparency = personalize(L"EnableTransparency", true);
    if (theme == Theme::system)
        theme = personalize(L"AppsUseLightTheme", true) ? Theme::light : Theme::dark;
    // Both palettes use the colors from Quiet Switch's ARM64 demo.
    if (theme == Theme::dark)
        return {rgb(0x2F4447), rgb(0x122A2E), rgb(0x193237), rgb(0x244249), rgb(0x38575A), rgb(0xE3F3F1),
            rgb(0xB6CECF), rgb(0x78C7AE), rgb(0xECA29E), rgb(0x122A2E), true, false, transparency};
    return {rgb(0xF9FCFC), rgb(0xF4FAF9), rgb(0xF8FCFB), rgb(0xE1F0EF), rgb(0xCFDEDC), rgb(0x182A2C),
        rgb(0x486064), rgb(0x357D60), rgb(0xAB4B4D), rgb(0xFFFFFF), false, false, transparency};
}

COLORREF mix(COLORREF first, COLORREF second, int percent) {
    const auto channel = [percent](int a, int b) { return (a * (100 - percent) + b * percent) / 100; };
    return RGB(channel(GetRValue(first), GetRValue(second)), channel(GetGValue(first), GetGValue(second)),
        channel(GetBValue(first), GetBValue(second)));
}

void background(HDC dc, RECT rect, COLORREF top, COLORREF bottom) {
    const auto vertex = [](LONG x, LONG y, COLORREF color) {
        const auto sharpen = [](BYTE channel) { return static_cast<COLOR16>(channel * 257); };
        return TRIVERTEX{x, y, sharpen(GetRValue(color)), sharpen(GetGValue(color)), sharpen(GetBValue(color)), 0};
    };
    TRIVERTEX vertices[]{vertex(rect.left, rect.top, top), vertex(rect.right, rect.bottom, bottom)};
    GRADIENT_RECT gradient{0, 1};
    if (!GradientFill(dc, vertices, 2, &gradient, 1, GRADIENT_FILL_RECT_V))
        fill(dc, rect, top);
}

void glass(HDC dc, RECT rect, const Palette& style, UINT dpi, int offset) {
    fill(dc, rect, style.bottom);
    const int height = std::max(1, scale(54, dpi));
    const int shine = std::min(static_cast<int>(rect.bottom - rect.top), height - offset);
    if (shine <= 0 || style.contrast)
        return;
    rect.bottom = rect.top + shine;
    background(dc, rect, mix(style.top, style.bottom, offset * 100 / height),
        mix(style.top, style.bottom, (offset + shine) * 100 / height));
}

void fill(HDC dc, RECT rect, COLORREF color) {
    SetDCBrushColor(dc, color);
    FillRect(dc, &rect, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
}

void rounded(HDC dc, RECT rect, int radius, COLORREF color, COLORREF edge) {
    const auto old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    const auto old_pen = SelectObject(dc, GetStockObject(DC_PEN));
    SetDCBrushColor(dc, color);
    SetDCPenColor(dc, edge);
    RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, radius, radius);
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
}

void outline(HDC dc, RECT rect, int diameter, COLORREF color) {
    const auto old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
    const auto old_pen = SelectObject(dc, GetStockObject(DC_PEN));
    SetDCPenColor(dc, color);
    RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, diameter, diameter);
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
}

void shape_window(HWND window, int width, int height, int diameter) {
    // GDI's rounded region is one pixel smaller than the supplied bounds.
    const auto region = CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter);
    if (region && !SetWindowRgn(window, region, TRUE))
        DeleteObject(region);
}

void glass_edge(HDC dc, RECT rect, int diameter, COLORREF color) {
    const auto region = CreateRoundRectRgn(rect.left, rect.top, rect.right + 1, rect.bottom + 1, diameter, diameter);
    if (region) {
        SetDCBrushColor(dc, color);
        FrameRgn(dc, region, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)), 1, 1);
        DeleteObject(region);
    }
}

void pill(HDC dc, RECT rect, const Palette& style, COLORREF base, bool focus) {
    const int diameter = rect.bottom - rect.top;
    const auto shape = CreateRoundRectRgn(rect.left, rect.top, rect.right, rect.bottom, diameter, diameter);
    if (!shape)
        return;
    const int saved = SaveDC(dc);
    if (saved) {
        ExtSelectClipRgn(dc, shape, RGN_AND);
        background(dc, rect, style.contrast ? base : mix(base, RGB(255, 255, 255), 16), base);
        RestoreDC(dc, saved);
    }
    if (focus || style.contrast) {
        SetDCBrushColor(dc, style.text);
        FrameRgn(dc, shape, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)), 1, 1);
    }
    DeleteObject(shape);
}

void switch_track(HDC dc, int x, int y, UINT dpi, const Palette& style, bool on) {
    const auto track = on ? style.mint : style.off;
    const int height = scale(16, dpi);
    rounded(dc, {x, y, x + scale(32, dpi), y + height}, height, track, track);
    const int left = x + scale(on ? 20 : 4, dpi), top = y + scale(4, dpi), dot = scale(8, dpi);
    const auto brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    const auto pen = SelectObject(dc, GetStockObject(NULL_PEN));
    SetDCBrushColor(dc, style.thumb);
    Ellipse(dc, left, top, left + dot, top + dot);
    SelectObject(dc, pen);
    SelectObject(dc, brush);
}

void close_glyph(HDC dc, RECT rect, UINT dpi, COLORREF color) {
    const int x = (rect.left + rect.right) / 2, y = (rect.top + rect.bottom) / 2;
    const int arm = scale(4, dpi);
    const auto pen = CreatePen(PS_SOLID, std::max(1, scale(1, dpi)), color);
    const auto saved = SelectObject(dc, pen);
    MoveToEx(dc, x - arm, y - arm, nullptr);
    LineTo(dc, x + arm + 1, y + arm + 1);
    MoveToEx(dc, x + arm, y - arm, nullptr);
    LineTo(dc, x - arm - 1, y + arm + 1);
    SelectObject(dc, saved);
    DeleteObject(pen);
}
void write_text(HDC dc, RECT rect, const wchar_t* text, HFONT face, COLORREF color, UINT flags) {
    const auto old_font = SelectObject(dc, face);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, color);
    DrawTextW(dc, text, -1, &rect, flags | DT_NOPREFIX);
    SelectObject(dc, old_font);
}

void write_paragraph(HDC dc, RECT rect, std::wstring_view text, HFONT face, COLORREF color, bool rtl) {
    const int saved = SaveDC(dc);
    if (!saved)
        return;
    SelectObject(dc, face);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, color);
    SetTextAlign(dc, TA_TOP | TA_LEFT);
    TEXTMETRICW metrics{};
    GetTextMetricsW(dc, &metrics);
    const int line_height = std::max(1L, metrics.tmHeight + metrics.tmExternalLeading);
    const int available = rect.right - rect.left;
    for (int y = rect.top; !text.empty() && y + line_height <= rect.bottom; y += line_height) {
        int fit = 0;
        SIZE measured{};
        GetTextExtentExPointW(dc, text.data(), static_cast<int>(text.size()), available, &fit, nullptr, &measured);
        auto count = static_cast<std::size_t>(std::max(fit, 1));
        if (count < text.size()) {
            const auto delim = text.rfind(L' ', count);
            if (delim != text.npos && delim > 0)
                count = delim;
        }
        const auto line = text.substr(0, count);
        bool drawn = false;
        if (count < text.size()) {
            SCRIPT_STRING_ANALYSIS layout{};
            const DWORD flags = SSA_GLYPHS | SSA_FALLBACK | SSA_FIT | (rtl ? SSA_RTL : 0);
            if (SUCCEEDED(ScriptStringAnalyse(dc, line.data(), static_cast<int>(line.size()), 0,
                    -1, flags, available, nullptr, nullptr, nullptr, nullptr, nullptr, &layout))) {
                drawn = SUCCEEDED(ScriptStringOut(layout, rect.left, y, ETO_CLIPPED, &rect, 0, 0, FALSE));
                ScriptStringFree(&layout);
            }
        }
        if (!drawn) {
            RECT row{rect.left, y, rect.right, y + line_height};
            DrawTextW(dc, line.data(), static_cast<int>(line.size()), &row,
                DT_NOPREFIX | DT_SINGLELINE | (rtl ? DT_RTLREADING | DT_RIGHT : DT_LEFT));
        }
        text.remove_prefix(count);
        const auto next = text.find_first_not_of(L' ');
        text.remove_prefix(next == text.npos ? text.size() : next);
    }
    RestoreDC(dc, saved);
}

HFONT font(UINT dpi, int pixels, int weight) {
    return CreateFontW(-scale(pixels, dpi), 0, 0, 0, weight, FALSE, FALSE, FALSE, DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH, L"Segoe UI");
}

void glass_frame(HWND window, const Palette& style, bool translucent) {
    const BOOL dark = style.dark;
    const DWORD corners = DWMWCP_DONOTROUND;
    const COLORREF border = DWMWA_COLOR_NONE;
    const DWMNCRENDERINGPOLICY rendering = DWMNCRP_DISABLED;
    DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, sizeof(dark));
    DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, &corners, sizeof(corners));
    DwmSetWindowAttribute(window, DWMWA_BORDER_COLOR, &border, sizeof(border));
    DwmSetWindowAttribute(window, DWMWA_NCRENDERING_POLICY, &rendering, sizeof(rendering));
    SetLayeredWindowAttributes(window, 0, translucent && style.transparent ? 233 : 255, LWA_ALPHA);
}

} // namespace shelf
