#pragma once

#include "style.hpp"
#include "strings.hpp"
#include "windows.hpp"
#include <memory>
#include <mutex>

namespace shelf {

inline constexpr wchar_t host_class[] = L"QuietShelf.Host";
inline constexpr wchar_t panel_class[] = L"QuietShelf.Panel";
inline constexpr wchar_t manager_class[] = L"QuietShelf.Manager";
inline constexpr wchar_t menu_class[] = L"QuietShelf.Menu";
inline constexpr wchar_t about_class[] = L"QuietShelf.About";
inline constexpr UINT tray_event = WM_APP + 1;
inline constexpr UINT catalog_ready = WM_APP + 2;
inline constexpr UINT show_existing = WM_APP + 3;
inline constexpr UINT load_panel_icons = WM_APP + 4;
inline constexpr UINT show_about_existing = WM_APP + 5;
inline constexpr UINT hover_timer = 1;
inline constexpr UINT leave_timer = 2;
inline constexpr UINT tray_retry_timer = 3;
inline constexpr UINT leave_interval = 100;
inline constexpr UINT tray_id = 1;

struct CatalogJob {
    std::mutex lock;
    HWND receiver = nullptr;
    std::vector<App> result;
};

struct State {
    HINSTANCE instance;
    HWND host = nullptr, panel = nullptr, manager = nullptr, menu = nullptr, submenu = nullptr, about = nullptr;
    HICON icon = nullptr;
    Settings settings = starter_settings();
    LoadResult load_result = LoadResult::missing;
    Palette colors = palette(settings.theme);
    int pin_revision = 0;
    int tray_attempts = 0;
    bool hover_pending = false;
    bool activated = false;
    ULONGLONG hover_pause_until = 0;
    ULONGLONG outside_since = 0;
    UINT taskbar_created = RegisterWindowMessageW(L"TaskbarCreated");
    bool catalog_loading = false;
    bool catalog_loaded = false;
    std::vector<App> catalog;
    std::shared_ptr<CatalogJob> catalog_job = std::make_shared<CatalogJob>();

    explicit State(HINSTANCE module) : instance(module) {}
    bool apply(Settings next, HWND owner, bool pins_changed = false);
    bool change_theme(Theme theme, HWND owner);
    bool change_language(Language language, HWND owner);
    const wchar_t* text(Text id) const { return tr(settings.language, id); }
    bool rtl() const { return settings.language == Language::arabic; }
    void start_catalog();
    void finish_catalog();
};

State& state(HWND window);
void initialize_state(HWND window, LPARAM parameter);
void error(HWND owner, const std::wstring& message);
bool tray_bounds(State& app, RECT& box);
void show_panel(State& app, bool activate);
void hide_panel(State& app, bool pause_hover = false);
bool panel_keys(State& app, MSG& msg);
void show_tray_menu(State& app, POINT cursor);
void hide_tray_menu(State& app);
bool menu_keys(State& app, MSG& msg);
void open_manager(State& app);
void refresh_manager(State& app);
void open_about(State& app);
void refresh_about(State& app);
LRESULT CALLBACK panel_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam);
LRESULT CALLBACK manager_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam);
LRESULT CALLBACK menu_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam);
LRESULT CALLBACK about_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam);

} // namespace shelf
