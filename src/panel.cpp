#include "app.hpp"

#include <commctrl.h>
#include <shellscalingapi.h>
#include <windowsx.h>
#include <algorithm>
#include <array>

namespace shelf {
namespace {

constexpr int pin_base = 120;
constexpr int corner_diameter = 36;
constexpr wchar_t panel_data[] = L"QuietShelf.PanelData";

struct Icon {
    HBITMAP bitmap = nullptr;
    HICON icon = nullptr;
    ~Icon() { reset(); }
    void reset() {
        if (bitmap) DeleteObject(bitmap);
        if (icon) DestroyIcon(icon);
        bitmap = nullptr;
        icon = nullptr;
    }
};

struct Panel {
    HWND window = nullptr, tip = nullptr, hot = nullptr;
    std::array<HWND, max_pins> pins{};
    std::array<Icon, max_pins> icons{};
    UINT dpi = 0;
    int revision = -1;
    int available_width = 0, available_height = 0, count = 0;
    int next_icon = 0;
    bool tracking_background = false;
    bool rtl = false;
    Grid grid{};
    HFONT label = nullptr;
    std::wstring tip_text;

    ~Panel() { clear_fonts(); }
    void clear_fonts() {
        if (label) DeleteObject(label);
    }
    int px(int value) const { return scale(value, dpi); }
    RECT rect(int x, int y, int w, int h) const { return {px(x), px(y), px(x + w), px(y + h)}; }
    int icon_size() const {
        return grid.tile_height < 32 ? std::clamp(grid.tile_height - 4, 0, 16) : std::min(grid.tile_height - 19, 24);
    }
};

Panel& data(HWND window) {
    return *static_cast<Panel*>(GetPropW(window, panel_data));
}

void set_hot(Panel& panel, HWND button) {
    if (panel.hot == button)
        return;
    if (panel.hot)
        InvalidateRect(panel.hot, nullptr, FALSE);
    panel.hot = button;
    if (button)
        InvalidateRect(button, nullptr, FALSE);
}

void entered(Panel& panel, HWND window) {
    auto& app = state(panel.window);
    TRACKMOUSEEVENT track{sizeof(track), TME_LEAVE, window, 0};
    if (TrackMouseEvent(&track) && !app.activated) {
        KillTimer(app.host, leave_timer);
        app.outside_since = 0;
    }
}

void left(Panel& panel) {
    auto& app = state(panel.window);
    if (!app.activated && IsWindowVisible(panel.window))
        SetTimer(app.host, leave_timer, leave_interval, nullptr);
}

LRESULT CALLBACK track_button(HWND button, UINT message, WPARAM wparam, LPARAM lparam, UINT_PTR, DWORD_PTR) {
    HWND window = GetParent(button);
    if (GetPropW(window, panel_data)) {
        auto& panel = data(window);
        if (message == WM_MOUSEMOVE && panel.hot != button) {
            entered(panel, button);
            set_hot(panel, button);
        } else if (message == WM_MOUSELEAVE) {
            if (panel.hot == button)
                set_hot(panel, nullptr);
            left(panel);
        }
    }
    return DefSubclassProc(button, message, wparam, lparam);
}

HWND make_button(Panel& panel, State& app, int id, const wchar_t* name) {
    const HWND button = CreateWindowExW(0, L"BUTTON", name, WS_CHILD | WS_TABSTOP | BS_OWNERDRAW,
        0, 0, 0, 0, panel.window, reinterpret_cast<HMENU>(static_cast<INT_PTR>(id)), app.instance, nullptr);
    if (button) {
        SetWindowSubclass(button, track_button, 1, 0);
        TOOLINFOW tool{};
        tool.cbSize = sizeof(tool);
        tool.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        tool.hwnd = panel.window;
        tool.uId = reinterpret_cast<UINT_PTR>(button);
        tool.lpszText = LPSTR_TEXTCALLBACKW;
        SendMessageW(panel.tip, TTM_ADDTOOLW, 0, reinterpret_cast<LPARAM>(&tool));
    }
    return button;
}

void move(Panel& panel, HWND child, int x, int y, int w, int h) {
    const RECT box = panel.rect(x, y, w, h);
    SetWindowPos(child, nullptr, box.left, box.top, box.right - box.left, box.bottom - box.top,
        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

void set_fonts(Panel& panel, UINT dpi) {
    panel.dpi = dpi;
    panel.clear_fonts();
    panel.label = font(dpi, 11);
}

void arrange(Panel& panel, State& app, UINT dpi, int work_width, int work_height) {
    if (panel.revision == app.pin_revision && panel.dpi == dpi && panel.rtl == app.rtl() &&
        panel.available_width == work_width && panel.available_height == work_height)
        return;
    const auto previous_icon_size = panel.icon_size();
    const bool reset_icons = panel.revision != app.pin_revision || panel.dpi != dpi;
    if (panel.dpi != dpi)
        set_fonts(panel, dpi);
    panel.revision = app.pin_revision;
    panel.rtl = app.rtl();
    panel.available_width = work_width;
    panel.available_height = work_height;
    panel.count = static_cast<int>(app.settings.pins.size());
    panel.grid = fit_grid(panel.count, work_width, work_height);
    const auto geometry = panel.grid;
    if (reset_icons || previous_icon_size != panel.icon_size()) {
        for (auto& icon : panel.icons)
            icon.reset();
        panel.next_icon = 0;
    }
    for (int i = 0; i < max_pins; ++i) {
        auto& button = panel.pins[i];
        if (i >= panel.count) {
            if (button) {
                TOOLINFOW tool{};
                tool.cbSize = sizeof(tool);
                tool.uFlags = TTF_IDISHWND;
                tool.hwnd = panel.window;
                tool.uId = reinterpret_cast<UINT_PTR>(button);
                SendMessageW(panel.tip, TTM_DELTOOLW, 0, reinterpret_cast<LPARAM>(&tool));
                if (panel.hot == button)
                    set_hot(panel, nullptr);
                DestroyWindow(button);
                button = nullptr;
            }
            continue;
        }
        const auto& item = app.settings.pins[i];
        if (!button)
            button = make_button(panel, app, pin_base + i, item.name.c_str());
        else
            SetWindowTextW(button, item.name.c_str());
        const int row = i / geometry.columns;
        const int occupied = std::min(geometry.columns, panel.count - row * geometry.columns);
        const int x = (geometry.width - geometry.row_width(occupied)) / 2 +
            (i % geometry.columns) * (geometry.tile_width + geometry.gap);
        const int y = geometry.header + row * (geometry.tile_height + geometry.gap);
        move(panel, button, panel.rtl ? geometry.width - x - geometry.tile_width : x, y,
            geometry.tile_width, geometry.tile_height);
    }
}

void draw_icon(HDC dc, const Icon& icon, int x, int y, int size, Palette colors, int diameter) {
    const int saved = SaveDC(dc);
    if (saved) {
        const auto clip = CreateRoundRectRgn(x, y, x + size + 1, y + size + 1, diameter, diameter);
        if (clip) {
            ExtSelectClipRgn(dc, clip, RGN_AND);
            DeleteObject(clip);
        }
    }
    if (icon.bitmap) {
        BITMAP bitmap{};
        GetObjectW(icon.bitmap, sizeof(bitmap), &bitmap);
        if (bitmap.bmWidth && bitmap.bmHeight) {
            const HDC source = CreateCompatibleDC(dc);
            if (source) {
                const auto old = SelectObject(source, icon.bitmap);
                const BLENDFUNCTION blend{AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
                const BOOL drawn = AlphaBlend(dc, x, y, size, size, source, 0, 0, bitmap.bmWidth, bitmap.bmHeight, blend);
                SelectObject(source, old);
                DeleteDC(source);
                if (drawn) {
                    if (saved) RestoreDC(dc, saved);
                    return;
                }
            }
        }
    }
    if (icon.icon) {
        DrawIconEx(dc, x, y, icon.icon, size, size, 0, nullptr, DI_NORMAL);
        if (saved) RestoreDC(dc, saved);
        return;
    }
    if (saved) RestoreDC(dc, saved);
    outline(dc, {x, y, x + size, y + size}, diameter, colors.muted);
}

void paint_button(Panel& panel, State& app, const DRAWITEMSTRUCT& item) {
    const int id = static_cast<int>(item.CtlID);
    const auto colors = app.colors;
    const RECT rect = item.rcItem;
    const bool focused = app.activated && (item.itemState & ODS_FOCUS);
    const bool active = panel.hot == item.hwndItem || (item.itemState & ODS_SELECTED);
    POINT offset{0, 0};
    MapWindowPoints(item.hwndItem, panel.window, &offset, 1);
    glass(item.hDC, rect, colors, panel.dpi, offset.y);
    if (active || focused) {
        RECT area = rect;
        InflateRect(&area, -panel.px(1), -panel.px(1));
        rounded(item.hDC, area, panel.px(22), colors.lift, colors.lift);
        if (focused) {
            InflateRect(&area, -panel.px(2), -panel.px(2));
            outline(item.hDC, area, panel.px(18), colors.mint);
        }
    }
    const int index = id - pin_base;
    if (index < 0 || index >= panel.count)
        return;
    const int size = panel.px(panel.icon_size());
    auto& icon = panel.icons[index];
    const bool narrow = panel.grid.tile_height < 32;
    const bool has_icon = size >= panel.px(10);
    if (has_icon) {
        const int x = !narrow ? (rect.right - size) / 2 : panel.rtl ? rect.right - size - panel.px(3) : panel.px(3);
        draw_icon(item.hDC, icon, x, narrow ? (rect.bottom - size) / 2 : panel.px(4), size, colors, panel.px(10));
    }
    RECT label{narrow && has_icon ? size + panel.px(6) : panel.px(2),
        !narrow && has_icon ? panel.px(5) + size : 0, rect.right - panel.px(2), rect.bottom};
    if (narrow && panel.rtl) {
        label.right = rect.right - label.left;
        label.left = panel.px(2);
    }
    write_text(item.hDC, label, app.settings.pins[index].name.c_str(), panel.label, colors.text,
        DT_SINGLELINE | (narrow ? (panel.rtl ? DT_RIGHT : DT_LEFT) : DT_CENTER) |
        (panel.rtl ? DT_RTLREADING : 0) | DT_VCENTER | DT_END_ELLIPSIS);
}

void paint_panel(HDC dc, Panel& panel, State& app) {
    RECT rect{};
    GetClientRect(panel.window, &rect);
    const auto colors = app.colors;
    glass(dc, rect, colors, panel.dpi);
    glass_edge(dc, rect, panel.px(corner_diameter), colors.edge);
    if (!panel.count)
        write_text(dc, panel.rect(14, 17, panel.grid.width - 28, 54), app.text(Text::empty_shelf),
            panel.label, colors.muted, DT_WORDBREAK | DT_CENTER | (panel.rtl ? DT_RTLREADING : 0));
}

void launch_slot(State& app, int index) {
    if (index < 0 || index >= static_cast<int>(app.settings.pins.size()))
        return;
    const auto& item = app.settings.pins[index];
    hide_panel(app, true);
    if (!launch(item))
        error(app.host, item.name + L"\n\n" + app.text(Text::launch_failed));
}

} // namespace

void show_panel(State& app, bool activate) {
    if (app.about) {
        if (activate)
            SetForegroundWindow(app.about);
        return;
    }
    if (app.manager) {
        if (activate) {
            if (IsIconic(app.manager))
                ShowWindow(app.manager, SW_RESTORE);
            SetForegroundWindow(app.manager);
        }
        return;
    }
    hide_tray_menu(app);
    if (!app.panel) {
        app.panel = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, panel_class, L"Quiet Shelf",
            WS_POPUP | WS_CLIPCHILDREN, 0, 0, 0, 0, app.host, nullptr, app.instance, &app);
        if (!app.panel)
            return;
    }
    RECT icon{};
    const bool anchored = tray_bounds(app, icon);
    POINT cursor{};
    GetCursorPos(&cursor);
    const HMONITOR monitor = anchored ? MonitorFromRect(&icon, MONITOR_DEFAULTTONEAREST)
        : MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY);
    MONITORINFO area{};
    area.cbSize = sizeof(area);
    if (!GetMonitorInfoW(monitor, &area))
        return;
    UINT dpi = 96, dpi_y = 96;
    GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &dpi, &dpi_y);
    auto& panel = data(app.panel);
    arrange(panel, app, dpi, MulDiv(area.rcWork.right - area.rcWork.left, 96, dpi) - 16,
        MulDiv(area.rcWork.bottom - area.rcWork.top, 96, dpi) - 16);
    glass_frame(app.panel, app.colors);
    const auto box = [](RECT r) { return Box{r.left, r.top, r.right, r.bottom}; };
    if (!anchored)
        icon = {area.rcWork.right - panel.px(21), area.rcWork.bottom,
            area.rcWork.right - panel.px(19), area.rcWork.bottom + 1};
    const auto bounds = position_panel(box(area.rcMonitor), box(area.rcWork), box(icon),
        panel.px(panel.grid.width), panel.px(panel.grid.height), panel.px(8));
    shape_window(app.panel, bounds.right - bounds.left, bounds.bottom - bounds.top, panel.px(corner_diameter));
    const bool was_activated = app.activated;
    app.activated = activate;
    SetWindowPos(app.panel, HWND_TOPMOST, bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top,
        SWP_NOACTIVATE | SWP_SHOWWINDOW);
    const bool missing_icons = panel.icon_size() >= 10 && panel.next_icon < panel.count;
    RedrawWindow(app.panel, nullptr, nullptr, RDW_INVALIDATE | RDW_ALLCHILDREN | (missing_icons ? RDW_UPDATENOW : 0));
    if (missing_icons)
        PostMessageW(app.panel, load_panel_icons, 0, 0);
    if (activate) {
        KillTimer(app.host, leave_timer);
        SetForegroundWindow(app.panel);
        if (!was_activated || !IsChild(app.panel, GetFocus()))
            SetFocus(panel.count ? panel.pins[0] : app.panel);
        if (GetForegroundWindow() == app.panel)
            return;
        app.activated = false;
    }
    app.outside_since = 0;
    SetTimer(app.host, leave_timer, leave_interval, nullptr);
}

void hide_panel(State& app, bool pause_hover) {
    KillTimer(app.host, leave_timer);
    if (app.panel && IsWindowVisible(app.panel)) {
        auto& panel = data(app.panel);
        set_hot(panel, nullptr);
        panel.tracking_background = false;
        SendMessageW(panel.tip, TTM_POP, 0, 0);
        app.activated = false;
        ShowWindow(app.panel, SW_HIDE);
    }
    if (pause_hover) {
        KillTimer(app.host, hover_timer);
        app.hover_pending = false;
        app.hover_pause_until = GetTickCount64() + 750;
    }
}

bool panel_keys(State& app, MSG& msg) {
    if (!app.activated || !IsWindowVisible(app.panel) || (msg.hwnd != app.panel && !IsChild(app.panel, msg.hwnd)))
        return false;
    auto& panel = data(app.panel);
    if (msg.message == WM_KEYDOWN) {
        if (msg.wParam == VK_ESCAPE) {
            hide_panel(app, true);
            return true;
        }
        if (msg.wParam >= '1' && msg.wParam <= '9') {
            launch_slot(app, static_cast<int>(msg.wParam - '1'));
            return true;
        }
        if (msg.wParam == VK_RETURN && IsChild(app.panel, GetFocus())) {
            SendMessageW(GetFocus(), BM_CLICK, 0, 0);
            return true;
        }
        const int current = GetDlgCtrlID(GetFocus()) - pin_base;
        if (current >= 0 && current < panel.count && (msg.wParam == VK_LEFT || msg.wParam == VK_RIGHT ||
            msg.wParam == VK_UP || msg.wParam == VK_DOWN)) {
            const bool vertical = msg.wParam == VK_UP || msg.wParam == VK_DOWN;
            const int step = vertical ? panel.grid.columns : 1;
            const int direction = msg.wParam == VK_LEFT || msg.wParam == VK_UP ? -1 : 1;
            const int next = (current + step * direction + panel.count) % panel.count;
            SetFocus(panel.pins[next]);
            return true;
        }
    }
    return IsDialogMessageW(app.panel, &msg) != 0;
}

LRESULT CALLBACK panel_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == WM_NCCREATE)
        initialize_state(window, lparam);
    if (!GetWindowLongPtrW(window, GWLP_USERDATA))
        return DefWindowProcW(window, message, wparam, lparam);
    auto& app = state(window);
    if (message == WM_CREATE) {
        auto panel = std::make_unique<Panel>();
        panel->window = window;
        panel->tip = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, nullptr, WS_POPUP | TTS_ALWAYSTIP,
            CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, window, nullptr, app.instance, nullptr);
        if (!SetPropW(window, panel_data, panel.get()))
            return -1;
        panel.release();
        return 0;
    }
    if (!GetPropW(window, panel_data))
        return DefWindowProcW(window, message, wparam, lparam);
    auto& panel = data(window);
    switch (message) {
    case load_panel_icons:
        if (IsWindowVisible(window) && panel.revision == app.pin_revision && panel.icon_size() >= 10) {
            const int end = std::min(panel.count, panel.next_icon + 4);
            while (panel.next_icon < end) {
                const int index = panel.next_icon++;
                auto& icon = panel.icons[index];
                icon.bitmap = app_bitmap(app.settings.pins[index], panel.px(panel.icon_size()));
                if (!icon.bitmap)
                    icon.icon = app_icon(app.settings.pins[index]);
                InvalidateRect(panel.pins[index], nullptr, FALSE);
            }
            if (panel.next_icon < panel.count)
                PostMessageW(window, load_panel_icons, 0, 0);
        }
        return 0;
    case WM_MOUSEMOVE:
        if (!app.activated && !panel.tracking_background) {
            entered(panel, window);
            panel.tracking_background = true;
        }
        return 0;
    case WM_MOUSELEAVE:
        panel.tracking_background = false;
        left(panel);
        return 0;
    case WM_MOUSEACTIVATE:
        return app.activated ? MA_ACTIVATE : MA_NOACTIVATE;
    case WM_ACTIVATE:
        if (LOWORD(wparam) == WA_INACTIVE && app.activated)
            hide_panel(app, true);
        return 0;
    case WM_NOTIFY: {
        const auto* header = reinterpret_cast<const NMHDR*>(lparam);
        if (header->code == TTN_GETDISPINFOW) {
            auto* tip = reinterpret_cast<NMTTDISPINFOW*>(lparam);
            const int index = GetDlgCtrlID(reinterpret_cast<HWND>(header->idFrom)) - pin_base;
            if (index >= 0 && index < panel.count) {
                panel.tip_text = app.settings.pins[index].name;
                tip->lpszText = panel.tip_text.data();
            }
        }
        return 0;
    }
    case WM_COMMAND:
        if (HIWORD(wparam) == BN_CLICKED) {
            const int id = LOWORD(wparam);
            if (id >= pin_base)
                launch_slot(app, id - pin_base);
        }
        return 0;
    case WM_CONTEXTMENU:
        show_tray_menu(app, POINT{GET_X_LPARAM(lparam), GET_Y_LPARAM(lparam)});
        return 0;
    case WM_DRAWITEM:
        paint_button(panel, app, *reinterpret_cast<const DRAWITEMSTRUCT*>(lparam));
        return TRUE;
    case WM_ERASEBKGND:
        return 1;
    case WM_PAINT: {
        PAINTSTRUCT paint{};
        const HDC dc = BeginPaint(window, &paint);
        paint_panel(dc, panel, app);
        EndPaint(window, &paint);
        return 0;
    }
    case WM_PRINTCLIENT:
        paint_panel(reinterpret_cast<HDC>(wparam), panel, app);
        return 0;
    case WM_CLOSE:
        hide_panel(app, true);
        return 0;
    case WM_NCDESTROY:
        delete static_cast<Panel*>(RemovePropW(window, panel_data));
        app.panel = nullptr;
        break;
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

} // namespace shelf
