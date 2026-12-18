#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/27.2.12479018}"

if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "Error: cargo-ndk no está instalado (cargo install cargo-ndk)." >&2
  exit 1
fi

echo "==> Compilando libspoiberia.so para arm64-v8a..."
cd "$ROOT_DIR"
cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --lib --release

echo "==> Compilando APK debug..."
gradle -p "$ROOT_DIR/android" assembleDebug

echo "==> Listo: $ROOT_DIR/android/app/build/outputs/apk/debug/app-debug.apk"
