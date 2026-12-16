"""Verify the release on an interactive Windows ARM64 desktop."""

import ctypes
from ctypes import wintypes as w
from pathlib import Path
import argparse
import os
import shutil
import struct
import subprocess
import time
import winreg

user = ctypes.WinDLL("user32", use_last_error=True)
shell = ctypes.WinDLL("shell32", use_last_error=True)
kernel = ctypes.WinDLL("kernel32", use_last_error=True)
gdi = ctypes.WinDLL("gdi32", use_last_error=True)
dwm = ctypes.WinDLL("dwmapi", use_last_error=True)
wp, lp = ctypes.c_size_t, ctypes.c_ssize_t


def api(module, name, result, *arguments):
    func = getattr(module, name)
    func.restype, func.argtypes = result, arguments
    return func


find = api(user, "FindWindowW", w.HWND, w.LPCWSTR, w.LPCWSTR)
child = api(user, "GetDlgItem", w.HWND, w.HWND, ctypes.c_int)
visible = api(user, "IsWindowVisible", w.BOOL, w.HWND)
enabled = api(user, "IsWindowEnabled", w.BOOL, w.HWND)
rect = api(user, "GetWindowRect", w.BOOL, w.HWND, ctypes.POINTER(w.RECT))
foreground = api(user, "GetForegroundWindow", w.HWND)
focus_window = api(user, "SetForegroundWindow", w.BOOL, w.HWND)
window_class = api(user, "GetClassNameW", ctypes.c_int, w.HWND, w.LPWSTR, ctypes.c_int)
control_id = api(user, "GetDlgCtrlID", ctypes.c_int, w.HWND)
enum_callback = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, lp)
enum_children = api(user, "EnumChildWindows", w.BOOL, w.HWND, enum_callback, lp)
cursor = api(user, "GetCursorPos", w.BOOL, ctypes.POINTER(w.POINT))
move = api(user, "SetCursorPos", w.BOOL, ctypes.c_int, ctypes.c_int)
mouse = api(user, "mouse_event", None, w.DWORD, w.DWORD, w.DWORD, w.DWORD, wp)
raw_post = api(user, "PostMessageW", w.BOOL, w.HWND, w.UINT, wp, lp)
raw_send = api(user, "SendMessageTimeoutW", lp, w.HWND, w.UINT, wp, lp, w.UINT, w.UINT, ctypes.POINTER(wp))
proc_times = api(kernel, "GetProcessTimes", w.BOOL, w.HANDLE, *([ctypes.POINTER(w.FILETIME)] * 4))
process_arch = api(kernel, "IsWow64Process2", w.BOOL, w.HANDLE, ctypes.POINTER(w.USHORT), ctypes.POINTER(w.USHORT))
get_alpha = api(user, "GetLayeredWindowAttributes", w.BOOL, w.HWND, ctypes.POINTER(w.DWORD),
                ctypes.POINTER(w.BYTE), ctypes.POINTER(w.DWORD))
get_window_region = api(user, "GetWindowRgn", ctypes.c_int, w.HWND, w.HANDLE)
create_region = api(gdi, "CreateRectRgn", w.HANDLE, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int)
inside_region = api(gdi, "PtInRegion", w.BOOL, w.HANDLE, ctypes.c_int, ctypes.c_int)
delete_object = api(gdi, "DeleteObject", w.BOOL, w.HANDLE)
region_box = api(gdi, "GetRgnBox", ctypes.c_int, w.HANDLE, ctypes.POINTER(w.RECT))
dwm_attribute = api(dwm, "DwmGetWindowAttribute", ctypes.c_long, w.HWND, w.DWORD, ctypes.c_void_p, w.DWORD)
window_long = api(user, "GetWindowLongPtrW", lp, w.HWND, ctypes.c_int)
is_window = api(user, "IsWindow", w.BOOL, w.HWND)
window_at_point = api(user, "WindowFromPoint", w.HWND, w.POINT)
create_window = api(user, "CreateWindowExW", w.HWND, w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD,
                    ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, w.HWND, w.HANDLE, w.HANDLE, lp)
set_position = api(user, "SetWindowPos", w.BOOL, w.HWND, w.HWND, ctypes.c_int, ctypes.c_int,
                   ctypes.c_int, ctypes.c_int, w.UINT)
