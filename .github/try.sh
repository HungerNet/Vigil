V=26.4.1; LOADER=neoforge; AS_MOD=; MORE=''
export VIGIL_VERSION=$(sed -n "s/^version: *'\([^']*\)'.*/\1/p" version.yaml) VIGIL_BUILD_ID=try
# The real game, drawn by the processor (Mesa), played by tests/real-game/play.py. V, LOADER and MORE are set in front.
out="$RUNNER_TEMP/out"; mkdir -p "$out"; export PYTHONDONTWRITEBYTECODE=1 PYTHONUTF8=1
top=$(cygpath -m "$GITHUB_WORKSPACE"); mc="$(cygpath -m "$RUNNER_TEMP")/mc"
src="$top"
if [ -n "$EXE_FROM" ]; then src="$(cygpath -m "$RUNNER_TEMP")/exe"; git fetch -q --depth 1 origin "$EXE_FROM" && git worktree add -q --detach "$src" FETCH_HEAD; git -C "$src" log --oneline -1 > "$out/exe-from.txt"; fi
( cd "$src"; (cd rust && rustup toolchain install > /dev/null 2>&1)
  cmake -S . -B build -A x64 -DVIGIL_BUILD_RUST=ON && cmake --build build --config Release --target $([ -n "$AS_EXE" ] && echo VigilApp || echo Vigil) &&
  cd rust && CARGO_TARGET_DIR="$src/build/harness" cargo build --release -p vigil-runtime --bin vigil-runtime-harness ) > "$out/build.txt" 2>&1 &
builds=$!
( [ "$LOADER" = vanilla ] && l="" || l="--$LOADER"
  python tests/real-game/get.py $V --to "$mc" --runtime $l --java "$JAVA_HOME_21_X64/bin/java.exe" $BESIDE ) > "$out/get.txt" 2>&1 &
gets=$!
mkdir -p "$RUNNER_TEMP/mesa"
curl -sSL -o "$RUNNER_TEMP/mesa.7z" https://github.com/pal1000/mesa-dist-win/releases/download/26.3.2/mesa3d-26.3.2-release-msvc.7z
echo "c84f03ab5732298821e9d72c9d459f5301a1f1a98ce9a195f0e5fabfc8056d08 *$RUNNER_TEMP/mesa.7z" > "$RUNNER_TEMP/sum"; sha256sum -c "$RUNNER_TEMP/sum" > "$out/mesa.txt" 2>&1 || exit 0
7z x -y -o"$RUNNER_TEMP/mesa" "$RUNNER_TEMP/mesa.7z" 'x64/*' >> "$out/mesa.txt" 2>&1; ls -la "$RUNNER_TEMP/mesa/x64" >> "$out/mesa.txt"
wait $builds; echo "exit $?" >> "$out/build.txt"; wait $gets; echo "exit $?" >> "$out/get.txt"
launch=$(ls "$mc/$V"/launch-*.json | tail -1); java=$(python -c "import json,sys; print(json.load(open(sys.argv[1]))['runtime'])" "$launch")
cp "$RUNNER_TEMP/mesa/x64/"*.dll "$(dirname "$(cygpath -u "$java")")/"
if [ -f "$RUNNER_TEMP/mesa/x64/lvp_icd.x86_64.json" ]; then export VK_DRIVER_FILES="$(cygpath -w "$RUNNER_TEMP/mesa/x64/lvp_icd.x86_64.json")"; fi
export GALLIUM_DRIVER=llvmpipe LP_NUM_THREADS=2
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
dll=$(find "$src/build" -name Vigil.dll | head -1)
way="--dll $dll"
if [ -n "$AS_MOD" ]; then python tools/make_mod.py --dll "$dll" --out build/Vigil-mod.jar >> "$out/build.txt" 2>&1; way="--mod build/Vigil-mod.jar"; fi
if [ -n "$AS_EXE" ]; then way="--exe $(find "$src/build" -name Vigil.exe | head -1)"; fi
timeout 2400 python "$RUNNER_TEMP/run.py" "$top/tests/real-game" "$launch" $way \
  --work "$RUNNER_TEMP/work" --javac "$JAVA_HOME_21_X64/bin/javac.exe" --now $MORE > "$out/play.txt" 2>&1; echo "exit $?" >> "$out/play.txt"
cd "$RUNNER_TEMP/work" && find . \( -name "*.png" -o -name "*.log" -o -name "hs_err*" -o -name "crash-*.txt" -o -name "*.jsonl" -o -name "*.vtape" \) -size -20M -print0 | xargs -0 cp --parents -t "$out"

# The big recording as well, packed, when it fits.
for t in $(find . -name "*.vtape" -size +20M); do 7z a -mx=5 "$out/$(basename $t).7z" "$t" > /dev/null; done; find "$out" -name "*.7z" -size +90M -delete
