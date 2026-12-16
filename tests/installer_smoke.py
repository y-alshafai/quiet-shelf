"""Verify Windows Setup choices plus install, repair, and uninstall on Windows 11."""

import argparse
import ctypes
import importlib.util
import os
from pathlib import Path
import subprocess
import time

import desktop_smoke as ui


recipe_path = Path(__file__).resolve().parents[1] / "installer" / "build_msi.py"
recipe_spec = importlib.util.spec_from_file_location("quiet_shelf_msi", recipe_path)
recipe = importlib.util.module_from_spec(recipe_spec)
recipe_spec.loader.exec_module(recipe)
product_state = recipe.api("MsiQueryProductStateW", ctypes.c_int, ctypes.c_wchar_p)
msiexec = str(Path(os.environ["SystemRoot"]) / "System32" / "msiexec.exe")
folder_path = ui.api(ui.shell, "SHGetFolderPathW", ctypes.c_long, ui.w.HWND, ctypes.c_int,
                     ui.w.HANDLE, ui.w.DWORD, ui.w.LPWSTR)


def special_folder(id):
    buffer = ctypes.create_unicode_buffer(260)
    assert folder_path(None, id, None, 0, buffer) == 0
    return Path(buffer.value)


def command(mode, target, logfile, *properties):
    result = subprocess.run([msiexec, mode, str(target), "/qn", "/norestart", "/l*v", str(logfile), *properties],
                            timeout=45, creationflags=subprocess.CREATE_NO_WINDOW)
    assert result.returncode == 0, f"{mode} returned {result.returncode}. See {logfile}"


def window_containing(label):
    dialog = ui.visible_window(None, "Quiet Shelf Setup")
    if not dialog:
        return None
    found = []

    @ui.enum_callback
    def visit(hwnd, _):
        if ui.visible(hwnd):
            try:
                text = ui.get_text(hwnd).replace("&", "")
            except OSError:
                return True
            if text == label:
                found.append(hwnd)
                return False
        return True

    ui.enum_children(dialog, visit, 0)
    return (dialog, found[0]) if found else None


def wizard_install(package, folder, desktop):
    log = folder / "ARM64-wizard.log"
    process = subprocess.Popen([msiexec, "/i", str(package), "/norestart", "/l*v", str(log)])
    menu = ui.wait_for(lambda: window_containing("Create a desktop shortcut"), "wizard shows desktop choice", 20)
    dialog, check = menu
    _, startup = ui.wait_for(lambda: window_containing("Start with Windows"), "wizard shows startup choice")
    assert ui.send(startup, 0xF0) == 0, "Start with Windows is unchecked during fresh setup"
    ui.capture(dialog, folder / "welcome.png")
    if desktop:
        ui.click_control(check)
    _, button = ui.wait_for(lambda: window_containing("Install"), "wizard has an Install button")
    ui.click_control(button)
    dialog, about = ui.wait_for(lambda: window_containing("Open About in Quiet Shelf"), "wizard shows About choice", 25)
    assert window_containing("Open Quiet Shelf"), "wizard shows the launch choice"
    assert not ui.find("QuietShelf.Host", None), "installation waits for an explicit launch choice"
    ui.capture(dialog, folder / "finished.png")
    ui.click_control(about)
    _, button = ui.wait_for(lambda: window_containing("Finish"), "wizard has a Finish button")
    ui.click_control(button)
    assert process.wait(15) == 0, f"Interactive install did not complete. See {log}"
    about = ui.wait_for(lambda: ui.visible_window("QuietShelf.About"), "opt-in About action opens the installed app", 12)
    assert "Release 0.2.0" in ui.get_text(ui.child(about, 401))
    host = ui.find("QuietShelf.Host", None)
    assert host
    ui.post(host, 0x10)
    ui.wait_for(lambda: not ui.find("QuietShelf.Host", None), "installed app exits")


def configure_startup(product, folder, enable):
    log = folder / ("startup-enable.log" if enable else "startup-disable.log")
    process = subprocess.Popen([msiexec, "/i", product, "/norestart", "/l*v", str(log)])
    _, checkbox = ui.wait_for(lambda: window_containing("Start with Windows"), "maintenance offers startup choice", 20)
    assert bool(ui.send(checkbox, 0xF0)) != enable, "maintenance reflects the installed startup feature"
    ui.click_control(checkbox)
    _, apply = ui.wait_for(lambda: window_containing("Apply"), "maintenance offers Apply")
    ui.click_control(apply)
    assert process.wait(20) == 0, f"Changing startup did not complete. See {log}"


