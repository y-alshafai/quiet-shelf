#include "../src/model.hpp"

#include <cassert>
#include <iostream>

int main() {
    using namespace shelf;
    Settings settings;
    assert(add_pin(settings, {L"Café \"Studio\"", L"C:\\Program Files\\\u6587\\Demo.lnk", Target::file}));
    assert(!add_pin(settings, {L"Network", L"\\\\host\\share\\Remote.exe", Target::file}));
    assert(!add_pin(settings, {L"Relative", L"..\\app.exe", Target::file}));
    assert(!add_pin(settings, {L"Device path", L"\\\\?\\C:\\app.exe", Target::file}));
    assert(!add_pin(settings, {L"Stream", L"C:\\app.exe:payload.exe", Target::file}));
    assert(!add_pin(settings, {L"Program URL", L"https://example.org/program", Target::shell}));
    assert(!add_pin(settings, {L"ClickOnce", L"C:\\Folder\\Install.appref-ms", Target::file}));
    assert(!add_pin(settings, {L"Parent path", L"C:\\Folder\\..\\Run.exe", Target::shell}));
    assert(launch_target({L"Browser", L"308046B0AF4A39CB;PrivateBrowsingAUMID"}));
    assert(!add_pin(settings, {L"Different label", L"c:\\program files\\\u6587\\demo.LNK", Target::file}));
    assert(add_pin(settings, {L"Calculator", L"Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"}));
    assert(move_pin(settings, 1, -1));
    assert(!move_pin(settings, 0, -1));
    assert(!move_pin(settings, 10, -1));
    settings.theme = Theme::dark;
    settings.hover_ms = 450;
    Settings loaded;
    assert(deserialize(serialize(settings), loaded));
    assert(loaded.pins[1].name == settings.pins[1].name && same_app(loaded.pins[1], settings.pins[1]));
    assert(loaded.theme == Theme::dark && loaded.hover_ms == 450);
    for (const Theme theme : {Theme::system, Theme::light, Theme::dark}) {
        settings.theme = theme;
        assert(deserialize(serialize(settings), loaded) && loaded.theme == theme);
    }
    Settings legacy;
    assert(deserialize(L"QuietShelf 1\r\norbit 450\r\nshell \"Calculator\" \"Calculator.App\"\r\n", legacy));
    assert(legacy.pins.size() == 1 && legacy.hover_ms == 450 && legacy.theme == Theme::dark);
    assert(deserialize(L"QuietShelf 2\ngreenish-dark 450\nshell \"Calculator\" \"Calculator.App\"\n", legacy));
    assert(legacy.theme == Theme::dark && legacy.pins.size() == 1 && legacy.hover_ms == 450);
    assert(serialize(legacy).find(L"\ndark 450 en\n") != std::wstring::npos);
    for (const Language language : {Language::english, Language::french, Language::arabic}) {
        legacy.language = language;
        Settings localized;
        assert(deserialize(serialize(legacy), localized) && localized.language == language &&
            localized.theme == Theme::dark && localized.pins.size() == 1);
    }
    assert(deserialize(L"QuietShelf 2\ndark 220\nfile \"Old\" \"https://unsupported.local/app\"\n"
                       L"shell \"Calculator\" \"Calculator.App\"\n", legacy));
    assert(legacy.pins.size() == 1 && legacy.pins.front().name == L"Calculator");
    assert(!deserialize(L"QuietShelf 2\ngrid 220", loaded));
    assert(!deserialize(L"QuietShelf 1\ngrid 100", loaded));
    assert(!deserialize(L"QuietShelf 1\ngrid 220\nfile \"Incomplete", loaded));
    assert(loaded.pins.size() == 2);
    for (int i = 2; i < max_pins; ++i)
        assert(add_pin(loaded, {L"Demo", std::to_wstring(i)}));
    assert(!add_pin(loaded, {L"Additional", L"other"}));
    assert(deserialize(serialize(loaded), settings) && settings.pins.size() == max_pins);

    const Box screen{0, 0, 1280, 800};
    auto panel = position_panel(screen, {0, 0, 1280, 760}, {1150, 768, 1170, 790}, 350, 250, 8);
    assert(panel.right == 1272 && panel.bottom == 752);
    panel = position_panel(screen, {0, 40, 1280, 800}, {1100, 0, 1120, 40}, 350, 250, 8);
    assert(panel.top == 48);
    panel = position_panel(screen, {40, 0, 1280, 800}, {0, 90, 40, 110}, 350, 250, 8);
    assert(panel.left == 48);
    panel = position_panel(screen, {0, 0, 1240, 800}, {1240, 660, 1280, 680}, 350, 250, 8);
    assert(panel.right == 1232);
    panel = position_panel({-1280, 0, 0, 800}, {-1280, 0, 0, 760},
        {-1270, 768, -1250, 785}, 350, 250, 8);
    assert(panel.left == -1272);

    const auto ten = fit_grid(10, 1024, 600);
    assert(ten.columns == 5 && ten.height == 128 && ten.width == 360);
    const auto full = fit_grid(max_pins, 1024, 600);
    assert(full.columns == 8 && full.height < 300 && full.width < 600);
    const auto compact = fit_grid(max_pins, 300, 220);
    const int compact_rows = (max_pins + compact.columns - 1) / compact.columns;
    assert(compact.height <= 220 && compact.width <= 300 && compact.tile_height >= 20);
    assert(compact.header + compact_rows * compact.tile_height + (compact_rows - 1) * compact.gap ==
        compact.height - compact.footer);
    std::cout << "Pins, theme migration, single-grid layout, and monitor placement passed\n";
}
