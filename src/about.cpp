#include "app.hpp"

#include <commctrl.h>
#include <shellapi.h>
#include <windowsx.h>
#include <array>

namespace shelf {
namespace {

constexpr int dialog_width = 452, dialog_height = 231, close_id = 404, github_id = 405;
constexpr wchar_t github_profile[] = L"https://github.com/y-alshafai";
constexpr wchar_t about_data[] = L"QuietShelf.AboutData";

struct About {
    HWND window = nullptr, hot = nullptr;
    std::array<HWND, 6> rows{};
    UINT dpi = 96;
    HFONT heading = nullptr, normal = nullptr;

    ~About() { free_fonts(); }
    void free_fonts() {
        if (heading) DeleteObject(heading);
        if (normal) DeleteObject(normal);
    }
    int px(int value) const { return scale(value, dpi); }
};

struct Row { int x, y, width, height; };
constexpr std::array content{
    Row{21, 14, 374, 31},
    Row{22, 52, 408, 18},
    Row{22, 82, 408, 54},
    Row{22, 137, 408, 53},
    Row{404, 13, 30, 30},
    Row{22, 194, 146, 24},
};

const wchar_t* row_text(const State& app, std::size_t index) {
    constexpr Text ids[]{Text::about_credit, Text::about_intro, Text::about_help, Text::close};
    if (index == 0)
        return L"Quiet Shelf";
    if (index == content.size() - 1)
        return L"GitHub · y-alshafai";
    return app.text(ids[index - 1]);
}

About* data(HWND window) {
    return static_cast<About*>(GetPropW(window, about_data));
}

LRESULT CALLBACK track_about_button(HWND window, UINT message, WPARAM wparam, LPARAM lparam, UINT_PTR, DWORD_PTR) {
    if (auto* ui = data(GetParent(window))) {
        if (message == WM_MOUSEMOVE && ui->hot != window) {
            if (ui->hot)
                InvalidateRect(ui->hot, nullptr, FALSE);
            ui->hot = window;
            TRACKMOUSEEVENT track{sizeof(track), TME_LEAVE, window, 0};
            TrackMouseEvent(&track);
            InvalidateRect(window, nullptr, FALSE);
        } else if (message == WM_MOUSELEAVE && ui->hot == window) {
            ui->hot = nullptr;
            InvalidateRect(window, nullptr, FALSE);
        }
    }
    return DefSubclassProc(window, message, wparam, lparam);
}

void arrange(About& ui, State& app) {
    ui.free_fonts();
    ui.heading = font(ui.dpi, 21, FW_SEMIBOLD);
    ui.normal = font(ui.dpi, 13);
    glass_frame(ui.window, app.colors, false);
    shape_window(ui.window, ui.px(dialog_width), ui.px(dialog_height), ui.px(36));
    SetWindowTextW(ui.window, app.text(Text::about_title));
    for (std::size_t i = 0; i < content.size(); ++i) {
        const auto row = content[i];
        const int x = app.rtl() ? dialog_width - row.x - row.width : row.x;
        SetWindowTextW(ui.rows[i], row_text(app, i));
        MoveWindow(ui.rows[i], ui.px(x), ui.px(row.y), ui.px(row.width), ui.px(row.height), TRUE);
    }
    RedrawWindow(ui.window, nullptr, nullptr, RDW_INVALIDATE | RDW_ALLCHILDREN);
}

void paint_row(About& ui, const State& app, const DRAWITEMSTRUCT& item) {
    const auto& style = app.colors;
    const auto index = static_cast<std::size_t>(item.CtlID - 400);
    if (index >= content.size())
        return;
    auto rect = item.rcItem;
    glass(item.hDC, rect, style, ui.dpi, ui.px(content[index].y));
    if (item.CtlID == close_id) {
        const bool focused = (item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT)) == ODS_FOCUS;
        if (ui.hot == item.hwndItem || focused)
            rounded(item.hDC, rect, ui.px(18), style.lift, focused ? style.mint : style.lift);
        close_glyph(item.hDC, rect, ui.dpi, style.text);
    } else if (item.CtlID == github_id) {
        const bool focused = (item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT)) == ODS_FOCUS;
        pill(item.hDC, rect, style, ui.hot == item.hwndItem ? style.edge : style.lift, focused);
        write_text(item.hDC, rect, row_text(app, index), ui.normal, style.text, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    } else if (index == 2 || index == 3) {
        write_paragraph(item.hDC, rect, row_text(app, index), ui.normal, style.text, app.rtl());
    } else {
        write_text(item.hDC, rect, row_text(app, index), index ? ui.normal : ui.heading, index == 1 ? style.muted : style.text,
            DT_SINGLELINE | DT_VCENTER | (app.rtl() ? DT_RTLREADING | DT_RIGHT : 0));
    }
}

void paint(HDC dc, About& ui, const Palette& style) {
    RECT rect{};
    GetClientRect(ui.window, &rect);
    glass(dc, rect, style, ui.dpi);
    glass_edge(dc, rect, ui.px(36), style.edge);
}

} // namespace

