#!/bin/sh
set -eu

flags="-std=c++20 -Wall -Wextra -Wpedantic -Werror"
g++ $flags -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer \
    src/model.cpp tests/model_tests.cpp -o /tmp/quiet-shelf-tests
/tmp/quiet-shelf-tests

export PATH="/opt/llvm-mingw/bin:$PATH"
mkdir -p /release
windows="-DUNICODE -D_UNICODE -D_WIN32_WINNT=0x0A00 -DWINVER=0x0A00 -DNOMINMAX"
for arch in ARM64 x64 x86; do
    case "$arch" in
        ARM64) prefix=aarch64-w64-mingw32; machine=ARM64 ;;
        x64) prefix=x86_64-w64-mingw32; machine=AMD64 ;;
        x86) prefix=i686-w64-mingw32; machine=I386 ;;
    esac
    out="/release/$arch"
    mkdir -p "$out"
    "$prefix-windres" -i assets/QuietShelf.rc -O coff -o "/tmp/shelf-$arch-res.o"
    "$prefix-clang++" $flags $windows -Oz -flto -static -municode -mwindows -s \
        -Wl,--no-insert-timestamp,--dynamicbase,--nxcompat \
        src/main.cpp src/model.cpp src/windows.cpp src/style.cpp src/panel.cpp src/menu.cpp src/manager.cpp \
        src/scroll_rail.cpp src/about.cpp "/tmp/shelf-$arch-res.o" \
        -lcomctl32 -ldwmapi -lshell32 -lusp10 -lgdi32 -lmsimg32 -ladvapi32 -lcomdlg32 -lole32 -luuid -lshlwapi -lshcore -lmsi \
        -o "$out/QuietShelf.exe"
    llvm-readobj --file-headers --coff-imports "$out/QuietShelf.exe" > "$out/pe.txt"
    grep -q "Machine: IMAGE_FILE_MACHINE_$machine " "$out/pe.txt"
    grep -q 'Subsystem: IMAGE_SUBSYSTEM_WINDOWS_GUI ' "$out/pe.txt"
    grep -q 'IMAGE_DLL_CHARACTERISTICS_DYNAMIC_BASE' "$out/pe.txt"
    grep -q 'IMAGE_DLL_CHARACTERISTICS_NX_COMPAT' "$out/pe.txt"
    if grep -Eq 'Name: (libc\+\+|libunwind|libwinpthread).*\.dll|Symbol: (RegSet|RegCreate|RegDelete)' "$out/pe.txt"; then
        echo "Unexpected import in $arch executable"
        exit 1
    fi
    wc -c "$out/QuietShelf.exe"
done
cp /opt/llvm-mingw/LICENSE.TXT /release/ThirdPartyNotices.txt
