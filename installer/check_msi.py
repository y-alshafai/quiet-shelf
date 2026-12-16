"""Verify Windows Installer metadata and embedded files without installing them."""

import argparse
import csv
from pathlib import Path
import subprocess
import tempfile


PLATFORMS = {"ARM64": "Arm64", "x64": "x64", "x86": "Intel"}


def command(*args):
    return subprocess.check_output(args, text=True)


def table(package, name):
    lines = list(csv.reader(command("msiinfo", "export", package, name).splitlines(), delimiter="\t"))
    return [dict(zip(lines[0], row)) for row in lines[3:] if row]


def check(package, build, architecture):
    summary = command("msiinfo", "suminfo", package)
    assert f"{PLATFORMS[architecture]};1033" in summary, summary
    props = {row["Property"]: row["Value"] for row in table(package, "Property")}
    assert props["ProductVersion"] == "0.2.0"
    assert all(key not in props for key in ("ALLUSERS", "QSLAUNCH", "QSABOUT", "QSSTARTUP"))
    assert props["ARPURLINFOABOUT"] == "https://github.com/y-alshafai"
    launch_condition, = table(package, "LaunchCondition")
    assert "VersionNT64" in launch_condition["Condition"]
    assert "22000" in launch_condition["Condition"] and "19041" not in launch_condition["Condition"]
    assert "MsiNTProductType = 1" in launch_condition["Condition"]
    shortcuts = table(package, "Shortcut")
    assert {row["Directory_"] for row in shortcuts} == {"ProgramMenuFolder", "DesktopFolder", "StartupFolder"}
    sign_in_link, = [row for row in shortcuts if row["Directory_"] == "StartupFolder"]
    assert sign_in_link["Target"] == "[#FileApp]" and sign_in_link["Arguments"] == "--startup"
    sign_in, = [row for row in table(package, "Feature") if row["Feature"] == "SignIn"]
    assert sign_in["Level"] == "2"
    opt_in, = [row for row in table(package, "Condition") if row["Feature_"] == "SignIn"]
    assert opt_in["Condition"] == "QSSTARTUP = 1" and opt_in["Level"] == "1"
    for row in table(package, "Registry"):
        assert row["Root"] == "1" and row["Key"] == r"Software\QuietShelf\Installer"
    events = table(package, "ControlEvent")
    launches = [row for row in events if row["Event"] == "DoAction"]
    assert {(row["Argument"], row["Condition"]) for row in launches} == {
        ("OpenQuietShelf", "QSLAUNCH = 1 AND NOT QSABOUT"), ("OpenAbout", "QSABOUT = 1"),
    }
    assert all(row["Dialog_"] == "Finished" and row["Control_"] == "Done" for row in launches)
    maintenance = [row for row in events if row["Dialog_"] == "Maintenance" and row["Control_"] == "Apply"]
    assert {(row["Event"], row["Argument"], row["Condition"]) for row in maintenance} == {
        ("[ADDLOCAL]", "SignIn", "QSSTARTUP = 1"), ("[REMOVE]", "SignIn", "NOT QSSTARTUP"),
        ("EndDialog", "Return", "1"),
    }
    execute = {row["Action"] for row in table(package, "InstallExecuteSequence")}
    assert not execute.intersection({"OpenQuietShelf", "OpenAbout"})
    for row in table(package, "CustomAction"):
        if row["Action"] in {"OpenQuietShelf", "OpenAbout"}:
            assert row["Type"] == "210" and row["Source"] == "FileApp"
        else:
            assert row["Type"] == "51"
    components = table(package, "Component")
    assert all(bool(int(row["Attributes"]) & 256) == (architecture != "x86") for row in components)
    with tempfile.TemporaryDirectory() as temporary:
        destination = Path(temporary)
        command("msiextract", "-C", destination, package)
        names = {path.name: path for path in destination.rglob("*") if path.is_file()}
        assert set(names) == {"QuietShelf.exe", "Read-Me.txt", "ThirdPartyNotices.txt"}, names
        assert names["QuietShelf.exe"].read_bytes() == (build / architecture / "QuietShelf.exe").read_bytes()
        assert names["ThirdPartyNotices.txt"].read_bytes() == (build / "ThirdPartyNotices.txt").read_bytes()
    print(f"{architecture}: Windows 11 gate, per-user metadata, opt-in actions and exact payload verified")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("packages", type=Path)
    parser.add_argument("build", type=Path)
    args = parser.parse_args()
    for arch in PLATFORMS:
        check(args.packages / f"Quiet-Shelf-{arch}.msi", args.build, arch)