destroy_window = api(user, "DestroyWindow", w.BOOL, w.HWND)
update_window = api(user, "UpdateWindow", w.BOOL, w.HWND)
is_gui_message = api(user, "PeekMessageW", w.BOOL, ctypes.POINTER(w.MSG), w.HWND, w.UINT, w.UINT, w.UINT)
dispatch_message = api(user, "DispatchMessageW", lp, ctypes.POINTER(w.MSG))
api(user, "SetProcessDpiAwarenessContext", w.BOOL, w.HANDLE)(ctypes.c_void_p(-4))


class IconIdentity(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("window", w.HWND), ("id", w.UINT), ("guid", ctypes.c_byte * 16)]


icon_rect = api(shell, "Shell_NotifyIconGetRect", ctypes.c_long, ctypes.POINTER(IconIdentity), ctypes.POINTER(w.RECT))


def send(hwnd, message, value=0, param=0):
    result = wp()
    if not raw_send(hwnd, message, value, param, 2, 4000, ctypes.byref(result)):
        raise ctypes.WinError(ctypes.get_last_error())
    return lp(result.value).value


def post(hwnd, message, value=0, param=0):
    return raw_post(hwnd, message, value, param)


def set_text(hwnd, value):
    data = ctypes.create_unicode_buffer(value)
    send(hwnd, 0xC, 0, ctypes.addressof(data))


def get_text(hwnd):
    data = ctypes.create_unicode_buffer(512)
    send(hwnd, 0xD, len(data), ctypes.addressof(data))
    return data.value


def list_text(hwnd, index):
    length = send(hwnd, 0x18A, index)
    assert length >= 0
    data = ctypes.create_unicode_buffer(length + 1)
    send(hwnd, 0x189, index, ctypes.addressof(data))
    return data.value


def wait_for(predicate, name, seconds=6):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        result = predicate()
        if result:
            return result
        time.sleep(0.05)
    raise AssertionError(name)


def bounds(hwnd):
    result = w.RECT()
    assert rect(hwnd, ctypes.byref(result))
    return result.left, result.top, result.right, result.bottom


def visible_window(window_class_name, title=None):
    hwnd = find(window_class_name, title)
    return hwnd if visible(hwnd) else None


def click(x, y):
    move(x, y)
    time.sleep(0.08)
    mouse(2, 0, 0, 0, 0)
    mouse(4, 0, 0, 0, 0)


