EXE_FROM=next-alpha; LOADER=vanilla; MORE=; AS_MOD=
# The real Minecraft 1.8.9 with the Vigil.exe of the branch EXE_FROM. LOADER is set in front.
out="$RUNNER_TEMP/out"; mkdir -p "$out"; export PYTHONDONTWRITEBYTECODE=1 PYTHONUTF8=1; tmp=$(cygpath -m "$RUNNER_TEMP")
( git fetch -q --depth 1 origin "$EXE_FROM" && git worktree add -q --detach "$tmp/exe" FETCH_HEAD && cd "$tmp/exe" && git log --oneline -1 && (cd rust && rustup toolchain install > /dev/null 2>&1)
  cmake -S . -B build -A x64 -DVIGIL_BUILD_RUST=ON && cmake --build build --config Release --parallel ) > "$out/build.txt" 2>&1 &
builds=$!
mkdir -p "$RUNNER_TEMP/mesa"
curl -sSL -o "$RUNNER_TEMP/mesa.7z" https://github.com/pal1000/mesa-dist-win/releases/download/26.3.2/mesa3d-26.3.2-release-msvc.7z
echo "c84f03ab5732298821e9d72c9d459f5301a1f1a98ce9a195f0e5fabfc8056d08 *$RUNNER_TEMP/mesa.7z" > "$RUNNER_TEMP/sum"; sha256sum -c "$RUNNER_TEMP/sum" > "$out/mesa.txt" 2>&1 || exit 0
7z x -y -o"$RUNNER_TEMP/mesa" "$RUNNER_TEMP/mesa.7z" 'x64/*' >> "$out/mesa.txt" 2>&1
cp -r "$(cygpath -u "$JAVA_HOME_8_X64")" "$RUNNER_TEMP/java8"; for d in bin jre/bin; do cp "$RUNNER_TEMP/mesa/x64/"*.dll "$RUNNER_TEMP/java8/$d/"; done
wait $builds; echo "exit $?" >> "$out/build.txt"
export GALLIUM_DRIVER=llvmpipe LP_NUM_THREADS=2
[ "$LOADER" = forge ] && more=--forge || more=
way="--exe $tmp/exe/build/Release/Vigil.exe"; [ -n "$AS_MOD" ] && { way="--mod $(find "$tmp/exe/build" -name "Vigil-mod.jar" | head -1)"; more=; }
timeout 1800 python tests/real-game/play_1_8_9.py $way --to "$tmp/mc" --work "$tmp/work" --java "$tmp/java8/bin/java.exe" --now $more $MORE > "$out/play.txt" 2>&1; echo "exit $?" >> "$out/play.txt"
cd "$RUNNER_TEMP/work" && find . \( -name "*.png" -o -name "*.log" -o -name "hs_err*" -o -name "crash-*.txt" -o -name "*.jsonl" \) -size -20M -print0 | xargs -0 cp --parents -t "$out"

for t in $(find . -name "*.vtape"); do 7z a -mx=5 "$out/$(basename $t).7z" "$t" > /dev/null; done; find "$out" -name "*.7z" -size +90M -delete
