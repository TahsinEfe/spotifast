#!/bin/bash
# Builds the Windows widget preview on a Mac, for a 64-bit Intel or AMD PC:
#
#   packaging/windows/widget/build-on-mac.sh WIDGETS OUTPUT
#
# WIDGETS is the unpacked Microsoft.WindowsAppSDK.Widgets NuGet package.
# OUTPUT must not exist; copy it to the PC and run install.cmd there.
#
# Rust's own linker and import libraries made from mac-link/*.def stand in for
# a Windows toolchain. Needs `rustup target add x86_64-pc-windows-gnu`.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
widgets=$(cd "$1" && pwd)
output=$2
[ ! -e "$output" ] || { echo "$output already exists" >&2; exit 1; }

cd "$here"
link="$here/target/mac-link"
mkdir -p "$link"
sysroot=$(rustc --print sysroot)
host=$(rustc -vV | sed -n 's/^host: //p')
cat > "$link/lld" <<EOF
#!/bin/bash
DYLD_LIBRARY_PATH='$sysroot/lib' exec '$sysroot/lib/rustlib/$host/bin/rust-lld' "\$@"
EOF
cat > "$link/dlltool" <<EOF
#!/bin/bash
while [ \$# -gt 0 ]; do
  case "\$1" in
    -d) def=\$2; shift ;;
    -l) lib=\$2; shift ;;
    -D) dll=\$2; shift ;;
  esac
  shift
done
{ echo "LIBRARY \"\$dll\""; grep -v '^LIBRARY' "\$def"; } > "\$def.named"
exec '$link/lld' -flavor link /lib "/def:\$def.named" /machine:x64 "/out:\$lib"
EOF
cat > "$link/ld" <<EOF
#!/bin/bash
args=()
for arg in "\$@"; do
  case "\$arg" in
    -l* | *crt2.o | *rsbegin.o | *rsend.o) ;;
    *) args+=("\$arg") ;;
  esac
done
exec '$link/lld' -flavor gnu "\${args[@]}" -e start '$link'/*.lib
EOF
chmod +x "$link/lld" "$link/dlltool" "$link/ld"
for def in mac-link/*.def; do
  "$link/lld" -flavor link /lib "/def:$def" /machine:x64 "/out:$link/$(basename "$def" .def).lib"
done

target=x86_64-pc-windows-gnu
export CARGO_ENCODED_RUSTFLAGS
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\x1f' --cfg mac_link -C "dlltool=$link/dlltool" \
  -C "linker=$link/ld" -C linker-flavor=ld -C link-self-contained=no)
CARGO_ENCODED_RUSTFLAGS=${CARGO_ENCODED_RUSTFLAGS%$'\x1f'}
cargo build --locked --release --target "$target" --target-dir "$here/target"

cd - > /dev/null
mkdir -p "$output/app" "$output/package"
cp -R "$here/package/Assets" "$here/package/Public" "$output/app"
cp -R "$here/package/Assets" "$here/package/Public" "$here/package/AppxManifest.xml" "$output/package"
cp "$here/target/$target/release/spotifast-widget-preview.exe" \
  "$here/package/spotifast-widget-preview.exe.manifest" \
  "$widgets/runtimes-framework/win-x64/native/Microsoft.Windows.Widgets.dll" "$output/app"
cp "$widgets/license.txt" "$output/app/Microsoft.Windows.Widgets.license.txt"
for part in app package; do
  cp "$widgets/metadata/Microsoft.Windows.Widgets.winmd" "$output/$part"
done
for script in install remove report; do
  sed 's/$/'$'\r''/' "$here/$script.ps1" > "$output/$script.ps1"
  printf '@echo off\r\npowershell -NoProfile -ExecutionPolicy Bypass -File "%%~dp0%s.ps1"\r\npause\r\n' \
    "$script" > "$output/$script.cmd"
done
