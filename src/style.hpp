#pragma once

#include "model.hpp"
#include <windows.h>

namespace shelf {

struct Palette {
    COLORREF top, bottom, tile, lift, edge, text, muted, mint, off, thumb;
    bool dark, contrast, transparent;
};

int scale(int value, UINT dpi);
RECT centered_surface(int width, int height);
Palette palette(Theme theme);
COLORREF mix(COLORREF first, COLORREF second, int percent);
void background(HDC dc, RECT rect, COLORREF top, COLORREF bottom);
void glass(HDC dc, RECT rect, const Palette& style, UINT dpi, int offset = 0);
void fill(HDC dc, RECT rect, COLORREF color);
void rounded(HDC dc, RECT rect, int radius, COLORREF color, COLORREF edge);
void outline(HDC dc, RECT rect, int diameter, COLORREF color);
void glass_edge(HDC dc, RECT rect, int diameter, COLORREF color);
void shape_window(HWND window, int width, int height, int diameter);
void pill(HDC dc, RECT rect, const Palette& style, COLORREF base, bool focus);
void switch_track(HDC dc, int x, int y, UINT dpi, const Palette& style, bool on);
void close_glyph(HDC dc, RECT rect, UINT dpi, COLORREF color);
void write_text(HDC dc, RECT rect, const wchar_t* text, HFONT font, COLORREF color, UINT flags);
void write_paragraph(HDC dc, RECT rect, std::wstring_view text, HFONT font, COLORREF color, bool rtl);
HFONT font(UINT dpi, int pixels, int weight = FW_NORMAL);
void glass_frame(HWND window, const Palette& style, bool translucent = true);

} // namespace shelf
