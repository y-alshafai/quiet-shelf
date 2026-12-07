#include "app.hpp"
#include "scroll_rail.hpp"

#include <commdlg.h>
#include <commctrl.h>
#include <windowsx.h>
#include <algorithm>
#include <array>
#include <cwchar>

namespace shelf {
namespace {

constexpr int search_id = 200, installed_id = 201, pinned_id = 202, add_id = 203, browse_id = 204,
    remove_id = 205, up_id = 206, down_id = 207, refresh_id = 210, close_id = 211;
constexpr int client_width = 630, client_height = 329;
constexpr int list_y = 109, list_rows = 8, row_height = 20;
constexpr wchar_t manager_data[] = L"QuietShelf.ManagerData";
struct Action { int id; Text label; };
constexpr std::array actions{
    Action{add_id, Text::pin_selected}, Action{browse_id, Text::browse}, Action{refresh_id, Text::refresh},
    Action{up_id, Text::move_up}, Action{down_id, Text::move_down}, Action{remove_id, Text::remove},
    Action{close_id, Text::close},
};

struct Manager {
    HWND window = nullptr, hot = nullptr;
    std::array<HWND, close_id - search_id + 1> controls{};
    ScrollRail installed_rail, pinned_rail;
    std::vector<std::size_t> matches;
    UINT dpi = 0;
    HFONT heading = nullptr, normal = nullptr, strong = nullptr;
    HBRUSH edit_brush = nullptr;
    bool rtl = false;

