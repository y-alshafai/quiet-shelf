#pragma once

#include <windows.h>

namespace shelf {

class ScrollRail {
public:
    ScrollRail() = default;
    ScrollRail(const ScrollRail&) = delete;
    ScrollRail& operator=(const ScrollRail&) = delete;
    ~ScrollRail();
    void attach(HWND parent, HWND list);
    void colors(COLORREF surface, COLORREF thumb, COLORREF active);
    void sync();

private:
    HWND parent_ = nullptr, list_ = nullptr, window_ = nullptr;
    COLORREF surface_ = 0, thumb_ = 0, active_ = 0;
    SCROLLINFO info_{};
    RECT position_{};
    int drag_offset_ = 0;
    bool hovered_ = false, dragging_ = false;

    int px(int logical) const;
    RECT marker() const;
    void scroll_to(int y);
    void paint(HDC dc) const;
    static LRESULT CALLBACK rail_proc(HWND, UINT, WPARAM, LPARAM, UINT_PTR, DWORD_PTR);
    static LRESULT CALLBACK list_proc(HWND, UINT, WPARAM, LPARAM, UINT_PTR, DWORD_PTR);
};

} // namespace shelf
