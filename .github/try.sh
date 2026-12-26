export BACKEND=lavapipe
V=26.4.1; LOADER=neoforge; AS_MOD=; MORE=''
export VIGIL_VERSION=$(sed -n "s/^version: *'\([^']*\)'.*/\1/p" version.yaml) VIGIL_BUILD_ID=try
# The real game on a Mac. V, LOADER and MORE are set in front.
out="$RUNNER_TEMP/out"; mkdir -p "$out"; export PYTHONDONTWRITEBYTECODE=1 PYTHONUTF8=1; top="$GITHUB_WORKSPACE"; mc="$RUNNER_TEMP/mc"; J="$JAVA_HOME"
t() { perl -e 'alarm shift; exec @ARGV' "$@"; }
case "$PROBE" in click*)
  perl -0pi -e 's|(let taken = self.core.on\("utilities.fastBuy"\) && self.core.utilities.input.page_is_open\(\);)|$1\n        log::write(b"runtime", format!("PROBE shop click: slot {slot}, on {}, open {}", self.core.on("utilities.fastBuy"), self.core.utilities.input.page_is_open()).as_bytes());|' rust/crates/vigil-runtime/src/game/runtime.rs
  git diff --stat > "$out/patch.txt";;
esac
( (cd rust && rustup toolchain install > /dev/null 2>&1; cargo build --release -p vigil-dll && cargo build --release -p vigil-runtime --bin vigil-runtime-harness) ) > "$out/build.txt" 2>&1 &
builds=$!
( [ "$LOADER" = vanilla ] && l="" || l="--$LOADER"; python3 tests/real-game/get.py $V --to "$mc" --runtime $l --java "$J/bin/java" ) > "$out/get.txt" 2>&1 &
gets=$!
{ system_profiler SPDisplaysDataType; sysctl hw.memsize hw.ncpu; python3 --version; sqlite3 "$HOME/Library/Application Support/com.apple.TCC/TCC.db" "select service,client,auth_value from access"; } > "$out/system.txt" 2>&1
screencapture -x "$out/desktop.png" >> "$out/system.txt" 2>&1
wait $builds; echo "exit $?" >> "$out/build.txt"; wait $gets; echo "exit $?" >> "$out/get.txt"
launch=$(ls "$mc/$V"/launch-*.json | tail -1); lib="$top/rust/target/release/libvigil_dll.dylib"; way="--dll $lib"
if [ -n "$AS_MOD" ]; then
  python3 tools/make_mod.py --dylib "$lib" --out "$RUNNER_TEMP/Vigil-mod.jar" >> "$out/build.txt" 2>&1; way="--mod $RUNNER_TEMP/Vigil-mod.jar"
  for x in file loads; do t 600 python3 tools/ci/mod_checks.py $x --dylib "$lib" --work "$RUNNER_TEMP/mod-$x" --java "$J/bin/java" >> "$out/checks.txt" 2>&1; echo "exit $?" >> "$out/checks.txt"; done
fi
if [ "$BACKEND" = lavapipe ]; then
  { brew install --quiet mesa vulkan-loader vulkan-tools; B=$(brew --prefix); ls $B/share/vulkan/icd.d $B/lib/libvulkan* $B/lib/libEGL* $B/lib/*lvp*; } > "$out/mesa.txt" 2>&1
  B=$(brew --prefix); export VK_DRIVER_FILES=$(ls $B/share/vulkan/icd.d/*lvp*.json | head -1) SDL_VULKAN_LIBRARY=$B/lib/libvulkan.dylib DYLD_FALLBACK_LIBRARY_PATH=$B/lib
  export JAVA_TOOL_OPTIONS="-Drenderpearl.vulkan.allowcpudevice=1 -Dorg.lwjgl.vulkan.libname=$B/lib/libvulkan.dylib"
  vulkaninfo --summary >> "$out/mesa.txt" 2>&1
fi
if [ -n "$PROBE" ]; then
  perl -0pi -e 's|(            case "suggest" ->)|            case "limit" -> onClient(() -> { Object of = Names.call(mc, "getFramerateLimitTracker"); say("limit " + Names.call(of, "getThrottleReason") + " " + Names.call(of, "getFramerateLimit") + "; " + Names.call(mc, "getFps") + " frames; heap " + ((Runtime.getRuntime().totalMemory() - Runtime.getRuntime().freeMemory()) >> 20)); });\n$1|' tests/real-game/driver/Driver.java
  grep -c 'case "limit"' tests/real-game/driver/Driver.java > "$out/patched.txt"
fi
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
cat > "$RUNNER_TEMP/allow.sh" <<'A'
# macOS asks whether the runner's program may look for devices in the network; the question lies over the game and takes the keys.
for i in $(seq 1 25); do sleep 2
  for p in UserNotificationCenter "System Settings" CoreServicesUIAgent; do osascript -e "tell application \"System Events\" to tell process \"$p\" to click button \"Allow\" of window 1" 2>/dev/null && echo "allowed in $p after $((i*2)) s"; done
done
A
sudo mdutil -a -i off > "$out/quiet.txt" 2>&1; sudo tmutil disable >> "$out/quiet.txt" 2>&1
export LP_NUM_THREADS=2
defaults write NSGlobalDomain NSAppSleepDisabled -bool YES; defaults write com.apple.dock autohide -bool true; killall Dock
caffeinate -dimsu -t 3000 &
if [ -n "$QUIET" ]; then
  { sudo sysctl -w kern.timer.coalescing_enabled=0; sysctl kern.timer; } >> "$out/quiet.txt" 2>&1
  for k in ApplePressAndHoldEnabled NSAutomaticTextCompletionEnabled NSAutomaticSpellingCorrectionEnabled NSAutomaticInlinePredictionEnabled; do defaults write NSGlobalDomain $k -bool false; done
fi
bash "$RUNNER_TEMP/allow.sh" > "$out/allow.txt" 2>&1 &
( for i in $(seq 1 30); do sleep 45; date; sysctl vm.swapusage; top -l 2 -n 14 -o cpu -stats pid,command,cpu,mem,threads | tail -26; done > "$out/top.txt" 2>&1 ) &
( sleep 150; screencapture -x "$out/desktop-150.png" ) &
( sleep 200; for p in $(pgrep -f driver.Driver); do ps -o pid,command -p $p | cut -c1-100; t 60 "$J/bin/jstack" -l $p; t 60 sample $p 2; done > "$out/threads.txt" 2>&1 ) &
t 1900 python3 "$RUNNER_TEMP/run.py" "$top/tests/real-game" "$launch" $way --work "$RUNNER_TEMP/work" --javac "$J/bin/javac" --now $MORE > "$out/play.txt" 2>&1; echo "exit $?" >> "$out/play.txt"
screencapture -x "$out/desktop-end.png"
cd "$RUNNER_TEMP/work" && find . \( -name "*.png" -o -name "*.log" -o -name "hs_err*" -o -name "crash-*.txt" -o -name "*.jsonl" \) -size -20480k -print0 | rsync -a --from0 --files-from=- . "$out/"