    ~Manager() { clear_style(); }
    HWND child(int id) const { return controls[id - search_id]; }
    int px(int value) const { return scale(value, dpi); }
    RECT rect(int x, int y, int width, int height) const {
        if (rtl) x = client_width - x - width;
        return {px(x), px(y), px(x + width), px(y + height)};
    }
    UINT reading() const { return rtl ? DT_RTLREADING | DT_RIGHT : 0; }
    void clear_style() {
        if (heading) DeleteObject(heading);
        if (normal) DeleteObject(normal);
        if (strong) DeleteObject(strong);
        if (edit_brush) DeleteObject(edit_brush);
    }
};

Manager& manager(HWND window) {
    return *static_cast<Manager*>(GetPropW(window, manager_data));
}

int selected(HWND list) {
    return static_cast<int>(SendMessageW(list, LB_GETCURSEL, 0, 0));
}

void add_line(HWND list, const std::wstring& label) {
    SendMessageW(list, LB_ADDSTRING, 0, reinterpret_cast<LPARAM>(label.c_str()));
}

const App* selected_app(Manager& ui, const State& app) {
    const int row = selected(ui.child(installed_id));
    if (row < 0 || row >= static_cast<int>(ui.matches.size()))
        return nullptr;
    const auto index = ui.matches[row];
    return index < app.catalog.size() ? &app.catalog[index] : nullptr;
}

bool pinned(const State& app, const App& candidate) {
    return std::any_of(app.settings.pins.begin(), app.settings.pins.end(),
        [&](const App& pin) { return same_app(pin, candidate); });
}

void update_actions(Manager& ui, State& app) {
    const auto* candidate = selected_app(ui, app);
    const int pin = selected(ui.child(pinned_id));
    const auto count = static_cast<int>(app.settings.pins.size());
    EnableWindow(ui.child(add_id), candidate && count < max_pins && !pinned(app, *candidate));
    EnableWindow(ui.child(browse_id), count < max_pins);
    EnableWindow(ui.child(remove_id), pin >= 0);
    EnableWindow(ui.child(up_id), pin > 0);
    EnableWindow(ui.child(down_id), pin >= 0 && pin + 1 < count);
    EnableWindow(ui.child(refresh_id), !app.catalog_loading);
}

void update_catalog(Manager& ui, State& app) {
    wchar_t filter[257]{};
    GetWindowTextW(ui.child(search_id), filter, ARRAYSIZE(filter));
    HWND list = ui.child(installed_id);
    const int current = selected(list);
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    SendMessageW(list, LB_RESETCONTENT, 0, 0);
    ui.matches.clear();
    for (std::size_t i = 0; i < app.catalog.size(); ++i) {
        const auto& item = app.catalog[i];
        if (!*filter || FindNLSStringEx(LOCALE_NAME_USER_DEFAULT, FIND_FROMSTART | NORM_IGNORECASE,
            item.name.c_str(), static_cast<int>(item.name.size()), filter, -1, nullptr, nullptr, nullptr, 0) >= 0) {
            ui.matches.push_back(i);
            add_line(list, item.name);
        }
    }
    if (!ui.matches.empty())
        SendMessageW(list, LB_SETCURSEL, std::clamp(current, 0, static_cast<int>(ui.matches.size()) - 1), 0);
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    ui.installed_rail.sync();
    InvalidateRect(list, nullptr, TRUE);
    InvalidateRect(ui.window, nullptr, FALSE);
    update_actions(ui, app);
}

void update_pins(Manager& ui, State& app, int row) {
    HWND list = ui.child(pinned_id);
    SendMessageW(list, LB_RESETCONTENT, 0, 0);
    for (const auto& pin : app.settings.pins)
        add_line(list, pin.name);
    if (!app.settings.pins.empty())
        SendMessageW(list, LB_SETCURSEL, std::clamp(row, 0, static_cast<int>(app.settings.pins.size()) - 1), 0);
    ui.pinned_rail.sync();
    InvalidateRect(ui.window, nullptr, FALSE);
    update_actions(ui, app);
}

void add_app(Manager& ui, State& app, App item) {
    auto next = app.settings;
    if (!add_pin(next, std::move(item))) {
        error(ui.window, app.text(Text::duplicate));
        return;
    }
    if (app.apply(std::move(next), ui.window, true))
        update_pins(ui, app, static_cast<int>(app.settings.pins.size()) - 1);
}

void browse(Manager& ui, State& app) {
    std::wstring file(32768, L'\0');
    OPENFILENAMEW dialog{};
    dialog.lStructSize = sizeof(dialog);
    dialog.hwndOwner = ui.window;
    std::wstring filter(app.text(Text::local_apps));
    constexpr wchar_t patterns[] = L"\0*.exe;*.lnk\0";
    filter.append(patterns, ARRAYSIZE(patterns));
    dialog.lpstrFilter = filter.c_str();
    dialog.lpstrFile = file.data();
    dialog.nMaxFile = static_cast<DWORD>(file.size());
    dialog.lpstrTitle = app.text(Text::browse_title);
    dialog.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_NODEREFERENCELINKS | OFN_EXPLORER;
    if (GetOpenFileNameW(&dialog)) {
        file.resize(lstrlenW(file.c_str()));
        if (!can_pin_file(file)) {
            error(ui.window, app.text(Text::local_only));
            return;
        }
        auto name = file.substr(dialog.nFileOffset);
        if (dialog.nFileExtension && dialog.nFileExtension > dialog.nFileOffset)
            name.resize(dialog.nFileExtension - dialog.nFileOffset - 1);
        add_app(ui, app, {std::move(name), std::move(file), Target::file});
    }
}

void change_pin(Manager& ui, State& app, int id) {
    int row = selected(ui.child(pinned_id));
    if (row < 0 || row >= static_cast<int>(app.settings.pins.size()))
        return;
    auto next = app.settings;
    if (id == remove_id) {
        next.pins.erase(next.pins.begin() + row);
    } else {
        const int step = id == up_id ? -1 : 1;
        if (!move_pin(next, row, step))
            return;
        row += step;
    }
    if (app.apply(std::move(next), ui.window, true))
        update_pins(ui, app, row);
}

LRESULT CALLBACK track_action(HWND button, UINT message, WPARAM wparam, LPARAM lparam, UINT_PTR, DWORD_PTR) {
    if (const auto hwnd = GetParent(button); GetPropW(hwnd, manager_data)) {
        auto& ui = manager(hwnd);
        if (message == WM_MOUSEMOVE && ui.hot != button) {
            if (ui.hot)
                InvalidateRect(ui.hot, nullptr, FALSE);
            ui.hot = button;
            TRACKMOUSEEVENT track{sizeof(track), TME_LEAVE, button, 0};
            TrackMouseEvent(&track);
            InvalidateRect(button, nullptr, FALSE);
        } else if (message == WM_MOUSELEAVE && ui.hot == button) {
            ui.hot = nullptr;
            InvalidateRect(button, nullptr, FALSE);
        }
    }
    return DefSubclassProc(button, message, wparam, lparam);
}

LRESULT CALLBACK paint_search_hint(HWND edit, UINT message, WPARAM wparam, LPARAM lparam, UINT_PTR, DWORD_PTR) {
    const auto result = DefSubclassProc(edit, message, wparam, lparam);
    if ((message != WM_PAINT && message != WM_PRINTCLIENT) || GetWindowTextLengthW(edit) != 0)
        return result;
    const HWND owner = GetParent(edit);
    if (!GetPropW(owner, manager_data))
        return result;
    const auto& ui = manager(owner);
    const auto& app = state(owner);
    const auto& colors = app.colors;
    const HDC dc = message == WM_PAINT ? GetDC(edit) : reinterpret_cast<HDC>(wparam);
    if (dc) {
        RECT rect{};
        GetClientRect(edit, &rect);
        InflateRect(&rect, -ui.px(2), 0);
        write_text(dc, rect, app.text(Text::search), ui.normal, colors.muted,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | ui.reading());
        if (message == WM_PAINT)
            ReleaseDC(edit, dc);
    }
    return result;
}

void add_control(Manager& ui, State& app, int id, const wchar_t* type, const wchar_t* text, DWORD style) {
    const auto control = CreateWindowExW(0, type, text, WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
        0, 0, 0, 0, ui.window, reinterpret_cast<HMENU>(static_cast<INT_PTR>(id)), app.instance, nullptr);
    ui.controls[id - search_id] = control;
    if (control && style == BS_OWNERDRAW)
        SetWindowSubclass(control, track_action, 1, 0);
}

bool make_controls(Manager& ui, State& app) {
    constexpr DWORD list_style = LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT |
        WS_VSCROLL | WS_CLIPSIBLINGS;
    add_control(ui, app, search_id, L"EDIT", L"", ES_AUTOHSCROLL);
    SendMessageW(ui.child(search_id), EM_SETLIMITTEXT, 256, 0);
    add_control(ui, app, installed_id, L"LISTBOX", L"", list_style);
    for (const auto& action : actions)
        add_control(ui, app, action.id, L"BUTTON", app.text(action.label), BS_OWNERDRAW);
    add_control(ui, app, pinned_id, L"LISTBOX", L"", list_style);
    const int required[]{search_id, installed_id, pinned_id, add_id, browse_id, refresh_id, up_id, down_id,
        remove_id, close_id};
    if (!std::all_of(std::begin(required), std::end(required), [&](int id) { return ui.child(id) != nullptr; }))
        return false;
    SetWindowSubclass(ui.child(search_id), paint_search_hint, 1, 0);
    ui.installed_rail.attach(ui.window, ui.child(installed_id));
    ui.pinned_rail.attach(ui.window, ui.child(pinned_id));
    return true;
}

void move(Manager& ui, int id, int x, int y, int width, int height) {
    const RECT box = ui.rect(x, y, width, height);
    MoveWindow(ui.child(id), box.left, box.top, box.right - box.left, box.bottom - box.top, TRUE);
}

void apply_style(Manager& ui, State& app) {
    ui.rtl = app.rtl();
    ui.clear_style();
    ui.heading = font(ui.dpi, 20, FW_SEMIBOLD);
    ui.normal = font(ui.dpi, 12);
    ui.strong = font(ui.dpi, 13, FW_SEMIBOLD);
    ui.edit_brush = CreateSolidBrush(app.colors.tile);
    glass_frame(ui.window, app.colors, false);
    shape_window(ui.window, ui.px(client_width), ui.px(client_height), ui.px(36));
    for (auto handle : ui.controls) {
        if (handle)
            SendMessageW(handle, WM_SETFONT, reinterpret_cast<WPARAM>(ui.normal), FALSE);
    }
    for (const auto& action : actions)
        SetWindowTextW(ui.child(action.id), app.text(action.label));
    const HWND edit = ui.child(search_id);
    const auto edit_style = GetWindowLongPtrW(edit, GWL_STYLE);
    SetWindowLongPtrW(edit, GWL_STYLE, (edit_style & ~static_cast<LONG_PTR>(ES_RIGHT)) | (ui.rtl ? ES_RIGHT : 0));
    const auto edit_extra = GetWindowLongPtrW(edit, GWL_EXSTYLE);
    SetWindowLongPtrW(edit, GWL_EXSTYLE, (edit_extra & ~static_cast<LONG_PTR>(WS_EX_RTLREADING)) |
        (ui.rtl ? WS_EX_RTLREADING : 0));
    for (const int id : {installed_id, pinned_id}) {
        const auto list = ui.child(id);
        const auto extra = GetWindowLongPtrW(list, GWL_EXSTYLE);
        SetWindowLongPtrW(list, GWL_EXSTYLE, (extra & ~static_cast<LONG_PTR>(WS_EX_LEFTSCROLLBAR)) |
            (ui.rtl ? WS_EX_LEFTSCROLLBAR : 0));
        SetWindowPos(list, nullptr, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        SendMessageW(list, LB_SETITEMHEIGHT, 0, ui.px(row_height));
    }
    move(ui, search_id, 29, 61, 264, 20);
    const int pane_height = list_rows * ui.px(row_height);
    for (const int id : {installed_id, pinned_id}) {
        const int x = id == installed_id ? 21 : 327;
        const auto box = ui.rect(x, list_y + 3, 282, 0);
        MoveWindow(ui.child(id), box.left, box.top, box.right - box.left, pane_height, TRUE);
    }
    move(ui, add_id, 18, 286, 91, 24);
    move(ui, browse_id, 115, 286, 70, 24);
    move(ui, refresh_id, 191, 286, 65, 24);
    move(ui, up_id, 324, 286, 76, 24);
    move(ui, down_id, 406, 286, 84, 24);
    move(ui, remove_id, 496, 286, 68, 24);
    move(ui, close_id, 580, 11, 33, 30);
    const auto thumb = app.colors.contrast ? app.colors.text : mix(app.colors.tile, app.colors.muted, 55);
    ui.installed_rail.colors(app.colors.tile, thumb, app.colors.mint);
    ui.pinned_rail.colors(app.colors.tile, thumb, app.colors.mint);
    ui.installed_rail.sync();
    ui.pinned_rail.sync();
    RedrawWindow(ui.window, nullptr, nullptr, RDW_INVALIDATE | RDW_ALLCHILDREN);
}

void paint_list(Manager& ui, State& app, const DRAWITEMSTRUCT& item) {
    const auto colors = app.colors;
    const auto rect = item.rcItem;
    fill(item.hDC, rect, colors.tile);
    const std::size_t row = item.itemID;
    const App* entry = nullptr;
    if (item.CtlID == installed_id && row < ui.matches.size() && ui.matches[row] < app.catalog.size())
        entry = &app.catalog[ui.matches[row]];
    else if (item.CtlID == pinned_id && row < app.settings.pins.size())
        entry = &app.settings.pins[row];
    if (!entry)
        return;
    if (item.itemState & ODS_SELECTED) {
        RECT selection = rect;
        InflateRect(&selection, -ui.px(2), -ui.px(1));
        rounded(item.hDC, selection, selection.bottom - selection.top, colors.lift, colors.lift);
        if (item.itemState & ODS_FOCUS)
            outline(item.hDC, selection, selection.bottom - selection.top, colors.mint);
    }
    RECT label = rect;
    label.left += ui.px(9);
    label.right -= ui.px(7);
    write_text(item.hDC, label, entry->name.c_str(), ui.normal, colors.text,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | ui.reading());
}

void paint_action(Manager& ui, State& app, const DRAWITEMSTRUCT& item) {
    const auto colors = app.colors;
    RECT rect = item.rcItem;
    const bool disabled = (item.itemState & ODS_DISABLED) != 0;
    const bool focused = (item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT)) == ODS_FOCUS;
    const bool active = !disabled && (ui.hot == item.hwndItem || (item.itemState & ODS_SELECTED));
    POINT offset{0, 0};
    MapWindowPoints(item.hwndItem, ui.window, &offset, 1);
    glass(item.hDC, rect, colors, ui.dpi, offset.y);
    InflateRect(&rect, -ui.px(1), -ui.px(1));
    if (item.CtlID == close_id) {
        if (active || focused)
            rounded(item.hDC, rect, ui.px(17), colors.lift, focused ? colors.mint : colors.lift);
        close_glyph(item.hDC, rect, ui.dpi, colors.text);
        return;
    }
    pill(item.hDC, rect, colors, disabled ? colors.tile : active ? colors.edge : colors.lift, focused);
    wchar_t label[64]{};
    GetWindowTextW(item.hwndItem, label, ARRAYSIZE(label));
    write_text(item.hDC, rect, label, ui.normal, disabled ? colors.muted : colors.text,
        DT_SINGLELINE | DT_VCENTER | DT_CENTER | (ui.rtl ? DT_RTLREADING : 0));
}

void paint_manager(HDC dc, Manager& ui, State& app) {
    const auto colors = app.colors;
    RECT client{};
    GetClientRect(ui.window, &client);
    glass(dc, client, colors, ui.dpi);
    glass_edge(dc, client, ui.px(36), colors.edge);
    write_text(dc, ui.rect(20, 10, 365, 31), L"Quiet Shelf", ui.heading, colors.text, DT_SINGLELINE | DT_VCENTER | ui.reading());
    if (app.load_result == LoadResult::invalid)
        write_text(dc, ui.rect(220, 14, 354, 23), app.text(Text::settings_missing), ui.normal, colors.muted,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | (ui.rtl ? DT_RTLREADING : DT_RIGHT));
    rounded(dc, ui.rect(18, 54, 288, 33), ui.px(19), colors.tile, colors.edge);
    const auto catalog_title = app.catalog_loading ? Text::catalogue_loading
        : app.catalog.empty() ? Text::catalogue_unavailable
        : ui.matches.empty() ? Text::no_matches : Text::installed;
    write_text(dc, ui.rect(19, 88, 288, 20), app.text(catalog_title), ui.strong, colors.text,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | ui.reading());
    write_text(dc, ui.rect(325, 88, 184, 20), app.text(Text::pinned), ui.strong, colors.text,
        DT_SINGLELINE | DT_VCENTER | ui.reading());
    wchar_t count[96]{};
    std::swprintf(count, ARRAYSIZE(count), app.text(Text::pin_count), static_cast<int>(app.settings.pins.size()));
    write_text(dc, ui.rect(503, 88, 109, 20), count, ui.normal, colors.muted,
        DT_SINGLELINE | DT_VCENTER | (ui.rtl ? DT_RTLREADING : DT_RIGHT));
    for (const int x : {18, 324}) {
        RECT pane = ui.rect(x, list_y, 288, 0);
        pane.bottom = ui.px(list_y + 3) + list_rows * ui.px(row_height) + ui.px(3);
        rounded(dc, pane, ui.px(11), colors.tile, colors.edge);
    }
}

LRESULT command(Manager& ui, State& app, int id, int notice) {
    if (id == search_id && notice == EN_CHANGE)
        update_catalog(ui, app);
    if (id == installed_id || id == pinned_id)
        update_actions(ui, app);
    if ((id == add_id && notice == BN_CLICKED) || (id == installed_id && notice == LBN_DBLCLK)) {
        if (const auto* item = selected_app(ui, app); item && IsWindowEnabled(ui.child(add_id)))
            add_app(ui, app, *item);
    }
    if (notice == BN_CLICKED) {
        switch (id) {
        case browse_id: browse(ui, app); break;
        case remove_id: case up_id: case down_id: change_pin(ui, app, id); break;
        case refresh_id: app.start_catalog(); update_catalog(ui, app); break;
        case close_id: case IDCANCEL: DestroyWindow(ui.window); break;
        }
    }
    return 0;
}

} // namespace

void open_manager(State& app) {
    hide_tray_menu(app);
    if (app.manager) {
        SetForegroundWindow(app.manager);
        return;
    }
    const auto bounds = centered_surface(client_width, client_height);
    hide_panel(app, true);
    app.manager = CreateWindowExW(WS_EX_LAYERED | WS_EX_CONTROLPARENT | WS_EX_APPWINDOW,
        manager_class, app.text(Text::manage), WS_POPUP | WS_CLIPCHILDREN,
        bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top,
        nullptr, nullptr, app.instance, &app);
    if (app.manager) {
        if (!app.catalog_loaded)
            app.start_catalog();
        refresh_manager(app);
        ShowWindow(app.manager, SW_SHOW);
        SetForegroundWindow(app.manager);
        SetFocus(manager(app.manager).child(search_id));
    }
}

void refresh_manager(State& app) {
    if (!app.manager)
        return;
    auto& ui = manager(app.manager);
    SetWindowTextW(app.manager, app.text(Text::manage));
    apply_style(ui, app);
    update_pins(ui, app, selected(ui.child(pinned_id)));
    update_catalog(ui, app);
}

LRESULT CALLBACK manager_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == WM_NCCREATE)
        initialize_state(window, lparam);
    if (!GetWindowLongPtrW(window, GWLP_USERDATA))
        return DefWindowProcW(window, message, wparam, lparam);
    auto& app = state(window);
    if (message == WM_CREATE) {
        auto ui = std::make_unique<Manager>();
        ui->window = window;
        ui->dpi = GetDpiForWindow(window);
        if (!make_controls(*ui, app) || !SetPropW(window, manager_data, ui.get()))
            return -1;
        ui.release();
        return 0;
    }
    if (!GetPropW(window, manager_data))
        return DefWindowProcW(window, message, wparam, lparam);
    auto& ui = manager(window);
    switch (message) {
    case WM_COMMAND:
        return command(ui, app, LOWORD(wparam), HIWORD(wparam));
    case WM_DPICHANGED: {
        ui.dpi = LOWORD(wparam);
        const auto& box = *reinterpret_cast<const RECT*>(lparam);
        SetWindowPos(window, nullptr, box.left, box.top, box.right - box.left, box.bottom - box.top,
            SWP_NOZORDER | SWP_NOACTIVATE);
        apply_style(ui, app);
        return 0;
    }
    case WM_NCHITTEST: {
        POINT p{GET_X_LPARAM(lparam), GET_Y_LPARAM(lparam)};
        ScreenToClient(window, &p);
        const bool drag = ui.rtl ? p.x > ui.px(56) : p.x < ui.px(574);
        return p.y >= 0 && p.y < ui.px(44) && drag ? HTCAPTION : HTCLIENT;
    }
    case WM_DRAWITEM: {
        const auto& item = *reinterpret_cast<const DRAWITEMSTRUCT*>(lparam);
        if (item.CtlType == ODT_LISTBOX)
            paint_list(ui, app, item);
        else
            paint_action(ui, app, item);
        return TRUE;
    }
    case WM_CTLCOLORLISTBOX:
    case WM_CTLCOLOREDIT:
        SetBkColor(reinterpret_cast<HDC>(wparam), app.colors.tile);
        SetTextColor(reinterpret_cast<HDC>(wparam), app.colors.text);
        return reinterpret_cast<LRESULT>(ui.edit_brush);
    case WM_ERASEBKGND:
        return 1;
    case WM_PRINTCLIENT:
        paint_manager(reinterpret_cast<HDC>(wparam), ui, app);
        return 0;
    case WM_PAINT: {
        PAINTSTRUCT paint{};
        const HDC dc = BeginPaint(window, &paint);
        paint_manager(dc, ui, app);
        EndPaint(window, &paint);
        return 0;
    }
    case WM_CLOSE:
        DestroyWindow(window);
        return 0;
    case WM_NCDESTROY:
        delete static_cast<Manager*>(RemovePropW(window, manager_data));
        app.manager = nullptr;
        break;
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

} // namespace shelf
