#!/usr/bin/env bash
# Builds an arm64 Android APK (debug-signed).
#   ANDROID_HOME   SDK location (default ~/Android/Sdk; needs build-tools, platforms, ndk)
#   WOLF_DATA_DIR  optional: a folder with the game data (VSWAP.*, MAPHEAD.*, ...) to bundle in the APK.
#                  Without it the APK looks for the data in Android/data/org.wolf3d.rs/files/ on the device.
# Output: target/wolf3d.apk
set -euo pipefail
cd "$(dirname "$0")/.."
SDK=${ANDROID_HOME:-$HOME/Android/Sdk}
NDK=$(ls -d "$SDK"/ndk/* | sort -V | tail -1)
BT=$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)
JAR=$(ls -d "$SDK"/platforms/android-* | sort -V | tail -1)/android.jar
TC=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin
API=24
OUT=target/apk
SDLSRC=$(echo "$HOME"/.cargo/registry/src/*/sdl2-sys-0.39.0/SDL | awk '{print $1}')
[ -d "$SDLSRC" ] || { echo "run 'cargo fetch' first (SDL source is taken from the sdl2-sys crate)"; exit 1; }
# javac: use $JAVA_HOME, a system JDK, or a JDK unpacked in target/jdk
if [ -n "${JAVA_HOME:-}" ] && [ -x "$JAVA_HOME/bin/javac" ]; then JBIN=$JAVA_HOME/bin
elif command -v javac >/dev/null; then JBIN=$(dirname "$(command -v javac)")
elif [ -x target/jdk/bin/javac ]; then JBIN=$PWD/target/jdk/bin
else
  echo "No JDK (javac) found. Install one or set JAVA_HOME, or unpack a JDK 17+ into target/jdk"; exit 1
fi
export PATH=$JBIN:$PATH
rm -rf "$OUT/stage"; mkdir -p "$OUT/stage/lib/arm64-v8a" "$OUT/classes" "$OUT/stage/assets"

# 1. SDL2 shared library
if [ ! -f "$OUT/sdl/libSDL2.so" ]; then
  mkdir -p "$OUT/sdl"
  (cd "$OUT/sdl" && cmake "$SDLSRC" -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" \
     -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-$API -DCMAKE_BUILD_TYPE=Release \
     -DSDL_SHARED=ON -DSDL_STATIC=OFF -DSDL_TEST=OFF >/dev/null && make -j"$(nproc)" >/dev/null)
fi

# 2. the game
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$TC/aarch64-linux-android$API-clang
export CC_aarch64_linux_android=$TC/aarch64-linux-android$API-clang AR_aarch64_linux_android=$TC/llvm-ar
RUSTFLAGS="-L $PWD/$OUT/sdl" cargo build --release --lib --target aarch64-linux-android
cp target/aarch64-linux-android/release/libwolf3d.so "$OUT/stage/lib/arm64-v8a/libmain.so"   # SDLActivity loads "main"
cp "$OUT/sdl/libSDL2.so" "$OUT/stage/lib/arm64-v8a/"

# 3. SDL's Java glue -> classes.dex
javac -source 8 -target 8 -Xlint:-options -cp "$JAR" -d "$OUT/classes" "$SDLSRC"/android-project/app/src/main/java/org/libsdl/app/*.java android/java/org/wolf3d/rs/*.java
"$BT/d8" --release --min-api $API --lib "$JAR" --output "$OUT/stage" $(find "$OUT/classes" -name '*.class')

# 4. optional bundled game data
if [ -n "${WOLF_DATA_DIR:-}" ]; then
  : > "$OUT/stage/assets/files.txt"
  for f in "$WOLF_DATA_DIR"/*; do
    [ -f "$f" ] || continue
    n=$(basename "$f"); cp "$f" "$OUT/stage/assets/$n"; echo "$n" >> "$OUT/stage/assets/files.txt"
  done
fi

# 5. manifest + package + sign
"$BT/aapt2" link -o "$OUT/base.apk" -I "$JAR" --manifest android/AndroidManifest.xml -A "$OUT/stage/assets" --min-sdk-version $API --target-sdk-version 35
python3 -I - "$OUT" <<'PY'
import sys, zipfile, os
out = sys.argv[1]
with zipfile.ZipFile(out + "/base.apk", "a") as z:
    z.write(out + "/stage/classes.dex", "classes.dex", zipfile.ZIP_DEFLATED)
    for root, _, files in os.walk(out + "/stage/lib"):
        for f in files:
            p = os.path.join(root, f)
            z.write(p, os.path.relpath(p, out + "/stage"), zipfile.ZIP_STORED)
PY
"$BT/zipalign" -f -p 4 "$OUT/base.apk" "$OUT/aligned.apk"
KS=${WOLF_KEYSTORE:-$HOME/.android/wolf3d-debug.keystore}
if [ ! -f "$KS" ]; then
  mkdir -p "$(dirname "$KS")"
  keytool -genkeypair -keystore "$KS" -storepass android -keypass android -alias wolf -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Wolf3D Debug" >/dev/null 2>&1
fi
"$BT/apksigner" sign --ks "$KS" --ks-pass pass:android --key-pass pass:android --out target/wolf3d.apk "$OUT/aligned.apk"
"$BT/apksigner" verify target/wolf3d.apk && ls -la target/wolf3d.apk
