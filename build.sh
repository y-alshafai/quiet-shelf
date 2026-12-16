#!/bin/sh
set -eu

cargo test --locked --lib
mkdir -p /release
for arch in ARM64 x64 x86; do
    case "$arch" in
        ARM64) rust=aarch64; machine=ARM64 ;;
        x64) rust=x86_64; machine=AMD64 ;;
        x86) rust=i686; machine=I386 ;;
    esac
    target="$rust-pc-windows-gnullvm"
    out="/release/$arch"
    mkdir -p "$out"
    cargo build --locked --release --target "$target"
    cp "${CARGO_TARGET_DIR:-target}/$target/release/QuietShelf.exe" "$out/QuietShelf.exe"
    llvm-readobj --file-headers --coff-imports "$out/QuietShelf.exe" > "$out/pe.txt"
    grep -q "Machine: IMAGE_FILE_MACHINE_$machine " "$out/pe.txt"
    grep -q 'Subsystem: IMAGE_SUBSYSTEM_WINDOWS_GUI ' "$out/pe.txt"
    grep -q 'IMAGE_DLL_CHARACTERISTICS_DYNAMIC_BASE' "$out/pe.txt"
    grep -q 'IMAGE_DLL_CHARACTERISTICS_NX_COMPAT' "$out/pe.txt"
    if grep -Ei 'Name: (libgcc|libstdc\+\+|libc\+\+|libunwind|libwinpthread|winhttp|wininet|ws2_32).*\.dll|Symbol: (RegSet|RegCreate|RegDelete)' "$out/pe.txt"; then
        echo "Unexpected runtime import in $arch executable"
        exit 1
    fi
    wc -c "$out/QuietShelf.exe"
done

{
    printf 'Quiet Shelf is built with Rust, windows-rs and LLVM-MinGW.\n\n'
    for license in "$(rustc --print sysroot)"/share/doc/rust/licenses/*; do
        if [ -f "$license" ]; then printf '\nRust: %s\n\n' "${license##*/}"; cat "$license"; fi
    done
    for crate in "${CARGO_HOME:-/usr/local/cargo}"/registry/src/*/windows-*; do
        for license in "$crate"/license-* "$crate"/LICENSE*; do
            if [ -f "$license" ]; then printf '\n%s: %s\n\n' "${crate##*/}" "${license##*/}"; cat "$license"; fi
        done
    done
    printf '\nLLVM-MinGW\n\n'
    cat /opt/llvm-mingw/LICENSE.TXT
} > /release/ThirdPartyNotices.txt
