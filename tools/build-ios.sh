#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
export IPHONEOS_DEPLOYMENT_TARGET="17.0"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IOS_DIR="$ROOT_DIR/apps/ios"
GEN_DIR="$IOS_DIR/Generated"
FW_DIR="$IOS_DIR/Frameworks"
HEADERS_DIR="$GEN_DIR/Headers"

SIM_ONLY=0
PROD=0
for arg in "$@"; do
    case "$arg" in
        --sim-only) SIM_ONLY=1 ;;
        --prod) PROD=1 ;;
    esac
done

CARGO_FEATURE_ARGS=()
if [[ "$PROD" -eq 1 ]]; then
    CARGO_FEATURE_ARGS=(--no-default-features)
fi

mkdir -p "$GEN_DIR" "$HEADERS_DIR" "$FW_DIR"

# 1. Ensure required Rust iOS targets are installed
INSTALLED_TARGETS="$(rustup target list --installed)"
if ! grep -q "^aarch64-apple-ios-sim$" <<<"$INSTALLED_TARGETS"; then
    rustup target add aarch64-apple-ios-sim
fi
if [[ "$SIM_ONLY" -eq 0 ]] && ! grep -q "^aarch64-apple-ios$" <<<"$INSTALLED_TARGETS"; then
    rustup target add aarch64-apple-ios
fi

# 2. Build host dylib and generate Swift UniFFI bindings
(cd "$ROOT_DIR" && cargo build -p alpaca-mobile-ffi ${CARGO_FEATURE_ARGS[@]+"${CARGO_FEATURE_ARGS[@]}"})
HOST_LIB="$ROOT_DIR/target/debug/libalpaca_mobile_ffi.dylib"

(cd "$ROOT_DIR" && cargo run -p alpaca-uniffi-bindgen -- generate \
    --library "$HOST_LIB" \
    --language swift \
    --out-dir "$GEN_DIR")

# 3. Build iOS Rust static library and package AlpacaMobileFFI.xcframework
(cd "$ROOT_DIR" && cargo build --release --target aarch64-apple-ios-sim -p alpaca-mobile-ffi ${CARGO_FEATURE_ARGS[@]+"${CARGO_FEATURE_ARGS[@]}"})
SIM_LIB="$ROOT_DIR/target/aarch64-apple-ios-sim/release/libalpaca_mobile_ffi.a"

rm -rf "${HEADERS_DIR:?}"/*
cp "$GEN_DIR/alpaca_mobile_ffiFFI.h" "$HEADERS_DIR/alpaca_mobile_ffiFFI.h"
cp "$GEN_DIR/alpaca_mobile_ffiFFI.modulemap" "$HEADERS_DIR/module.modulemap"
rm -f "$GEN_DIR/alpaca_mobile_ffiFFI.modulemap" "$GEN_DIR/alpaca_mobile_ffiFFI.h"

rm -rf "$FW_DIR/AlpacaMobileFFI.xcframework"
if [[ "$SIM_ONLY" -eq 1 ]]; then
    xcodebuild -create-xcframework \
        -library "$SIM_LIB" -headers "$HEADERS_DIR" \
        -output "$FW_DIR/AlpacaMobileFFI.xcframework"
else
    (cd "$ROOT_DIR" && cargo build --release --target aarch64-apple-ios -p alpaca-mobile-ffi ${CARGO_FEATURE_ARGS[@]+"${CARGO_FEATURE_ARGS[@]}"})
    DEV_LIB="$ROOT_DIR/target/aarch64-apple-ios/release/libalpaca_mobile_ffi.a"
    xcodebuild -create-xcframework \
        -library "$SIM_LIB" -headers "$HEADERS_DIR" \
        -library "$DEV_LIB" -headers "$HEADERS_DIR" \
        -output "$FW_DIR/AlpacaMobileFFI.xcframework"
fi

# 4. Build Compose Multiplatform AlpacaSharedUI.xcframework (120 Hz Metal GPU UI)
GRADLE_DIR="$ROOT_DIR/apps/android"
rm -rf "$FW_DIR/AlpacaSharedUI.xcframework"
if [[ "$SIM_ONLY" -eq 1 ]]; then
    (cd "$GRADLE_DIR" && ./gradlew :mobile-shared-ui:linkDebugFrameworkIosSimulatorArm64)
    SIM_UI_FW="$ROOT_DIR/mobile/shared-ui/build/bin/iosSimulatorArm64/debugFramework/AlpacaSharedUI.framework"
    xcodebuild -create-xcframework \
        -framework "$SIM_UI_FW" \
        -output "$FW_DIR/AlpacaSharedUI.xcframework"
else
    (cd "$GRADLE_DIR" && ./gradlew :mobile-shared-ui:linkReleaseFrameworkIosSimulatorArm64 :mobile-shared-ui:linkReleaseFrameworkIosArm64)
    SIM_UI_FW="$ROOT_DIR/mobile/shared-ui/build/bin/iosSimulatorArm64/releaseFramework/AlpacaSharedUI.framework"
    DEV_UI_FW="$ROOT_DIR/mobile/shared-ui/build/bin/iosArm64/releaseFramework/AlpacaSharedUI.framework"
    xcodebuild -create-xcframework \
        -framework "$SIM_UI_FW" \
        -framework "$DEV_UI_FW" \
        -output "$FW_DIR/AlpacaSharedUI.xcframework"
fi

# 5. Build native Metal Milkdrop XCFramework (unmodified projectM + Metal GL-67 backend)
if [[ -f "$ROOT_DIR/third_party/projectm/CMakeLists.txt" ]]; then
    if [[ "$SIM_ONLY" -eq 1 ]]; then
        "$ROOT_DIR/vis/build-projectm-ios.sh" --sim-only
    else
        "$ROOT_DIR/vis/build-projectm-ios.sh"
    fi
fi

# 6. Generate Xcode project via xcodegen
if command -v xcodegen >/dev/null 2>&1; then
    (cd "$IOS_DIR" && xcodegen generate)
fi

echo "Built $FW_DIR/AlpacaMobileFFI.xcframework, $FW_DIR/AlpacaSharedUI.xcframework, and $FW_DIR/AlpacaMilkdropMetal.xcframework"
