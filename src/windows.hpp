#pragma once

#include "model.hpp"
#include <windows.h>

namespace shelf {

std::wstring executable_path();
std::wstring settings_path();
Settings starter_settings();
enum class LoadResult { loaded, missing, invalid };
LoadResult read_settings(Settings& settings);
bool write_settings(const Settings& settings);
bool supported_windows();
bool can_pin_file(const std::wstring& path);
enum class SetupResult { opened, not_installed, failed };
SetupResult open_startup_setup(HWND owner);
std::vector<App> installed_apps();
bool launch(const App& app);
HBITMAP app_bitmap(const App& app, int size);
HICON app_icon(const App& app);

} // namespace shelf
