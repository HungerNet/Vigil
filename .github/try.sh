export VIGIL_COMPATIBILITY_DOWNLOAD=1 BACKEND= PROBE= QUIET=
V=1.8.9; LOADER=fabric; MORE='--fabric'; AS_MOD=1
# The real Minecraft 1.8.9 with Forge and Vigil's mod on Linux, on a screen that nobody sees, drawn by the processor.
out="$RUNNER_TEMP/out"; mkdir -p "$out"; export PYTHONDONTWRITEBYTECODE=1 PYTHONUTF8=1; top="$GITHUB_WORKSPACE"; mc="$RUNNER_TEMP/mc"
( (cd rust && rustup toolchain install > /dev/null 2>&1; cargo build --release -p vigil-dll) ) > "$out/build.txt" 2>&1 &
builds=$!
( sudo apt-get update; sudo apt-get install -y xvfb xdotool imagemagick libgl1 libgl1-mesa-dri libglx-mesa0 x11-xserver-utils libxcursor1 libxrandr2 libxxf86vm1 libxi6 libxtst6 openjdk-8-jre ) > "$out/mesa.txt" 2>&1; echo "exit $?" >> "$out/mesa.txt"
wait $builds; echo "exit $?" >> "$out/build.txt"
so="$top/rust/target/release/libvigil_dll.so"
python3 tools/make_mod.py --so "$so" --out "$RUNNER_TEMP/Vigil-mod.jar" >> "$out/build.txt" 2>&1
export LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe LP_NUM_THREADS=2
ls -d /usr/lib/jvm/* > "$out/java.txt"; /usr/lib/jvm/java-8-openjdk-amd64/jre/bin/java -version >> "$out/java.txt" 2>&1
timeout 1800 xvfb-run -a -s "-screen 0 1280x800x24 +extension GLX +extension RANDR" python3 tests/real-game/play_1_8_9.py --mod "$RUNNER_TEMP/Vigil-mod.jar" --to "$mc" --work "$RUNNER_TEMP/work" --java "/usr/lib/jvm/java-8-openjdk-amd64/jre/bin/java" --now $MORE > "$out/play.txt" 2>&1; echo "exit $?" >> "$out/play.txt"
cd "$RUNNER_TEMP/work" && find . \( -name "*.png" -o -name "*.log" -o -name "hs_err*" -o -name "crash-*.txt" -o -name "*.jsonl" \) -size -20M -print0 | xargs -0 cp --parents -t "$out"