void open_about(State& app) {
    if (app.about) {
        SetForegroundWindow(app.about);
        return;
    }
    const auto box = centered_surface(dialog_width, dialog_height);
    hide_panel(app, true);
    app.about = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT,
        about_class, app.text(Text::about_title), WS_POPUP | WS_CLIPCHILDREN, box.left, box.top,
        box.right - box.left, box.bottom - box.top, app.manager ? app.manager : app.host,
        nullptr, app.instance, &app);
    if (app.about) {
        refresh_about(app);
        SendMessageW(app.about, WM_CHANGEUISTATE, MAKEWPARAM(UIS_SET, UISF_HIDEFOCUS), 0);
        ShowWindow(app.about, SW_SHOW);
        SetForegroundWindow(app.about);
        SetFocus(GetDlgItem(app.about, close_id));
    }
}

void refresh_about(State& app) {
    if (auto* ui = data(app.about))
        arrange(*ui, app);
}

LRESULT CALLBACK about_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == WM_NCCREATE)
        initialize_state(window, lparam);
    if (!GetWindowLongPtrW(window, GWLP_USERDATA))
        return DefWindowProcW(window, message, wparam, lparam);
    auto& app = state(window);
    if (message == WM_CREATE) {
        auto ui = std::make_unique<About>();
        ui->window = window;
        ui->dpi = GetDpiForWindow(window);
        for (std::size_t i = 0; i < content.size(); ++i) {
            const bool action = i + 400 == close_id || i + 400 == github_id;
            ui->rows[i] = CreateWindowExW(0, action ? L"BUTTON" : L"STATIC", row_text(app, i), WS_CHILD | WS_VISIBLE |
                (action ? (WS_TABSTOP | BS_OWNERDRAW) : SS_OWNERDRAW), 0, 0, 0, 0, window,
                reinterpret_cast<HMENU>(static_cast<INT_PTR>(i + 400)), app.instance, nullptr);
            if (!ui->rows[i])
                return -1;
            if (action)
                SetWindowSubclass(ui->rows[i], track_about_button, 1, 0);
        }
        if (!SetPropW(window, about_data, ui.get()))
            return -1;
        ui.release();
        return 0;
    }
    auto* ui = data(window);
    if (!ui)
        return DefWindowProcW(window, message, wparam, lparam);
    switch (message) {
    case WM_COMMAND:
        if (LOWORD(wparam) == close_id || LOWORD(wparam) == IDCANCEL)
            DestroyWindow(window);
        else if (LOWORD(wparam) == github_id && HIWORD(wparam) == BN_CLICKED &&
            reinterpret_cast<INT_PTR>(ShellExecuteW(window, L"open", github_profile, nullptr, nullptr, SW_SHOWNORMAL)) <= 32)
            error(window, app.text(Text::github_failed));
        return 0;
    case WM_DPICHANGED: {
        ui->dpi = LOWORD(wparam);
        const auto& box = *reinterpret_cast<const RECT*>(lparam);
        SetWindowPos(window, nullptr, box.left, box.top, box.right - box.left, box.bottom - box.top,
            SWP_NOZORDER | SWP_NOACTIVATE);
        arrange(*ui, app);
        return 0;
    }
    case WM_DRAWITEM:
        paint_row(*ui, app, *reinterpret_cast<const DRAWITEMSTRUCT*>(lparam));
        return TRUE;
    case WM_ERASEBKGND:
        return 1;
    case WM_PRINTCLIENT:
        paint(reinterpret_cast<HDC>(wparam), *ui, app.colors);
        return 0;
    case WM_PAINT: {
        PAINTSTRUCT ps{};
        const auto dc = BeginPaint(window, &ps);
        paint(dc, *ui, app.colors);
        EndPaint(window, &ps);
        return 0;
    }
    case WM_CLOSE:
        DestroyWindow(window);
        return 0;
    case WM_NCDESTROY:
        delete static_cast<About*>(RemovePropW(window, about_data));
        app.about = nullptr;
        break;
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

} // namespace shelf
