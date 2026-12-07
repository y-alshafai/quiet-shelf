#pragma once

#include <string>
#include <string_view>
#include <vector>

namespace shelf {

enum class Theme { system, light, dark };
enum class Language { english, french, arabic };
enum class Target { shell, file };

struct App {
    std::wstring name;
    std::wstring location;
    Target target = Target::shell;
};

inline constexpr int max_pins = 32;

struct Settings {
    std::vector<App> pins;
    Theme theme = Theme::dark;
    Language language = Language::english;
    int hover_ms = 220;
};

bool same_app(const App& a, const App& b);
bool local_path(std::wstring_view path);
bool launch_target(const App& app);
bool add_pin(Settings& settings, App app);
bool move_pin(Settings& settings, int index, int step);
std::wstring serialize(const Settings& settings);
bool deserialize(const std::wstring& data, Settings& settings);
int hover_option(int delay);
inline constexpr int hover_delays[] = {220, 450, 0};

struct Grid {
    int columns, tile_width, tile_height, gap, padding, header, footer, width, height;
    int row_width(int columns_in_row) const;
};

Grid fit_grid(int count, int work_width, int work_height);

struct Box { int left, top, right, bottom; };
Box position_panel(Box screen, Box work, Box icon, int width, int height, int gap);

} // namespace shelf
