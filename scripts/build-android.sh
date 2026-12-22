#!/usr/bin/env bash
set -euo pipefail

MODE="${1:-debug}"
if [[ "$MODE" != "debug" && "$MODE" != "release" ]]; then
  echo "Uso: $0 [debug|release]" >&2
  exit 1
fi

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"

if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
  if [[ -d "$ANDROID_HOME/ndk" ]]; then
    LATEST_NDK="$(ls -1 "$ANDROID_HOME/ndk" | sort -V | tail -n 1 || true)"
    if [[ -n "$LATEST_NDK" ]]; then
      export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/$LATEST_NDK"
    fi
  fi
  export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/27.2.12479018}"
fi

if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "Error: cargo-ndk no está instalado (cargo install cargo-ndk)." >&2
  exit 1
fi

echo "==> Compilando libspoiberia.so para arm64-v8a (release)..."
cd "$ROOT_DIR"
rustup target add aarch64-linux-android >/dev/null 2>&1 || true
cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs rustc --lib --release --crate-type cdylib
if [[ -f target/aarch64-linux-android/release/libspoiberia.so ]]; then
  mkdir -p android/app/src/main/jniLibs/arm64-v8a
  cp target/aarch64-linux-android/release/libspoiberia.so android/app/src/main/jniLibs/arm64-v8a/libspoiberia.so
fi

if [[ "$MODE" == "release" ]]; then
  echo "==> Compilando APK release..."
  gradle -p "$ROOT_DIR/android" assembleRelease
  mkdir -p "$ROOT_DIR/dist"
  cp "$ROOT_DIR/android/app/build/outputs/apk/release/app-release.apk" "$ROOT_DIR/dist/spoiberia-android-arm64.apk"
  echo "==> Listo: $ROOT_DIR/dist/spoiberia-android-arm64.apk"
else
  echo "==> Compilando APK debug..."
  gradle -p "$ROOT_DIR/android" assembleDebug
  echo "==> Listo: $ROOT_DIR/android/app/build/outputs/apk/debug/app-debug.apk"
fi