def verify_install(packages, build, folder, arch, interactive, test_instance):
    package = packages / f"Quiet-Shelf-{arch}.msi"
    name = "Quiet Shelf Setup Test" if test_instance else "Quiet Shelf"
    msi_id = recipe.identity(f"{name} {arch} {recipe.VERSION} {recipe.INSTALLER_REVISION}")
    expected = build / arch / "QuietShelf.exe"
    original_run = ui.startup_value()
    start = special_folder(2) / f"{name}.lnk"
    desktop = special_folder(16) / f"{name}.lnk"
    startup = special_folder(7) / f"{name}.lnk"
    assert not start.exists(), "A Quiet Shelf Start shortcut already exists. Use a fresh Windows test profile."
    assert product_state(msi_id) != 5 and not startup.exists(), "The test product or its startup shortcut already exists."
    assert not ui.find("QuietShelf.Host", None), "Close Quiet Shelf before this installer test."
    can_test_desktop = not desktop.exists()
    if interactive:
        location = Path(os.environ["LOCALAPPDATA"]) / "Programs" / name
    else:
        location = folder / f"{arch}-installed"
    installed = location / "QuietShelf.exe"
    assert not installed.exists(), "Quiet Shelf already exists at the installer test destination."
    try:
        if interactive:
            wizard_install(package, folder, can_test_desktop)
        else:
            command("/i", package, folder / f"{arch}-install.log", f"INSTALLDIR={location}")
        assert product_state(msi_id) == 5
        assert installed.read_bytes() == expected.read_bytes(), "installed payload matches the released executable"
        assert start.exists(), "Start shortcut is created"
        assert not startup.exists(), "fresh installation leaves automatic sign-in off"
        if interactive and can_test_desktop:
            assert desktop.exists(), "selected desktop shortcut is created"

        # Move the fresh test payload into the test folder to verify repair of a missing file.
        original = folder / f"{arch}-before-repair.exe"
        installed.rename(original)
        command("/fomus", package, folder / f"{arch}-repair.log")
        assert installed.read_bytes() == original.read_bytes(), "repair restores exactly the original executable"
        if interactive:
            configure_startup(msi_id, folder, True)
        else:
            command("/i", msi_id, folder / f"{arch}-startup-enable.log", "ADDLOCAL=SignIn")
        assert startup.is_file(), "the sign-in choice creates a per-user Windows Startup shortcut"
        ui.move(0, 0)
        os.startfile(str(startup))
        host = ui.wait_for(lambda: ui.find("QuietShelf.Host", None), "Startup shortcut opens the app in the tray")
        time.sleep(0.35)
        assert not ui.visible_window("QuietShelf.Panel") and not ui.visible_window("QuietShelf.About")
        ui.post(host, 0x10)
        ui.wait_for(lambda: not ui.find("QuietShelf.Host", None), "test start-up instance exits")
        if interactive:
            configure_startup(msi_id, folder, False)
        else:
            command("/i", msi_id, folder / f"{arch}-startup-disable.log", "REMOVE=SignIn")
        assert not startup.exists(), "turning startup off removes the shortcut"
        command("/i", msi_id, folder / f"{arch}-startup-before-uninstall.log", "ADDLOCAL=SignIn")
        assert startup.exists(), "startup can be re-enabled"
    finally:
        host = ui.find("QuietShelf.Host", None)
        if host:
            ui.post(host, 0x10)
            ui.wait_for(lambda: not ui.find("QuietShelf.Host", None), "installed app exits before cleanup")
        if product_state(msi_id) == 5:
            command("/x", msi_id, folder / f"{arch}-uninstall.log")
    assert product_state(msi_id) != 5 and not installed.exists() and not start.exists() and not startup.exists()
    if can_test_desktop:
        assert not desktop.exists(), "uninstall removes the test shortcut"
    assert ui.startup_value() == original_run, "installer leaves the legacy Run entry alone"
    print(f"{arch}: install, repair, startup on/off, and uninstall passed", flush=True)


if __name__ == "__main__":
    parse = argparse.ArgumentParser(description=__doc__)
    parse.add_argument("packages", type=Path)
    parse.add_argument("build", type=Path)
    parse.add_argument("scratch", type=Path)
    parse.add_argument("--wizard", choices=["ARM64", "x64", "x86"], help="exercise the visual MSI on this architecture")
    parse.add_argument("--test-instance", action="store_true", help="test packages built with separate product and shortcuts")
    args = parse.parse_args()
    scratch = args.scratch.resolve()
    scratch.mkdir(parents=True, exist_ok=False)
    errors = []
    for architecture in recipe.ARCH:
        try:
            verify_install(args.packages.resolve(), args.build.resolve(), scratch, architecture,
                           args.wizard == architecture, args.test_instance)
        except (AssertionError, OSError, subprocess.TimeoutExpired) as exc:
            errors.append((architecture, str(exc)))
            print(f"{architecture}: {exc}", flush=True)
    if errors:
        raise SystemExit(1)
