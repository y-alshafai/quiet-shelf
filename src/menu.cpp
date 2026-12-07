#include "app.hpp"

#include <commctrl.h>
#include <shellscalingapi.h>
#include <algorithm>
#include <array>

namespace shelf {
namespace {

constexpr int open_id = 310, manage_id = 311, startup_id = 312, appearance_id = 313, exit_id = 314;
constexpr int about_id = 315, options_id = 316, language_id = 317;
constexpr int theme_base = 320, hover_base = 330, language_base = 340, choice_count = 3;
constexpr int menu_width = 280, menu_height = 213, submenu_width = 179, submenu_height = 86;
constexpr UINT_PTR submenu_timer = 1, check_focus_timer = 2;
constexpr wchar_t menu_data[] = L"QuietShelf.MenuData";

struct Row { int id, top, height; Text title; };
constexpr std::array main_rows{
    Row{open_id, 7, 24, Text::open_shelf},
    Row{manage_id, 31, 24, Text::manage},
    Row{startup_id, 55, 24, Text::startup},
    Row{appearance_id, 86, 24, Text::appearance},
    Row{language_id, 110, 24, Text::language},
    Row{options_id, 134, 24, Text::panel_options},
    Row{about_id, 158, 24, Text::about},
    Row{exit_id, 182, 24, Text::exit},
};

bool has_submenu(int id) {
    return id == appearance_id || id == options_id || id == language_id;
}

struct Menu {
    HWND window = nullptr, hot = nullptr;
    std::array<HWND, main_rows.size()> buttons{};
    UINT dpi = 96;
    int count = 0, submenu_parent = appearance_id, away_checks = 0;
    ULONGLONG opened_at = 0;
    bool submenu = false, keyboard = false;
    HFONT face = nullptr;

