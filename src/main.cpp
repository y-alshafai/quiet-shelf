#include "app.hpp"

#include <commctrl.h>
#include <shellapi.h>
#include <windowsx.h>
#include <thread>

namespace shelf {
namespace {

void tray_registration(State& app) {
    NOTIFYICONDATAW data{};
    data.cbSize = sizeof(data);
    data.hWnd = app.host;
    data.uID = tray_id;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = tray_event;
    data.hIcon = app.icon;
    lstrcpynW(data.szTip, L"Quiet Shelf", ARRAYSIZE(data.szTip));
    if (Shell_NotifyIconW(NIM_ADD, &data)) {
        data.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
        KillTimer(app.host, tray_retry_timer);
        return;
    }
    if (++app.tray_attempts < 15)
        SetTimer(app.host, tray_retry_timer, 1000, nullptr);
    else
        KillTimer(app.host, tray_retry_timer);
}

void clear_hover(State& app) {
    app.hover_pending = false;
    KillTimer(app.host, hover_timer);
}

void arm_hover(State& app) {
    if (app.hover_pending || !app.settings.hover_ms || app.manager || app.about || app.menu || IsWindowVisible(app.panel) ||
        GetTickCount64() < app.hover_pause_until)
        return;
    app.hover_pending = SetTimer(app.host, hover_timer, app.settings.hover_ms, nullptr) != 0;
}

bool pointer_on_icon(State& app) {
    POINT cursor{};
    RECT icon{};
    return GetCursorPos(&cursor) && tray_bounds(app, icon) && PtInRect(&icon, cursor);
}

void hover_leave(State& app) {
    POINT cursor{};
    RECT box{};
    if (!GetCursorPos(&cursor) || !GetWindowRect(app.panel, &box))
        return;
    const UINT dpi = GetDpiForWindow(app.panel);
    InflateRect(&box, scale(7, dpi), scale(7, dpi));
    if (PtInRect(&box, cursor) || pointer_on_icon(app)) {
        app.outside_since = 0;
        return;
    }
    const auto now = GetTickCount64();
    if (!app.outside_since)
        app.outside_since = now;
    else if (now - app.outside_since >= 300)
        hide_panel(app);
}

LRESULT CALLBACK host_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == WM_NCCREATE)
        initialize_state(window, lparam);
    if (!GetWindowLongPtrW(window, GWLP_USERDATA))
        return DefWindowProcW(window, message, wparam, lparam);
    auto& app = state(window);
    if (message == app.taskbar_created && app.taskbar_created) {
        app.tray_attempts = 0;
        tray_registration(app);
        return 0;
    }
    switch (message) {
    case tray_event:
        switch (LOWORD(lparam)) {
        case WM_MOUSEMOVE:
        case NIN_POPUPOPEN:
            arm_hover(app);
            break;
        case NIN_POPUPCLOSE:
            clear_hover(app);
            break;
        case NIN_SELECT:
        case NIN_KEYSELECT:
        case WM_LBUTTONUP:
            clear_hover(app);
            show_panel(app, true);
            break;
        case WM_CONTEXTMENU:
            clear_hover(app);
            show_tray_menu(app, POINT{GET_X_LPARAM(wparam), GET_Y_LPARAM(wparam)});
            break;
        }
        return 0;
    case WM_TIMER:
        if (wparam == hover_timer) {
            clear_hover(app);
            if (pointer_on_icon(app) && !app.manager && !app.about && !app.menu)
                show_panel(app, false);
        } else if (wparam == leave_timer && !app.activated) {
            hover_leave(app);
        } else if (wparam == tray_retry_timer) {
            tray_registration(app);
        }
        return 0;
    case catalog_ready:
        app.finish_catalog();
        return 0;
    case show_existing:
        show_panel(app, true);
        return 0;
    case show_about_existing:
        open_about(app);
        return 0;
    case WM_THEMECHANGED:
    case WM_SETTINGCHANGE:
    case WM_SYSCOLORCHANGE:
        app.colors = palette(app.settings.theme);
        hide_tray_menu(app);
        if (app.manager)
            refresh_manager(app);
        if (app.about)
            refresh_about(app);
        if (IsWindowVisible(app.panel))
            show_panel(app, app.activated);
        return 0;
    case WM_CLOSE:
        DestroyWindow(window);
        return 0;
    case WM_DESTROY: {
        hide_tray_menu(app);
        if (app.manager)
            DestroyWindow(app.manager);
        if (app.about)
            DestroyWindow(app.about);
        {
            std::lock_guard guard(app.catalog_job->lock);
            app.catalog_job->receiver = nullptr;
        }
        NOTIFYICONDATAW data{};
        data.cbSize = sizeof(data);
        data.hWnd = window;
        data.uID = tray_id;
        Shell_NotifyIconW(NIM_DELETE, &data);
        PostQuitMessage(0);
        return 0;
    }
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

bool register_window(HINSTANCE instance, const wchar_t* name, WNDPROC procedure, HICON icon) {
    WNDCLASSEXW type{};
    type.cbSize = sizeof(type);
    type.hInstance = instance;
    type.lpszClassName = name;
    type.lpfnWndProc = procedure;
    type.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    type.hIcon = icon;
    type.hIconSm = icon;
    return RegisterClassExW(&type) != 0;
}

} // namespace

State& state(HWND window) {
    return *reinterpret_cast<State*>(GetWindowLongPtrW(window, GWLP_USERDATA));
}

void initialize_state(HWND window, LPARAM parameter) {
    const auto* create = reinterpret_cast<const CREATESTRUCTW*>(parameter);
    SetWindowLongPtrW(window, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(create->lpCreateParams));
}

void error(HWND owner, const std::wstring& message) {
    MessageBoxW(owner, message.c_str(), L"Quiet Shelf", MB_OK | MB_ICONWARNING | MB_SETFOREGROUND);
}

bool State::apply(Settings next, HWND owner, bool pins_changed) {
    if (!write_settings(next)) {
        error(owner, text(Text::save_failed));
        return false;
    }
    settings = std::move(next);
    if (pins_changed)
        ++pin_revision;
    load_result = LoadResult::loaded;
    return true;
}

bool State::change_theme(Theme theme, HWND owner) {
    if (theme == settings.theme)
        return true;
    auto next = settings;
    next.theme = theme;
    if (!apply(std::move(next), owner))
        return false;
    colors = palette(theme);
    if (manager)
        refresh_manager(*this);
    if (about)
        refresh_about(*this);
    if (IsWindowVisible(panel))
        show_panel(*this, activated);
    return true;
}

bool State::change_language(Language language, HWND owner) {
    if (language == settings.language)
        return true;
    auto next = settings;
    next.language = language;
    if (!apply(std::move(next), owner))
        return false;
    if (manager)
        refresh_manager(*this);
    if (about)
        refresh_about(*this);
    if (IsWindowVisible(panel))
        show_panel(*this, activated);
    return true;
}

void State::start_catalog() {
    if (catalog_loading)
        return;
    catalog_loading = true;
    const auto job = catalog_job;
    {
        std::lock_guard guard(job->lock);
        job->receiver = host;
    }
    try {
        std::thread([job] {
            std::vector<App> found;
            const HRESULT com = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
            if (SUCCEEDED(com)) {
                try { found = installed_apps(); } catch (...) {}
                CoUninitialize();
            }
            std::lock_guard guard(job->lock);
            job->result = std::move(found);
            if (job->receiver)
                PostMessageW(job->receiver, catalog_ready, 0, 0);
        }).detach();
    } catch (...) {
        catalog_loading = false;
        catalog_loaded = true;
    }
}

void State::finish_catalog() {
    {
        std::lock_guard guard(catalog_job->lock);
        catalog = std::move(catalog_job->result);
    }
    catalog_loading = false;
    catalog_loaded = true;
    if (manager)
        refresh_manager(*this);
}

bool tray_bounds(State& app, RECT& box) {
    NOTIFYICONIDENTIFIER icon{};
    icon.cbSize = sizeof(icon);
    icon.hWnd = app.host;
    icon.uID = tray_id;
    return SUCCEEDED(Shell_NotifyIconGetRect(&icon, &box)) && box.right > box.left && box.bottom > box.top;
}

} // namespace shelf

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, PWSTR args, int) {
    using namespace shelf;
    if (!supported_windows()) {
        error(nullptr, L"Quiet Shelf requires Windows 11.");
        return 1;
    }
    SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    const bool about_requested = lstrcmpW(args, L"--about") == 0;
    const bool show_requested = lstrcmpW(args, L"--show") == 0;
    const bool startup_requested = lstrcmpW(args, L"--startup") == 0;
    const HANDLE instance_lock = CreateMutexW(nullptr, FALSE, L"Local\\QuietShelf.Demo");
    if (!instance_lock)
        return 1;
    if (GetLastError() == ERROR_ALREADY_EXISTS) {
        if (const HWND previous = FindWindowW(host_class, nullptr); previous && !startup_requested) {
            DWORD process_id = 0;
            GetWindowThreadProcessId(previous, &process_id);
            AllowSetForegroundWindow(process_id);
            PostMessageW(previous, about_requested ? show_about_existing : show_existing, 0, 0);
        }
        CloseHandle(instance_lock);
        return 0;
    }
    const HRESULT com = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    if (FAILED(com)) {
        CloseHandle(instance_lock);
        return 1;
    }
    INITCOMMONCONTROLSEX controls{sizeof(controls), ICC_WIN95_CLASSES};
    InitCommonControlsEx(&controls);
    State app(instance);
    app.icon = LoadIconW(instance, MAKEINTRESOURCEW(101));
    if (!app.icon)
        app.icon = LoadIconW(nullptr, IDI_APPLICATION);
    app.load_result = read_settings(app.settings);
    app.colors = palette(app.settings.theme);
    if (register_window(instance, host_class, host_proc, app.icon) &&
        register_window(instance, panel_class, panel_proc, app.icon) &&
        register_window(instance, menu_class, menu_proc, app.icon) &&
        register_window(instance, about_class, about_proc, app.icon) &&
        register_window(instance, manager_class, manager_proc, app.icon)) {
        app.host = CreateWindowExW(WS_EX_TOOLWINDOW, host_class, L"Quiet Shelf tray", WS_POPUP,
            0, 0, 0, 0, nullptr, nullptr, instance, &app);
    }
    if (app.host) {
        tray_registration(app);
        if (about_requested)
            open_about(app);
        else if (show_requested)
            show_panel(app, true);
        MSG msg{};
        while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
            if (menu_keys(app, msg) || panel_keys(app, msg) || (app.about && IsDialogMessageW(app.about, &msg)) ||
                (app.manager && IsDialogMessageW(app.manager, &msg)))
                continue;
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    } else {
        error(nullptr, L"Quiet Shelf could not create the tray window.");
    }
    CoUninitialize();
    CloseHandle(instance_lock);
    return app.host ? 0 : 1;
}
