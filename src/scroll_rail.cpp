#include "scroll_rail.hpp"
#include "style.hpp"

#include <commctrl.h>
#include <oleacc.h>
#include <windowsx.h>
#include <algorithm>

namespace shelf {
namespace {

int span(const SCROLLINFO& info) {
    return std::max(0, info.nMax - info.nMin - static_cast<int>(info.nPage) + 1);
}

} // namespace

ScrollRail::~ScrollRail() {
    if (list_)
        RemoveWindowSubclass(list_, list_proc, 1);
    if (window_)
        DestroyWindow(window_);
}

void ScrollRail::attach(HWND parent, HWND list) {
    parent_ = parent;
    list_ = list;
    window_ = CreateWindowExW(0, L"STATIC", L"", WS_CHILD | WS_CLIPSIBLINGS | SS_NOTIFY,
        0, 0, 0, 0, parent, nullptr, nullptr, nullptr);
    if (!window_)
        return;
    const auto self = reinterpret_cast<DWORD_PTR>(this);
    SetWindowSubclass(window_, rail_proc, 1, self);
    SetWindowSubclass(list_, list_proc, 1, self);
    sync();
}

void ScrollRail::colors(COLORREF surface, COLORREF thumb, COLORREF active) {
    surface_ = surface;
    thumb_ = thumb;
    active_ = active;
    if (window_)
        InvalidateRect(window_, nullptr, FALSE);
}

int ScrollRail::px(int logical) const {
    return scale(logical, GetDpiForWindow(window_));
}

void ScrollRail::sync() {
    if (!window_ || !list_)
        return;
    SCROLLBARINFO native{};
    native.cbSize = sizeof(native);
    SCROLLINFO current{};
    current.cbSize = sizeof(current);
    current.fMask = SIF_RANGE | SIF_PAGE | SIF_POS;
    const bool shown = (GetWindowLongPtrW(window_, GWL_STYLE) & WS_VISIBLE) != 0;
    if (!GetScrollBarInfo(list_, OBJID_VSCROLL, &native) ||
        (native.rgstate[0] & (STATE_SYSTEM_INVISIBLE | STATE_SYSTEM_OFFSCREEN)) ||
        !GetScrollInfo(list_, SB_VERT, &current) || !span(current)) {
        if (shown)
            ShowWindow(window_, SW_HIDE);
        return;
    }
    RECT rect = native.rcScrollBar;
    MapWindowPoints(HWND_DESKTOP, parent_, reinterpret_cast<POINT*>(&rect), 2);
    const bool moved = !EqualRect(&rect, &position_);
    const bool changed = info_.nPos != current.nPos || info_.nMin != current.nMin ||
        info_.nMax != current.nMax || info_.nPage != current.nPage;
    info_ = current;
    if (!shown || moved) {
        position_ = rect;
        SetWindowPos(window_, HWND_TOP, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top,
            SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    if (!shown || moved || changed)
        InvalidateRect(window_, nullptr, FALSE);
}

RECT ScrollRail::marker() const {
    RECT area{};
    GetClientRect(window_, &area);
    const int track = std::max(0, static_cast<int>(area.bottom) - 2 * px(4));
    const int full = std::max(1, info_.nMax - info_.nMin + 1);
    const int length = std::clamp(MulDiv(track, info_.nPage, full), std::min(track, px(26)), track);
    const int offset = span(info_) ? MulDiv(track - length, info_.nPos - info_.nMin, span(info_)) : 0;
    const int width = px(hovered_ || dragging_ ? 6 : 4);
    const int left = (static_cast<int>(area.right) - width) / 2;
    return {left, px(4) + offset, left + width, px(4) + offset + length};
}

void ScrollRail::scroll_to(int y) {
    const auto thumb = marker();
    RECT area{};
    GetClientRect(window_, &area);
    const int travel = area.bottom - 2 * px(4) - (thumb.bottom - thumb.top);
    if (travel > 0) {
        const int distance = std::clamp(y - drag_offset_ - px(4), 0, travel);
        const int next = info_.nMin + MulDiv(distance, span(info_), travel);
        if (next != info_.nPos)
            SendMessageW(list_, LB_SETTOPINDEX, next, 0);
    }
}

void ScrollRail::paint(HDC dc) const {
    RECT rect{};
    GetClientRect(window_, &rect);
    fill(dc, rect, surface_);
    const auto thumb = marker();
    const auto ink = dragging_ ? active_ : thumb_;
    rounded(dc, thumb, thumb.right - thumb.left, ink, ink);
}

LRESULT CALLBACK ScrollRail::rail_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam,
    UINT_PTR, DWORD_PTR data) {
    auto& rail = *reinterpret_cast<ScrollRail*>(data);
    switch (message) {
    case WM_NCHITTEST:
        return HTCLIENT;
    case WM_ERASEBKGND:
        return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps{};
        const HDC dc = BeginPaint(window, &ps);
        rail.paint(dc);
        EndPaint(window, &ps);
        return 0;
    }
    case WM_PRINTCLIENT:
        rail.paint(reinterpret_cast<HDC>(wparam));
        return 0;
    case WM_MOUSEMOVE:
        if (!rail.hovered_) {
            rail.hovered_ = true;
            TRACKMOUSEEVENT track{sizeof(track), TME_LEAVE, window, 0};
            TrackMouseEvent(&track);
            InvalidateRect(window, nullptr, FALSE);
        }
        if (rail.dragging_)
            rail.scroll_to(GET_Y_LPARAM(lparam));
        return 0;
    case WM_MOUSELEAVE:
        rail.hovered_ = false;
        InvalidateRect(window, nullptr, FALSE);
        return 0;
    case WM_LBUTTONDOWN:
    case WM_LBUTTONDBLCLK: {
        const int y = GET_Y_LPARAM(lparam);
        const auto thumb = rail.marker();
        const bool on_thumb = y >= thumb.top && y < thumb.bottom;
        rail.drag_offset_ = on_thumb ? y - thumb.top : (thumb.bottom - thumb.top) / 2;
        rail.dragging_ = true;
        SetCapture(window);
        if (!on_thumb)
            rail.scroll_to(y);
        InvalidateRect(window, nullptr, FALSE);
        return 0;
    }
    case WM_LBUTTONUP:
        if (GetCapture() == window)
            ReleaseCapture();
        return 0;
    case WM_CAPTURECHANGED:
        rail.dragging_ = false;
        InvalidateRect(window, nullptr, FALSE);
        return 0;
    case WM_MOUSEWHEEL:
        return SendMessageW(rail.list_, message, wparam, lparam);
    case WM_NCDESTROY:
        rail.window_ = nullptr;
        RemoveWindowSubclass(window, rail_proc, 1);
        break;
    }
    return DefSubclassProc(window, message, wparam, lparam);
}

LRESULT CALLBACK ScrollRail::list_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam,
    UINT_PTR, DWORD_PTR data) {
    auto& rail = *reinterpret_cast<ScrollRail*>(data);
    if (message == WM_NCDESTROY) {
        rail.list_ = nullptr;
        RemoveWindowSubclass(window, list_proc, 1);
        return DefSubclassProc(window, message, wparam, lparam);
    }
    const auto result = DefSubclassProc(window, message, wparam, lparam);
    switch (message) {
    case WM_PAINT: case WM_SIZE: case WM_MOUSEWHEEL: case WM_VSCROLL:
    case WM_KEYDOWN: case LB_SETTOPINDEX: case LB_SETCURSEL:
        rail.sync();
        break;
    }
    return result;
}

} // namespace shelf
