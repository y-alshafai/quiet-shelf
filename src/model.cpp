#include "model.hpp"

#include <algorithm>
#include <array>
#include <cwctype>
#include <string_view>

namespace shelf {
namespace {

constexpr std::array theme_keys{L"system", L"light", L"dark"};
constexpr std::array language_keys{L"en", L"fr", L"ar"};

std::wstring_view word(std::wstring_view& input) {
    const auto first = input.find_first_not_of(L" \t\r\n");
    if (first == input.npos) {
        input = {};
        return {};
    }
    input.remove_prefix(first);
    const auto end = input.find_first_of(L" \t\r\n");
    const auto token = input.substr(0, end);
    input.remove_prefix(token.size());
    return token;
}

bool field(std::wstring_view& input, std::wstring& result) {
    const auto start = input.find_first_not_of(L" \t\r\n");
    if (start == input.npos)
        return false;
    input.remove_prefix(start);
    if (input.front() != L'"') {
        result = word(input);
        return !result.empty();
    }
    for (std::size_t i = 1; i < input.size(); ++i) {
        if (input[i] == L'"') {
            input.remove_prefix(i + 1);
            return true;
        }
        if (input[i] == L'\\' && ++i == input.size())
            break;
        result.push_back(input[i]);
    }
    return false;
}

void append_field(std::wstring& output, const std::wstring& value) {
    output += L" \"";
    for (const wchar_t ch : value) {
        if (ch == L'"' || ch == L'\\')
            output += L'\\';
        output += ch;
    }
    output += L'"';
}

}

bool same_app(const App& a, const App& b) {
    return a.target == b.target && std::equal(a.location.begin(), a.location.end(),
        b.location.begin(), b.location.end(), [](wchar_t x, wchar_t y) {
            return std::towlower(x) == std::towlower(y);
        });
}

namespace {

bool valid_components(std::wstring_view path) {
    if (path.empty() || path.find_first_of(L"/:\"<>|?*") != path.npos ||
        std::any_of(path.begin(), path.end(), [](wchar_t ch) { return ch < L' '; }))
        return false;
    for (auto part = path; !part.empty();) {
        const auto end = part.find(L'\\');
        const auto name = part.substr(0, end);
        if (name.empty() || name.back() == L'.' || name.back() == L' ')
            return false;
        if (end == part.npos)
            return true;
        part.remove_prefix(end + 1);
    }
    return false;
}

bool program_suffix(std::wstring_view path) {
    if (path.size() < 5)
        return false;
    const auto suffix = path.substr(path.size() - 4);
    const auto matches = [&](std::wstring_view expected) {
        return std::equal(suffix.begin(), suffix.end(), expected.begin(),
            [](wchar_t a, wchar_t b) { return std::towlower(a) == b; });
    };
    return matches(L".exe") || matches(L".lnk");
}

}

bool local_path(std::wstring_view path) {
    if (path.size() < 3)
        return false;
    const wchar_t drive = path.front();
    return ((drive >= L'A' && drive <= L'Z') || (drive >= L'a' && drive <= L'z')) &&
        path[1] == L':' && path[2] == L'\\' && (path.size() == 3 || valid_components(path.substr(3)));
}

bool launch_target(const App& app) {
    if (app.target == Target::file || local_path(app.location))
        return local_path(app.location) && program_suffix(app.location);
    return valid_components(app.location);
}

bool add_pin(Settings& settings, App app) {
    if (app.name.empty() || app.name.size() > 512 ||
        app.location.empty() || app.location.size() > 32767 ||
        !launch_target(app) || settings.pins.size() >= max_pins)
        return false;
    if (std::ranges::any_of(settings.pins, [&](const App& pin) { return same_app(app, pin); }))
        return false;
    settings.pins.push_back(std::move(app));
    return true;
}

bool move_pin(Settings& settings, int index, int step) {
    const int size = static_cast<int>(settings.pins.size());
    if (index < 0 || index >= size || (step != -1 && step != 1) ||
        index + step < 0 || index + step >= size)
        return false;
    std::swap(settings.pins[index], settings.pins[index + step]);
    return true;
}

std::wstring serialize(const Settings& settings) {
    std::wstring output = L"QuietShelf 3\n";
    output += theme_keys[static_cast<std::size_t>(settings.theme)];
    output += L' ';
    output += std::to_wstring(settings.hover_ms);
    output += L' ';
    output += language_keys[static_cast<std::size_t>(settings.language)];
    output += L'\n';
    for (const auto& app : settings.pins) {
        output += app.target == Target::shell ? L"shell" : L"file";
        append_field(output, app.name);
        append_field(output, app.location);
        output += L'\n';
    }
    return output;
}

bool deserialize(const std::wstring& data, Settings& settings) {
    std::wstring_view input(data);
    if (word(input) != L"QuietShelf")
        return false;
    const auto version = word(input);
    const auto mode = word(input);
    const auto delay = word(input);
    Settings loaded;
    if (delay == L"0")
        loaded.hover_ms = 0;
    else if (delay == L"450")
        loaded.hover_ms = 450;
    else if (delay != L"220")
        return false;
    if (version == L"1") {
        if (mode != L"grid" && mode != L"orbit")
            return false;
    } else if (version == L"2" || version == L"3") {
        if (mode == L"greenish-dark") {
            loaded.theme = Theme::dark;
        } else {
            const auto key = std::find(theme_keys.begin(), theme_keys.end(), mode);
            if (key == theme_keys.end())
                return false;
            loaded.theme = static_cast<Theme>(key - theme_keys.begin());
        }
    } else {
        return false;
    }
    if (version == L"3") {
        const auto key = word(input);
        const auto match = std::find(language_keys.begin(), language_keys.end(), key);
        if (match == language_keys.end())
            return false;
        loaded.language = static_cast<Language>(match - language_keys.begin());
    }
    for (auto type = word(input); !type.empty(); type = word(input)) {
        App app;
        if ((type != L"shell" && type != L"file") || !field(input, app.name) || !field(input, app.location))
            return false;
        app.target = type == L"shell" ? Target::shell : Target::file;
        // Earlier portable copies accepted paths that the current launcher cannot open.
        if (!launch_target(app))
            continue;
        if (!add_pin(loaded, std::move(app)))
            return false;
    }
    settings = std::move(loaded);
    return true;
}

int hover_option(int delay) {
    return delay == 450 ? 1 : delay == 0 ? 2 : 0;
}

int Grid::row_width(int columns_in_row) const {
    return columns_in_row * tile_width + (columns_in_row - 1) * gap;
}

Grid fit_grid(int count, int work_width, int work_height) {
    const int padding = 12, gap = 4, header = 12, footer = 12;
    int columns = std::max(1, std::min(count, count <= 4 ? count : count <= 10 ? (count + 1) / 2
        : count <= 18 ? 6 : 8));
    const int available = std::max(1, work_width - 2 * padding);
    columns = std::min(columns, std::max(1, (available + gap) / 42));
    const int tile_width = std::min(64, (available - (columns - 1) * gap) / columns);
    const int rows = std::max(1, (count + columns - 1) / columns);
    const int tile_height = std::clamp((work_height - header - footer - (rows - 1) * gap) / rows, 1, 50);
    Grid grid{columns, tile_width, tile_height, gap, padding, header, footer, 0, 0};
    grid.width = std::min(work_width, std::max(226, grid.row_width(columns) + 2 * padding));
    grid.height = header + footer + (count ? rows * tile_height + (rows - 1) * gap : std::min(80, tile_height + 22));
    return grid;
}

Box position_panel(Box screen, Box work, Box icon, int width, int height, int gap) {
    const int x = (icon.right + icon.left) / 2;
    const int y = (icon.bottom + icon.top) / 2;
    int left = x - width / 2;
    int top = std::min(work.bottom, icon.top) - height - gap;
    if (work.top > screen.top && y < work.top) {
        top = std::max(work.top, icon.bottom) + gap;
    } else if (work.left > screen.left && x < work.left) {
        left = std::max(work.left, icon.right) + gap;
        top = y - height / 2;
    } else if (work.right < screen.right && x >= work.right) {
        left = std::min(work.right, icon.left) - width - gap;
        top = y - height / 2;
    } else if (top < work.top && icon.bottom + height + gap <= work.bottom) {
        top = icon.bottom + gap;
    }
    left = std::clamp(left, work.left + gap, std::max(work.left + gap, work.right - width - gap));
    top = std::clamp(top, work.top + gap, std::max(work.top + gap, work.bottom - height - gap));
    return {left, top, left + width, top + height};
}

} // namespace shelf