def click_control(hwnd):
    left, top, right, bottom = bounds(hwnd)
    click((left + right) // 2, (top + bottom) // 2)


def verify_glass(hwnd):
    alpha = w.BYTE()
    assert get_alpha(hwnd, None, ctypes.byref(alpha), None)
    assert alpha.value in (233, 255), "glass opacity follows Windows' transparency setting"
    shape = create_region(0, 0, 1, 1)
    try:
        assert get_window_region(hwnd, shape)
        assert not inside_region(shape, 0, 0) and inside_region(shape, 32, 32), "surface has rounded corners"
        box = w.RECT()
        assert region_box(shape, ctypes.byref(box))
        left, top, right, bottom = bounds(hwnd)
        assert (box.left, box.top, box.right, box.bottom) == (0, 0, right - left, bottom - top)
    finally:
        delete_object(shape)
    native_frame = w.BOOL()
    assert dwm_attribute(hwnd, 1, ctypes.byref(native_frame), ctypes.sizeof(native_frame)) == 0
    assert not native_frame.value, "the glass is the only frame"


def capture(hwnd, path):
    try:
        from PIL import ImageGrab
    except ImportError:
        return
    time.sleep(0.3)
    ImageGrab.grab(bbox=bounds(hwnd), all_screens=True).save(path)


def verify_palette(hwnd, path, color):
    capture(hwnd, path)
    from PIL import Image

    with Image.open(path) as panel:
        expected = tuple(bytes.fromhex(color))
        assert panel.convert("RGB").getpixel((panel.width // 2, 5)) == expected, str(path)


def audit_corners(hwnd, path, light_backing=False):
    try:
        from PIL import ImageGrab
    except ImportError:
        return
    left, top, right, bottom = bounds(hwnd)
    shape = create_region(0, 0, 1, 1)
    assert get_window_region(hwnd, shape), f"rounded window still exists: {bool(is_window(hwnd))}"
    # A non-activating solid rectangle is placed immediately below the app.
    board_style = 0x88000006 if light_backing else 0x88000004
    board = create_window(0x08000080 | (window_long(hwnd, -20) & 8), "STATIC", "", board_style,
                          left - 12, top - 12, right - left + 24, bottom - top + 24, None, None, None, 0)
    assert board
    try:
        assert set_position(board, hwnd, left - 12, top - 12, right - left + 24, bottom - top + 24, 0x50)
        update_window(board)
        msg = w.MSG()
        while is_gui_message(ctypes.byref(msg), board, 0, 0, 1):
            dispatch_message(ctypes.byref(msg))
        time.sleep(0.3)
        shot = ImageGrab.grab(bbox=(left, top, right, bottom), all_screens=True).convert("RGB")
        shot.save(path)
        background = shot.getpixel((1, 1))
        assert (min(background) > 210 if light_backing else max(background) < 150), "the backing shows beyond the corner"
        width, height = shot.size
        near_corners = []
        for x in range(1, 23):
            for y in range(1, 23):
                near_corners.extend(((x, y), (width - 1 - x, y), (x, height - 1 - y),
                                     (width - 1 - x, height - 1 - y)))
        edge = [(x, y) for x, y in near_corners if inside_region(shape, x, y) and
                any(not inside_region(shape, x + dx, y + dy) for dx, dy in ((-2, 0), (2, 0), (0, -2), (0, 2)))]
        assert len(edge) > 20, "four corner arcs were sampled"
        assert max(max(shot.getpixel(p)) for p in edge) < 150, "the glass edge contains no white fringe"
    finally:
        destroy_window(board)
        delete_object(shape)


def total_cpu(handle):
    times = [w.FILETIME() for _ in range(4)]
    assert proc_times(handle, *[ctypes.byref(t) for t in times])
    return sum((t.dwHighDateTime << 32) + t.dwLowDateTime for t in times[2:]) / 10_000_000


def launch_shelf(exe, *arguments):
    return subprocess.Popen([str(exe), *arguments], cwd=exe.parent)


def tray_anchor(host):
    identity = IconIdentity(ctypes.sizeof(IconIdentity), host, 1)
    result = w.RECT()
    status = icon_rect(ctypes.byref(identity), ctypes.byref(result))
    print(f"Tray icon rectangle: HRESULT {status:#x}, {result.left}, {result.top}, {result.right}, {result.bottom}",
          flush=True)
    return result


def activate_overflow():
    command = r"""
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::RootElement
$class = [System.Windows.Automation.AutomationElement]::ClassNameProperty
$condition = [System.Windows.Automation.PropertyCondition]::new($class,'Shell_TrayWnd')
$tray = $root.FindFirst([System.Windows.Automation.TreeScope]::Children,$condition)
$name = [System.Windows.Automation.AutomationElement]::NameProperty
$condition = [System.Windows.Automation.PropertyCondition]::new($name,'Show Hidden Icons')
$button = $tray.FindFirst([System.Windows.Automation.TreeScope]::Descendants,$condition)
if ($button) { $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
"""
    subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", command],
                   check=True, creationflags=subprocess.CREATE_NO_WINDOW, timeout=15)


def tray_point(host):
    a = tray_anchor(host)
    if not visible(find("TopLevelWindowForOverflowXamlIsland", None)):
        activate_overflow()
        time.sleep(0.5)
        a = tray_anchor(host)
    return (a.left + a.right) // 2, (a.top + a.bottom) // 2


def hover_tray(host):
    x, y = tray_point(host)
    fg = foreground()
    for shift in (-16, 16, -18):
        move(x - 39, y)
        time.sleep(0.10)
        move(x + shift, y - 4)
        time.sleep(0.12)
        move(x, y)
        mouse(1, 1, 0, 0, 0)
        end = time.monotonic() + 1.8
        while time.monotonic() < end:
            panel = find("QuietShelf.Panel", None)
            if visible(panel):
                assert foreground() == fg, "hover leaves the current window focused"
                return panel
            time.sleep(0.05)
    if os.environ.get("QUIET_SHELF_TEST_SHELL_MESSAGES") == "1":
        print("Sending the Shell hover message after simulated pointer input", flush=True)
        post(host, 0x8001, (x & 0xFFFF) | ((y & 0xFFFF) << 16), 0x0200)
        panel = wait_for(lambda: visible_window("QuietShelf.Panel"), "tray hover message opens the shelf")
        assert foreground() == fg, "hover leaves the current window focused"
        return panel
    raise AssertionError("real pointer hover opens the tray shelf")


def right_click_tray(host):
    x, y = tray_point(host)
    move(x, y)
    time.sleep(0.15)
    mouse(8, 0, 0, 0, 0)
    mouse(16, 0, 0, 0, 0)
    shown = lambda: visible_window("QuietShelf.Menu", "Quiet Shelf menu")
    try:
        menu = wait_for(shown, "real tray right-click opens its menu", 2)
    except AssertionError:
        if os.environ.get("QUIET_SHELF_TEST_SHELL_MESSAGES") != "1":
            raise
        print("Sending the Shell context-menu message after simulated pointer input", flush=True)
        post(host, 0x8001, (x & 0xFFFF) | ((y & 0xFFFF) << 16), 0x007B)
        menu = wait_for(shown, "tray context-menu message opens its menu")
    left, top, right, bottom = bounds(menu)
    move(left + 8, top + (bottom - top) // 2)
    time.sleep(0.10)
    return wait_for(shown, "tray menu stays open as the pointer enters")


def open_submenu(host, control, title):
    menu = right_click_tray(host)
    click_control(child(menu, control))
    return wait_for(lambda: visible_window("QuietShelf.Menu", title), f"{title} opens as a rounded submenu")


def verify_languages(exe, host, panel, path, folder):
    language = open_submenu(host, 317, "Language")
    assert [get_text(child(language, idx)) for idx in range(340, 343)] == ["English", "Français", "العربية"]
    click_control(child(language, 341))
    wait_for(lambda: "\nstone-gray dark 450 fr\n" in path.read_text(encoding="utf-8"), "French preference saves")
    assert launch_shelf(exe, "--about").wait(8) == 0
    about = wait_for(lambda: visible_window("QuietShelf.About"), "French About opens")
    assert get_text(child(about, 401)).startswith("Version 0.2.0")
    assert "zone de notification" in get_text(child(about, 403))
    capture(about, folder / "about-fr.png")
    send(child(about, 404), 0xF5)

    language = open_submenu(host, 317, "Langue")
    click_control(child(language, 342))
    wait_for(lambda: "\nstone-gray dark 450 ar\n" in path.read_text(encoding="utf-8"), "Arabic preference saves")
    assert launch_shelf(exe, "--about").wait(8) == 0
    about = wait_for(lambda: visible_window("QuietShelf.About"), "Arabic About opens")
    assert get_text(child(about, 401)).startswith("الإصدار")
    assert bounds(child(about, 404))[0] < bounds(child(about, 400))[0], "Arabic mirrors About controls"
    capture(about, folder / "about-ar.png")
    send(child(about, 404), 0xF5)
    assert launch_shelf(exe, "--show").wait(8) == 0
    wait_for(lambda: visible(panel), "Arabic grid opens")
    assert bounds(child(panel, 120))[0] > bounds(child(panel, 121))[0], "Arabic mirrors pin order"
    menu = right_click_tray(host)
    assert get_text(child(menu, 311)) == "إدارة التطبيقات"
    click_control(child(menu, 311))
    manager = wait_for(lambda: visible_window("QuietShelf.Manager"), "Arabic app manager opens")
    assert get_text(child(manager, 204)) == "استعراض…"
    assert bounds(child(manager, 201))[0] > bounds(child(manager, 202))[0], "Arabic mirrors app lists"
    wait_for(lambda: send(child(manager, 201), 0x18B) > 20, "installed apps load in Arabic")
    capture(manager, folder / "manager-ar.png")
    send(child(manager, 211), 0xF5)
    language = open_submenu(host, 317, "اللغة")
    click_control(child(language, 340))
    wait_for(lambda: "\nstone-gray dark 450 en\n" in path.read_text(encoding="utf-8"), "English preference saves")


def assert_grid(panel, count):
    left, top, right, bottom = bounds(panel)
    rows = {}
    for i in range(count):
        tile = child(panel, 120 + i)
        assert tile and visible(tile) and get_text(tile), f"pin {i + 1} is visible"
        x1, y1, x2, y2 = bounds(tile)
        assert left <= x1 < x2 <= right and top <= y1 < y2 <= bottom, "pin fits in the one window"
        rows.setdefault(y1, []).append((x1, x2))
    for items in rows.values():
        assert all(pair[0][1] <= pair[1][0] for pair in zip(items, items[1:])), "tiles in each row are separate"
    assert not any(child(panel, id) for id in (100, 101, 102, 103, 104)), "hover grid has only the pinned apps"
    return tuple(map(len, rows.values()))


def scroll_rail_for(manager, list_box):
    _, list_top, list_right, list_bottom = bounds(list_box)
    rail = child(manager, 240)
    if rail and visible(rail):
        left, top, _, bottom = bounds(rail)
        if left == list_right and top == list_top and bottom == list_bottom:
            return rail
    return None


def verify_scroll(manager, list_box, folder):
    assert window_long(list_box, -20) & 0x200 == 0, "list has no native white edge"
    rail = wait_for(lambda: scroll_rail_for(manager, list_box), "a themed scrollbar aligns with the installed app list")
    x, y, right, bottom = bounds(rail)
    capture(manager, folder / "manager-dark.png")
    before = send(list_box, 0x18E)
    send(list_box, 0x20A, (0x10000 - 120) << 16)
    wait_for(lambda: send(list_box, 0x18E) > before, "mouse wheel advances the scroll rail")
    point = w.POINT((x + right) // 2, bottom - 12)
    assert window_at_point(point) == rail, "the themed scrollbar receives pointer input"
    click(point.x, point.y)
    wait_for(lambda: send(list_box, 0x18E) > 20, "the slim scroll rail accepts pointer input")
    previous = send(list_box, 0x18E)
    move(point.x, point.y)
    mouse(2, 0, 0, 0, 0)
    time.sleep(0.10)
    move(point.x, y + 12)
    mouse(1, 1, 0, 0, 0)
    time.sleep(0.15)
    mouse(4, 0, 0, 0, 0)
    wait_for(lambda: send(list_box, 0x18E) < previous, "dragging the rail scrolls toward the first app")
    send(list_box, 0x197, 0)
    assert send(list_box, 0x18E) == 0


def make_fixture(folder):
    shortcut = folder / "Local Demo App.lnk"
    marker = folder / "launch-ok.txt"
    command = r"""
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($env:QS_TEST_LINK)
$link.TargetPath = "$env:SystemRoot\System32\cmd.exe"
$link.Arguments = '/d /c type nul > "' + $env:QS_TEST_MARKER + '"'
$link.WindowStyle = 7
$link.Save()
"""
    subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", command],
                   env={**os.environ, "QS_TEST_LINK": str(shortcut), "QS_TEST_MARKER": str(marker)},
                   check=True, creationflags=subprocess.CREATE_NO_WINDOW, timeout=15)
    return shortcut, marker


def pin_fixture(settings, shortcut):
    post(child(settings, 204), 0xF5)
    dialog = wait_for(lambda: find("#32770", "Pin an app or shortcut"), "Browse opens the Windows file picker")
    wait_for(lambda: visible(dialog), "file picker finishes opening")
    controls = []

    @enum_callback
    def visit(hwnd, _):
        name = ctypes.create_unicode_buffer(256)
        window_class(hwnd, name, len(name))
        controls.append((control_id(hwnd), name.value, hwnd))
        return True

    enum_children(dialog, visit, 0)
    entry = next((hwnd for id, name, hwnd in controls if id in (1148, 1152) and name == "Edit"), None)
    if not entry:
        entry = next((hwnd for id, name, hwnd in controls if name == "Edit" and visible(hwnd)), None)
    accept = next((hwnd for id, name, hwnd in controls if id == 1 and name == "Button"), None)
    assert entry and accept, f"file name and Open controls exist: {[(id, name) for id, name, _ in controls]}"
    set_text(entry, str(shortcut))
    assert get_text(entry) == str(shortcut)
    time.sleep(0.25)
    post(accept, 0xF5)
    wait_for(lambda: not visible(dialog), "file picker accepts shortcut")


RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"


def startup_value():
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN) as key:
        try:
            return winreg.QueryValueEx(key, "QuietShelf")[0]
        except FileNotFoundError:
            return None


def check_architecture(proc, exe, expected_machine):
    simulated, native = w.USHORT(), w.USHORT()
    assert process_arch(proc._handle, ctypes.byref(simulated), ctypes.byref(native))
    query_image = api(kernel, "QueryFullProcessImageNameW", w.BOOL, w.HANDLE, w.DWORD, w.LPWSTR, ctypes.POINTER(w.DWORD))
    name = ctypes.create_unicode_buffer(32768)
    size = w.DWORD(len(name))
    assert query_image(proc._handle, 0, name, ctypes.byref(size)) and Path(name.value).samefile(exe)
    # Windows on Arm may report an x64-emulated process as non-WOW64.
    reported = (simulated.value or native.value) == expected_machine
    assert reported or (expected_machine, simulated.value, native.value) == (0x8664, 0, 0xAA64)
    print(f"Verified image machine 0x{expected_machine:04x} runs on Windows host 0x{native.value:04x}", flush=True)


def desktop_test(exe, folder, expected_machine, quick=False):
    for window in ("QuietShelf.Host", "QuietShelf.Panel", "QuietShelf.Manager"):
        assert not find(window, None), "Close any running Quiet Shelf demo before testing."
    previous_startup = startup_value()
    original = w.POINT()
    cursor(ctypes.byref(original))
    original_window = foreground()
    proc = launch_shelf(exe)
    try:
        host = wait_for(lambda: find("QuietShelf.Host", None), "tray host starts")
        check_architecture(proc, exe, expected_machine)
        if quick:
            assert launch_shelf(exe, "--about").wait(8) == 0
            about = wait_for(lambda: visible_window("QuietShelf.About"), "About opens on this architecture")
            assert "Release 0.2.0" in get_text(child(about, 401))
            assert "y-alshafai" in get_text(child(about, 405))
            send(child(about, 404), 0xF5)
            assert launch_shelf(exe, "--show").wait(8) == 0
            panel = wait_for(lambda: visible_window("QuietShelf.Panel"), "grid opens on this architecture")
            assert assert_grid(panel, 6) == (3, 3)
            old_calculator = find(None, "Calculator")
            send(child(panel, 122), 0xF5)
            wait_for(lambda: not visible(panel), "launcher closes after clicking Calculator")
            calculator = wait_for(lambda: find(None, "Calculator"), "Calculator opens", 12)
            if not old_calculator:
                post(calculator, 0x10)
            assert startup_value() == previous_startup
            print("Architecture smoke passed", flush=True)
            return
        time.sleep(1)
        cpu = total_cpu(proc._handle)
        start = time.monotonic()
        time.sleep(12)
        elapsed = time.monotonic() - start
        idle = total_cpu(proc._handle) - cpu
        print(f"Fresh tray idle: {idle*1000:.3f} ms CPU / {elapsed:.3f} seconds", flush=True)
        assert idle < 0.020, "Tray idle CPU exceeded 20 ms over 12 seconds"
        shortcut, marker = make_fixture(folder)
        panel = hover_tray(host)
        assert get_text(child(panel, 122)) == "Calculator"
        verify_glass(panel)
        assert assert_grid(panel, 6) == (3, 3)
        left, top, right, bottom = bounds(panel)
        move(left + 32, top + 23)
        mouse(1, 1, 0, 0, 0)
        time.sleep(0.5)
        assert visible(panel), "the panel stays open when the pointer travels from the tray"
        audit_corners(panel, folder / "grid-dark-corners.png")
        audit_corners(panel, folder / "grid-on-light-corners.png", light_backing=True)
        move(left - 30, top - 30)
        wait_for(lambda: not visible(panel), "the shelf closes after the pointer leaves")
        menu = right_click_tray(host)
        verify_glass(menu)
        assert get_text(child(menu, 312)) == "Start with Windows…"
        audit_corners(menu, folder / "menu-dark-corners.png")
        click_control(child(menu, 313))
        appearance = wait_for(lambda: visible_window("QuietShelf.Menu", "Appearance"), "Appearance opens as a rounded submenu")
        verify_glass(appearance)
        assert [get_text(child(appearance, id)) for id in range(320, 325)] == ["System", "Light", "Dark", "Stone Gray", "Night Sky"]
        capture(appearance, folder / "appearance.png")
        click_control(child(appearance, 321))
        path = exe.parent / "QuietShelf.settings"
        wait_for(lambda: path.is_file() and "light 220" in path.read_text(encoding="utf-8"),
                 "the right-click submenu applies and saves Light")
        assert not find("QuietShelf.Menu", None), "choosing a theme dismisses the menu"
        assert launch_shelf(exe).wait(5) == 0
        wait_for(lambda: visible(panel), "same instance reopens the transformed shelf")
        verify_palette(panel, folder / "stone-gray-light.png", "f8f9fc")
        appearance = open_submenu(host, 313, "Appearance")
        click_control(child(appearance, 324))
        wait_for(lambda: "\nnight-sky light 220 en\n" in path.read_text(encoding="utf-8"), "Night Sky preserves the light mode")
        assert launch_shelf(exe).wait(5) == 0
        wait_for(lambda: visible(panel), "Night Sky light grid opens")
        verify_palette(panel, folder / "night-sky-light.png", "ffffff")
        appearance = open_submenu(host, 313, "Appearance")
        click_control(child(appearance, 322))
        wait_for(lambda: "\nnight-sky dark 220 en\n" in path.read_text(encoding="utf-8"), "Night Sky switches to dark")
        assert launch_shelf(exe).wait(5) == 0
        wait_for(lambda: visible(panel), "Night Sky dark grid opens")
        verify_palette(panel, folder / "night-sky-dark.png", "151518")
        appearance = open_submenu(host, 313, "Appearance")
        click_control(child(appearance, 323))
        wait_for(lambda: "\nstone-gray dark 220 en\n" in path.read_text(encoding="utf-8"), "Stone Gray preserves dark mode")
        assert launch_shelf(exe).wait(5) == 0
        wait_for(lambda: visible(panel), "Stone Gray dark grid opens")
        verify_palette(panel, folder / "stone-gray-dark.png", "15181a")
        options = open_submenu(host, 316, "Panel options")
        assert [get_text(child(options, id)) for id in range(330, 333)] == ["Quick hover", "Longer hover", "Click only"]
        click_control(child(options, 331))
        wait_for(lambda: "\nstone-gray dark 450 en\n" in path.read_text(encoding="utf-8"), "Panel options saves the hover timing")

        menu = right_click_tray(host)
        click_control(child(menu, 315))
        about = wait_for(lambda: visible_window("QuietShelf.About"), "About opens from the tray")
        verify_glass(about)
        assert "Built by Yamen Alshafai" in get_text(child(about, 401))
        assert "Release 0.2.0" in get_text(child(about, 401))
        assert "y-alshafai" in get_text(child(about, 405))
        assert "Quiet Switch and Quiet Processes" in get_text(child(about, 402))
        audit_corners(about, folder / "about-dark.png")
        click_control(child(about, 404))
        wait_for(lambda: not visible(about), "About close button works")
        verify_languages(exe, host, panel, path, folder)

        menu = right_click_tray(host)
        click_control(child(menu, 311))
        settings = wait_for(lambda: visible_window("QuietShelf.Manager"), "app manager opens")
        verify_glass(settings)
        assert not child(settings, 208), "automatic sign-in was removed from settings"
        search, installed, pins = (child(settings, i) for i in [200, 201, 202])
        catalog_count = wait_for(lambda: send(installed, 0x18B) > 20 and send(installed, 0x18B), "installed app catalog loads")
        print(f"Windows catalog: {catalog_count} apps", flush=True)
        verify_scroll(settings, installed, folder)
        set_text(search, "zzzzzz_qs_no_result")
        wait_for(lambda: send(installed, 0x18B) == 0, "search can show no matches")
        set_text(search, "sticky notes")
        wait_for(lambda: send(installed, 0x18B) >= 1, "case-insensitive substring search")
        pinned_label = list_text(installed, 0)
        assert "sticky notes" in pinned_label.lower()
        send(child(settings, 203), 0xF5)
        wait_for(lambda: send(pins, 0x18B) == 7, "pin from Windows app catalog")
        assert list_text(pins, 6) == pinned_label
        assert not enabled(child(settings, 203)), "already pinned button is disabled"
        send(child(settings, 206), 0xF5)
        assert list_text(pins, 5) == pinned_label
        send(child(settings, 205), 0xF5)
        assert send(pins, 0x18B) == 6
        for label in ("7-Zip File Manager", "Sticky Notes", "Windows Security"):
            set_text(search, label)
            wait_for(lambda: send(installed, 0x18B) > 0 and enabled(child(settings, 203)), f"find {label}")
            send(child(settings, 203), 0xF5)
        assert send(pins, 0x18B) == 9
        pin_fixture(settings, shortcut)
        wait_for(lambda: send(pins, 0x18B) == 10, "pin a portable program shortcut")
        assert list_text(pins, 9) == "Local Demo App"
        assert startup_value() == previous_startup, "the release does not register itself for sign-in"
        click_control(child(settings, 211))
        wait_for(lambda: not visible(settings), "manager close glyph works")
        assert launch_shelf(exe).wait(5) == 0
        wait_for(lambda: visible(panel), "panel can reopen")
        assert assert_grid(panel, 10) == (5, 5)
        capture(panel, folder / "ten-pins.png")
        send(child(panel, 129), 0xF5)
        wait_for(marker.is_file, "local shortcut launches successfully")
        assert launch_shelf(exe).wait(5) == 0
        wait_for(lambda: visible(panel), "panel can reopen after launching a program")
        old_calculator = find(None, "Calculator")
        send(child(panel, 122), 0xF5)
        wait_for(lambda: not visible(panel), "activation closes the shelf")
        calculator = wait_for(lambda: find("ApplicationFrameWindow", "Calculator") or find(None, "Calculator"),
                              "packaged Calculator opens", 12)
        if not old_calculator:
            post(calculator, 0x10)
        post(host, 0x10)
        assert proc.wait(5) == 0
        with path.open("a", encoding="utf-8") as pins_file:
            for i in range(10, 32):
                pins_file.write(f'shell "Test App {i + 1}" "QuietShelf.Test.App{i + 1}"\n')
        proc = launch_shelf(exe)
        host = wait_for(lambda: find("QuietShelf.Host", None), "restart after settings change")
        assert launch_shelf(exe).wait(5) == 0
        panel = wait_for(lambda: find("QuietShelf.Panel", None), "restarted shelf opens")
        wait_for(lambda: visible(panel), "restarted shelf is visible")
        assert assert_grid(panel, 32) == (8, 8, 8, 8)
        assert get_text(child(panel, 129)) == "Local Demo App", "pin order persists across process start"
        assert "\nstone-gray dark 450 en\n" in path.read_text(encoding="utf-8")
        post(panel, 0x10)
        wait_for(lambda: not visible(panel), "full shelf closes")
        time.sleep(1)
        cpu = total_cpu(proc._handle)
        start = time.monotonic()
        time.sleep(30)
        elapsed = time.monotonic() - start
        idle = total_cpu(proc._handle) - cpu
        print(f"Tray idle after showing 32 pins: {idle*1000:.3f} ms CPU / {elapsed:.3f} seconds", flush=True)
        assert idle < 0.020, "Tray idle CPU exceeded 20 ms over 30 seconds"
        assert startup_value() == previous_startup
        print("Desktop smoke passed", flush=True)
    finally:
        host = find("QuietShelf.Host", None)
        if host:
            post(host, 0x10)
        try:
            proc.wait(4)
        except subprocess.TimeoutExpired:
            proc.terminate()
        move(original.x, original.y)
        if original_window:
            focus_window(original_window)


if __name__ == "__main__":
    parse = argparse.ArgumentParser(description=__doc__)
    parse.add_argument("binary", type=Path)
    parse.add_argument("scratch", type=Path)
    parse.add_argument("--quick", action="store_true", help="verify architecture, About, grid, and app launch")
    args = parse.parse_args()
    folder = args.scratch.resolve()
    folder.mkdir(parents=True, exist_ok=True)
    assert not (folder / "QuietShelf.settings").exists(), "Choose a fresh scratch directory for the smoke test."
    data = args.binary.read_bytes()
    offset = struct.unpack_from("<I", data, 0x3C)[0]
    assert data[offset:offset + 4] == b"PE\0\0"
    machine = struct.unpack_from("<H", data, offset + 4)[0]
    assert machine in (0xAA64, 0x8664, 0x014C)
    copy = folder / "QuietShelf.exe"
    shutil.copyfile(args.binary, copy)
    desktop_test(copy, folder, machine, args.quick)
