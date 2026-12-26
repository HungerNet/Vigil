V=1.21.11; LOADER=neoforge; AS_MOD=; MORE=''
export VIGIL_VERSION=$(sed -n "s/^version: *'\([^']*\)'.*/\1/p" version.yaml) VIGIL_BUILD_ID=try
# The real game on Linux, on a screen that nobody sees, drawn by the processor. V, LOADER and MORE are set in front.
out="$RUNNER_TEMP/out"; mkdir -p "$out"; export PYTHONDONTWRITEBYTECODE=1 PYTHONUTF8=1; top="$GITHUB_WORKSPACE"; mc="$RUNNER_TEMP/mc"
( (cd rust && rustup toolchain install > /dev/null 2>&1; cargo build --release -p vigil-dll && cargo build --release -p vigil-runtime --bin vigil-runtime-harness) ) > "$out/build.txt" 2>&1 &
builds=$!
( [ "$LOADER" = vanilla ] && l="" || l="--$LOADER"
  python3 tests/real-game/get.py $V --to "$mc" --runtime $l --java "$JAVA_HOME_21_X64/bin/java" ) > "$out/get.txt" 2>&1 &
gets=$!
( sudo apt-get update; sudo apt-get install -y xvfb xdotool imagemagick libgl1-mesa-dri libglx-mesa0 libegl1 libegl-mesa0 libgles2 mesa-vulkan-drivers vulkan-tools ) > "$out/mesa.txt" 2>&1; echo "exit $?" >> "$out/mesa.txt"
wait $builds; echo "exit $?" >> "$out/build.txt"; wait $gets; echo "exit $?" >> "$out/get.txt"
launch=$(ls "$mc/$V"/launch-*.json | tail -1)
so="$top/rust/target/release/libvigil_dll.so"; way="--dll $so"
if [ -n "$AS_MOD" ]; then
  python3 tools/make_mod.py --so "$so" --out "$RUNNER_TEMP/Vigil-mod.jar" >> "$out/build.txt" 2>&1; way="--mod $RUNNER_TEMP/Vigil-mod.jar"
  for t in file loads; do timeout 600 python3 tools/ci/mod_checks.py $t --so "$so" --work "$RUNNER_TEMP/mod-$t" --java "$JAVA_HOME_21_X64/bin/java" >> "$out/checks.txt" 2>&1; echo "exit $?" >> "$out/checks.txt"; done
fi
if [ "$BACKEND" = vulkan ]; then
  export JAVA_TOOL_OPTIONS="-Drenderpearl.vulkan.allowcpudevice=1" VK_DRIVER_FILES=$(ls /usr/share/vulkan/icd.d/lvp_icd*.json | head -1); echo "$VK_DRIVER_FILES" > "$out/vulkan.txt"
  xvfb-run -a vulkaninfo --summary >> "$out/vulkan.txt" 2>&1
fi
export SDL_VIDEO_FORCE_EGL=1 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe LP_NUM_THREADS=2
cat > "$RUNNER_TEMP/run.py" <<'P'
import sys
sys.path.insert(0, sys.argv.pop(1))
import play, updates
wait = play.Client.wait_for
play.Client.wait_for = lambda self, start, timeout: wait(self, start, timeout * 3)
play.windows.memory_free = lambda: 99999
play.OPTIONS.update(maxFps="30", renderDistance="2", simulationDistance="5", graphicsMode="0")
import os
if os.environ.get("BACKEND"): play.OPTIONS.update(preferredGraphicsBackend='"vulkan"')
sys.exit(updates.main())
P
timeout 2400 xvfb-run -a -s "-screen 0 1280x800x24 +extension GLX" python3 "$RUNNER_TEMP/run.py" "$top/tests/real-game" "$launch" $way --work "$RUNNER_TEMP/work" --javac "$JAVA_HOME_21_X64/bin/javac" --now $MORE > "$out/play.txt" 2>&1; echo "exit $?" >> "$out/play.txt"
cd "$RUNNER_TEMP/work" && find . \( -name "*.png" -o -name "*.log" -o -name "hs_err*" -o -name "crash-*.txt" -o -name "*.jsonl" -o -name "*.vtape" \) -size -20M -print0 | xargs -0 cp --parents -t "$out"