    ~Menu() { if (face) DeleteObject(face); }
    int px(int value) const { return scale(value, dpi); }
    int choice_base() const { return submenu_parent == options_id ? hover_base :
        submenu_parent == language_id ? language_base : theme_base; }
    const wchar_t* choice_name(State& app, int index) const {
        constexpr Text themes[]{Text::system, Text::light, Text::dark};
        constexpr Text hover[]{Text::quick_hover, Text::longer_hover, Text::click_only};
        return submenu_parent == language_id ? language_names[index] :
            app.text(submenu_parent == options_id ? hover[index] : themes[index]);
    }
    int checked(const State& app) const {
        if (submenu_parent == options_id)
            return hover_option(app.settings.hover_ms);
        return submenu_parent == language_id ? static_cast<int>(app.settings.language) :
            static_cast<int>(app.settings.theme);
    }
};

Menu* menu_data_of(HWND window) {
    return static_cast<Menu*>(GetPropW(window, menu_data));
}

void close_submenu(State& app, bool focus_parent = false) {
    if (!app.submenu)
        return;
    if (focus_parent) {
        SetForegroundWindow(app.menu);
        SetFocus(GetDlgItem(app.menu, menu_data_of(app.menu)->submenu_parent));
    }
    const HWND submenu = app.submenu;
    app.submenu = nullptr;
    DestroyWindow(submenu);
}

bool group_has(const State& app, HWND window) {
    return window && (window == app.menu || window == app.submenu ||
        IsChild(app.menu, window) || IsChild(app.submenu, window));
}

void set_up(Menu& menu, UINT dpi) {
    menu.dpi = dpi;
    if (menu.face)
        DeleteObject(menu.face);
    menu.face = font(dpi, 12);
    const int width = menu.submenu ? submenu_width : menu_width;
    for (int i = 0; i < menu.count; ++i) {
        const int row_y = menu.submenu ? 7 + 24 * i : main_rows[i].top;
        const int height = menu.submenu ? 24 : main_rows[i].height;
        SetWindowPos(menu.buttons[i], nullptr, menu.px(7), menu.px(row_y), menu.px(width - 14),
            menu.px(row_y + height) - menu.px(row_y), SWP_NOZORDER | SWP_NOACTIVATE);
    }
    glass_frame(menu.window, state(menu.window).colors);
}

HWND create_menu(State& app, HWND parent, const wchar_t* title) {
    return CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, menu_class,
        title,
        WS_POPUP | WS_CLIPCHILDREN, 0, 0, 0, 0, parent, nullptr, app.instance, &app);
}

void show_submenu(State& app, int owner_id, bool activate) {
    auto& parent_menu = *menu_data_of(app.menu);
    if (app.submenu && parent_menu.submenu_parent != owner_id)
        close_submenu(app);
    parent_menu.submenu_parent = owner_id;
    if (app.submenu) {
        if (activate) {
            auto* submenu = menu_data_of(app.submenu);
            submenu->keyboard = true;
            SetForegroundWindow(app.submenu);
            SetFocus(submenu->buttons[submenu->checked(app)]);
        }
        return;
    }
    RECT parent{}, item{};
    GetWindowRect(app.menu, &parent);
    GetWindowRect(GetDlgItem(app.menu, owner_id), &item);
    MONITORINFO area{};
    area.cbSize = sizeof(area);
    if (!GetMonitorInfoW(MonitorFromRect(&parent, MONITOR_DEFAULTTONEAREST), &area))
        return;
    const auto title = owner_id == options_id ? Text::panel_options : owner_id == language_id ? Text::language : Text::appearance;
    app.submenu = create_menu(app, app.menu, app.text(title));
    if (!app.submenu)
        return;
    auto& submenu = *menu_data_of(app.submenu);
    set_up(submenu, menu_data_of(app.menu)->dpi);
    submenu.keyboard = activate;
    const int width = submenu.px(submenu_width), height = submenu.px(submenu_height), gap = submenu.px(2);
    const bool room_right = parent.right + width <= area.rcWork.right;
    const bool room_left = parent.left - width >= area.rcWork.left;
    const int x = room_right && (!app.rtl() || !room_left) ? parent.right - gap
        : std::max(area.rcWork.left, parent.left - width + gap);
    const int y = std::clamp(item.top - submenu.px(7), area.rcWork.top,
        std::max(area.rcWork.top, area.rcWork.bottom - height));
    shape_window(app.submenu, width, height, submenu.px(26));
    SetWindowPos(app.submenu, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    if (activate && IsWindowVisible(app.submenu)) {
        SetForegroundWindow(app.submenu);
        SetFocus(submenu.buttons[submenu.checked(app)]);
    }
}

LRESULT CALLBACK track_row(HWND button, UINT message, WPARAM wparam, LPARAM lparam, UINT_PTR, DWORD_PTR) {
    if (auto* ui = menu_data_of(GetParent(button))) {
        if (message == WM_MOUSEMOVE && ui->hot != button) {
            auto& app = state(ui->window);
            if (ui->hot)
                InvalidateRect(ui->hot, nullptr, FALSE);
            ui->hot = button;
            ui->keyboard = false;
            TRACKMOUSEEVENT track{sizeof(track), TME_LEAVE, button, 0};
            TrackMouseEvent(&track);
            InvalidateRect(button, nullptr, FALSE);
            if (!ui->submenu) {
                if (has_submenu(GetDlgCtrlID(button)))
                    SetTimer(ui->window, submenu_timer, 120, nullptr);
                else {
                    KillTimer(ui->window, submenu_timer);
                    close_submenu(app);
                }
            }
        } else if (message == WM_MOUSELEAVE && ui->hot == button) {
            ui->hot = nullptr;
            InvalidateRect(button, nullptr, FALSE);
        }
    }
    return DefSubclassProc(button, message, wparam, lparam);
}

void line(HDC dc, COLORREF ink, const POINT* points, int count) {
    const auto previous = SelectObject(dc, GetStockObject(DC_PEN));
    SetDCPenColor(dc, ink);
    Polyline(dc, points, count);
    SelectObject(dc, previous);
}

void paint_row(Menu& menu, State& app, const DRAWITEMSTRUCT& item) {
    const auto colors = app.colors;
    const int id = static_cast<int>(item.CtlID);
    const RECT rect = item.rcItem;
    POINT offset{0, 0};
    MapWindowPoints(item.hwndItem, menu.window, &offset, 1);
    glass(item.hDC, rect, colors, menu.dpi, offset.y);
    const bool focused = menu.keyboard && (item.itemState & ODS_FOCUS);
    if (focused || menu.hot == item.hwndItem || (item.itemState & ODS_SELECTED)) {
        RECT area = rect;
        InflateRect(&area, -menu.px(2), 0);
        rounded(item.hDC, area, menu.px(18), colors.lift, focused ? colors.mint : colors.lift);
    }
    const int cy = (rect.bottom - rect.top) / 2;
    wchar_t title[64]{};
    GetWindowTextW(item.hwndItem, title, ARRAYSIZE(title));
    RECT label = rect;
    const int leading = menu.px(menu.submenu ? 26 : 29), trailing = menu.px(23);
    label.left += app.rtl() ? trailing : leading;
    label.right -= app.rtl() ? leading : trailing;
    write_text(item.hDC, label, title, menu.face, colors.text,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | (app.rtl() ? DT_RTLREADING | DT_RIGHT : 0));
    if (has_submenu(id)) {
        const int x = app.rtl() ? menu.px(12) : rect.right - menu.px(12);
        const int size = app.rtl() ? -menu.px(4) : menu.px(4);
        const POINT chevron[]{{x - size, cy - size}, {x, cy}, {x - size, cy + size}};
        line(item.hDC, colors.muted, chevron, 3);
    } else if (menu.submenu && id - menu.choice_base() == menu.checked(app)) {
        const int x = app.rtl() ? rect.right - menu.px(12) : menu.px(12), size = menu.px(4);
        const POINT check[]{{x - size, cy}, {x, cy + menu.px(3)}, {x + size + 1, cy - size}};
        line(item.hDC, colors.text, check, 3);
    }
}

void paint_menu(HDC dc, Menu& menu, State& app) {
    RECT rect{};
    GetClientRect(menu.window, &rect);
    glass(dc, rect, app.colors, menu.dpi);
    glass_edge(dc, rect, menu.px(menu.submenu ? 26 : 36), app.colors.edge);
    if (!menu.submenu) {
        const int y = menu.px(82);
        fill(dc, {menu.px(15), y, rect.right - menu.px(15), y + 1}, app.colors.edge);
    }
}

void menu_action(State& app, int id) {
    if (has_submenu(id)) {
        show_submenu(app, id, true);
        return;
    }
    const HWND owner = app.manager ? app.manager : app.host;
    hide_tray_menu(app);
    if (id == open_id)
        show_panel(app, true);
    else if (id == manage_id)
        open_manager(app);
    else if (id == startup_id) {
        const auto setup = open_startup_setup(owner);
        if (setup != SetupResult::opened)
            MessageBoxW(owner, app.text(setup == SetupResult::not_installed ? Text::startup_setup : Text::startup_failed),
                L"Quiet Shelf", MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | (app.rtl() ? MB_RTLREADING | MB_RIGHT : 0));
    }
    else if (id == about_id)
        open_about(app);
    else if (id == exit_id)
        DestroyWindow(app.host);
    else if (id >= theme_base && id < theme_base + choice_count)
        app.change_theme(static_cast<Theme>(id - theme_base), owner);
    else if (id >= language_base && id < language_base + choice_count)
        app.change_language(static_cast<Language>(id - language_base), owner);
    else if (id >= hover_base && id < hover_base + choice_count) {
        auto settings = app.settings;
        settings.hover_ms = hover_delays[id - hover_base];
        app.apply(std::move(settings), owner);
    }
}

} // namespace

void show_tray_menu(State& app, POINT cursor) {
    if (IsWindowVisible(app.menu)) {
        SetForegroundWindow(app.menu);
        return;
    }
    hide_panel(app, true);
    RECT icon{};
    if (!tray_bounds(app, icon) && cursor.x == -1 && cursor.y == -1)
        GetCursorPos(&cursor);
    if (cursor.x == -1 && cursor.y == -1)
        cursor = {(icon.left + icon.right) / 2, (icon.top + icon.bottom) / 2};
    const HMONITOR monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
    MONITORINFO area{};
    area.cbSize = sizeof(area);
    if (!GetMonitorInfoW(monitor, &area))
        return;
    UINT dpi = 96, dpi_y = 96;
    GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &dpi, &dpi_y);
    app.menu = create_menu(app, app.host, L"Quiet Shelf menu");
    if (!app.menu)
        return;
    auto& menu = *menu_data_of(app.menu);
    set_up(menu, dpi);
    const int width = menu.px(menu_width), height = menu.px(menu_height), gap = menu.px(5);
    const int x = std::clamp(cursor.x - width + menu.px(10), area.rcWork.left,
        std::max(area.rcWork.left, area.rcWork.right - width));
    const int y = std::clamp(std::min(cursor.y, area.rcWork.bottom) - height - gap, area.rcWork.top,
        std::max(area.rcWork.top, area.rcWork.bottom - height));
    shape_window(app.menu, width, height, menu.px(36));
    menu.opened_at = GetTickCount64();
    SetWindowPos(app.menu, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    if (app.menu) {
        SetForegroundWindow(app.menu);
        if (GetForegroundWindow() == app.menu)
            SetFocus(app.menu);
        else
            SetTimer(app.menu, check_focus_timer, 100, nullptr);
    }
}

void hide_tray_menu(State& app) {
    if (!app.menu)
        return;
    const HWND menu = app.menu;
    app.menu = nullptr;
    close_submenu(app);
    DestroyWindow(menu);
    app.hover_pause_until = GetTickCount64() + 450;
}

bool menu_keys(State& app, MSG& msg) {
    if (!app.menu || !group_has(app, msg.hwnd) || msg.message != WM_KEYDOWN)
        return false;
    const HWND window = (msg.hwnd == app.submenu || IsChild(app.submenu, msg.hwnd)) ? app.submenu : app.menu;
    auto& menu = *menu_data_of(window);
    const HWND focused = GetFocus();
    const auto found = std::find(menu.buttons.begin(), menu.buttons.begin() + menu.count, focused);
    const int index = found == menu.buttons.begin() + menu.count ? -1 : static_cast<int>(found - menu.buttons.begin());
    menu.keyboard = true;
    switch (msg.wParam) {
    case VK_ESCAPE:
        if (menu.submenu)
            close_submenu(app, true);
        else
            hide_tray_menu(app);
        return true;
    case VK_LEFT: case VK_RIGHT:
        if (menu.submenu && msg.wParam == (app.rtl() ? VK_RIGHT : VK_LEFT))
            close_submenu(app, true);
        else if (!menu.submenu && msg.wParam == (app.rtl() ? VK_LEFT : VK_RIGHT) &&
            index >= 0 && has_submenu(GetDlgCtrlID(focused)))
            show_submenu(app, GetDlgCtrlID(focused), true);
        return true;
    case VK_UP: case VK_DOWN: case VK_TAB: case VK_HOME: case VK_END: {
        const int step = msg.wParam == VK_UP || (msg.wParam == VK_TAB && GetKeyState(VK_SHIFT) < 0) ? -1 : 1;
        const int next = msg.wParam == VK_HOME ? 0 : msg.wParam == VK_END ? menu.count - 1
            : index < 0 ? (step > 0 ? 0 : menu.count - 1) : (index + step + menu.count) % menu.count;
        if (!menu.submenu && GetDlgCtrlID(menu.buttons[next]) != menu.submenu_parent)
            close_submenu(app);
        SetFocus(menu.buttons[next]);
        InvalidateRect(menu.buttons[next], nullptr, FALSE);
        return true;
    }
    case VK_RETURN:
        menu_action(app, index < 0 ? open_id : GetDlgCtrlID(focused));
        return true;
    }
    return false;
}

LRESULT CALLBACK menu_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == WM_NCCREATE)
        initialize_state(window, lparam);
    if (!GetWindowLongPtrW(window, GWLP_USERDATA))
        return DefWindowProcW(window, message, wparam, lparam);
    auto& app = state(window);
    if (message == WM_CREATE) {
        auto menu = std::make_unique<Menu>();
        menu->window = window;
        menu->submenu = GetWindow(window, GW_OWNER) == app.menu;
        if (menu->submenu)
            menu->submenu_parent = menu_data_of(app.menu)->submenu_parent;
        menu->count = menu->submenu ? choice_count : static_cast<int>(main_rows.size());
        for (int i = 0; i < menu->count; ++i) {
            const int id = menu->submenu ? menu->choice_base() + i : main_rows[i].id;
            const auto* label = menu->submenu ? menu->choice_name(app, i) : app.text(main_rows[i].title);
            menu->buttons[i] = CreateWindowExW(0, L"BUTTON", label, WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
                0, 0, 0, 0, window, reinterpret_cast<HMENU>(static_cast<INT_PTR>(id)), app.instance, nullptr);
            if (!menu->buttons[i])
                return -1;
            SetWindowSubclass(menu->buttons[i], track_row, 1, 0);
        }
        if (!SetPropW(window, menu_data, menu.get()))
            return -1;
        menu.release();
        return 0;
    }
    auto* menu = menu_data_of(window);
    if (!menu)
        return DefWindowProcW(window, message, wparam, lparam);
    switch (message) {
    case WM_TIMER:
        if (wparam == submenu_timer) {
            KillTimer(window, submenu_timer);
            const int id = GetDlgCtrlID(menu->hot);
            if (has_submenu(id) && app.menu == window)
                show_submenu(app, id, false);
        } else if (wparam == check_focus_timer) {
            if (group_has(app, GetForegroundWindow())) {
                KillTimer(window, check_focus_timer);
            } else {
                POINT cursor{};
                RECT icon{};
                GetCursorPos(&cursor);
                if (group_has(app, WindowFromPoint(cursor)) || (tray_bounds(app, icon) && PtInRect(&icon, cursor))) {
                    menu->away_checks = 0;
                } else if (((GetAsyncKeyState(VK_LBUTTON) | GetAsyncKeyState(VK_RBUTTON)) & 0x8000) ||
                    ++menu->away_checks >= 4) {
                    hide_tray_menu(app);
                }
            }
        }
        return 0;
    case WM_ACTIVATE:
        if (LOWORD(wparam) == WA_INACTIVE && (window == app.menu || window == app.submenu) &&
            !group_has(app, reinterpret_cast<HWND>(lparam))) {
            // Explorer may briefly take focus back as it finishes the tray right-click.
            if (auto* root = menu_data_of(app.menu); root && GetTickCount64() - root->opened_at < 180)
                SetTimer(app.menu, check_focus_timer, 100, nullptr);
            else
                hide_tray_menu(app);
        }
        return 0;
    case WM_COMMAND:
        if (HIWORD(wparam) == BN_CLICKED)
            menu_action(app, LOWORD(wparam));
        return 0;
    case WM_DRAWITEM:
        paint_row(*menu, app, *reinterpret_cast<const DRAWITEMSTRUCT*>(lparam));
        return TRUE;
    case WM_ERASEBKGND:
        return 1;
    case WM_PAINT: {
        PAINTSTRUCT paint{};
        const HDC dc = BeginPaint(window, &paint);
        paint_menu(dc, *menu, app);
        EndPaint(window, &paint);
        return 0;
    }
    case WM_PRINTCLIENT:
        paint_menu(reinterpret_cast<HDC>(wparam), *menu, app);
        return 0;
    case WM_CLOSE:
        hide_tray_menu(app);
        return 0;
    case WM_NCDESTROY:
        delete static_cast<Menu*>(RemovePropW(window, menu_data));
        break;
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

} // namespace shelf
