#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUSTC_SYSROOT="$(rustc --print sysroot)"
RUST_BIN_DIR="$RUSTC_SYSROOT/lib/rustlib/x86_64-unknown-linux-gnu/bin"
WIN_TOOLS_DIR="$PROJECT_DIR/target/win-tools"
MINGW_SYSROOT="${MINGW_SYSROOT:-$HOME/.local/mingw-sysroot}"
OUT_EXE="$PROJECT_DIR/target/release/LANgram-windows-x86_64.exe"

rm -rf "$WIN_TOOLS_DIR"
mkdir -p "$WIN_TOOLS_DIR" "$PROJECT_DIR/target/release"

# Use system x86_64-w64-mingw32-gcc if installed, otherwise self-contained rust-lld + llvm-dlltool + local mingw-sysroot
if command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
    echo "==> Building Windows portable .exe with mingw-w64..."
    cd "$PROJECT_DIR"
    cargo build --release --target x86_64-pc-windows-gnu --bin langram
else
    echo "==> Building self-contained Windows portable .exe with rust-lld + llvm-dlltool..."
    if [[ -x "$RUST_BIN_DIR/llvm-dlltool" ]]; then
        ln -sf "$RUST_BIN_DIR/llvm-dlltool" "$WIN_TOOLS_DIR/llvm-dlltool"
    elif [[ -x "$RUST_BIN_DIR/llvm-ar" ]]; then
        ln -sf "$RUST_BIN_DIR/llvm-ar" "$WIN_TOOLS_DIR/llvm-dlltool"
    else
        echo "Error: llvm-tools not found. Run: rustup component add llvm-tools" >&2
        exit 1
    fi

    cat << 'EOF' > "$WIN_TOOLS_DIR/x86_64-w64-mingw32-dlltool"
#!/usr/bin/env bash
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
args=()
while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-leading-underscore) shift ;;
        --temp-prefix=*|-f=*|-S=*) shift ;;
        --temp-prefix|-f|-S) shift; [[ $# -gt 0 ]] && shift ;;
        *) args+=("$1"); shift ;;
    esac
done
exec "$SCRIPT_DIR/llvm-dlltool" "${args[@]}"
EOF
    chmod +x "$WIN_TOOLS_DIR/x86_64-w64-mingw32-dlltool"

    EXTRA_L_FLAGS="-C link-self-contained=yes"
    if [[ -d "$MINGW_SYSROOT/usr/x86_64-w64-mingw32/lib" ]]; then
        EXTRA_L_FLAGS="$EXTRA_L_FLAGS -L native=$MINGW_SYSROOT/usr/x86_64-w64-mingw32/lib"
    fi
    for gcc_dir in "$MINGW_SYSROOT"/usr/lib/gcc/x86_64-w64-mingw32/*; do
        if [[ -d "$gcc_dir" ]]; then
            EXTRA_L_FLAGS="$EXTRA_L_FLAGS -L native=$gcc_dir"
        fi
    done

    cd "$PROJECT_DIR"
    PATH="$WIN_TOOLS_DIR:$RUST_BIN_DIR:$PATH" \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="rust-lld" \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="$EXTRA_L_FLAGS" \
    cargo build --release --target x86_64-pc-windows-gnu --bin langram
fi

cp "$PROJECT_DIR/target/x86_64-pc-windows-gnu/release/langram.exe" "$OUT_EXE"
ls -lh "$OUT_EXE"
echo "==> Done: $OUT_EXE"
