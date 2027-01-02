#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$ROOT"
language=${1:-rust}
target=${2:-ppsspp}
export PV_RUN=${PV_RUN:-$(python3 -c 'import secrets; print(secrets.token_hex(8))')}
export PV_GIT=$(git rev-parse --short=12 HEAD)
export PV_BUILD=${PV_BUILD:-$language-$PV_GIT}
export PV_SECONDS=${3:-10} PV_LINK=0 PV_BASELINE=0 PV_CAPTURE=${PV_CAPTURE:-0}
[[ $language =~ ^(cpp|rust)$ && $target =~ ^(psp|ppsspp|standalone)$ && $PV_SECONDS =~ ^([1-9]|[1-5][0-9]|60)$ &&
   $PV_RUN =~ ^[a-zA-Z0-9_-]{1,20}$ && $PV_BUILD =~ ^[a-zA-Z0-9_-]{1,24}$ && $PV_CAPTURE =~ ^[01]$ ]] ||
    { echo "build.sh [cpp|rust] [psp|ppsspp|standalone] [1..60]" >&2; exit 2; }
if [[ $target == psp ]]; then PV_LINK=1; fi
if [[ $target == standalone ]]; then
    [[ $language == cpp ]] || { echo "standalone requires cpp" >&2; exit 2; }
    PV_BASELINE=1
fi
export FC_CLIP=${FC_CLIP:-standard}
[[ $FC_CLIP == standard || ( $FC_CLIP =~ ^(ge|overlap|paired|single)$ && $target == ppsspp && $language == rust ) ]] || exit 2
export FC_RENDER=${FC_RENDER:-stable} FC_BUDGET=${FC_BUDGET:-14}
seam_traces='splice|fringe|splice-fringe|splice-pack|splice-align|splice-wide|splice-scroll|splice-retire|splice-lattice|splice-shade|splice-queue|splice-prepare|splice-columns|splice-lead|splice-strips|splice-lead-strips|splice-cross|splice-fused|splice-crest|splice-arrival|splice-next|splice-arrival-crest|splice-next-crest|splice-perimeter|splice-neighbors|splice-corners|splice-slopes|splice-slide|splice-prefix|splice-early|splice-xz|splice-quads'
seam_modes="${seam_traces}|footprint|splice-mask|splice-rows"
tower_modes='sky-limit|sky-copy|sky-merge|sky-slabs|sky-window|sky-cycle|sky-shallows|sky-fair|sky-bank|sky-batch|sky-rims|sky-initial'
[[ $FC_RENDER =~ ^(stable|${tower_modes}|carts|lamps|roofs|lit|reach|lightwork|litmask|retain|stride|strata|late|relight|words|ranges|offsets|formats|equipment|colors|inlays|animals|herd|singles|parcels|buried|guard|occlusion|crop|window|slabs|paced|staged|ahead|projected|sphere|patchbits|materials|lattice|linear|water|predict|portals|rim|border|tileedges|gridfar|${seam_modes}|aged|aged-ring|postwait|postwait30|direct|buffered|pipeline|origin|batch|masks|slices|adaptive|adaptive-15|carry|order|seams|sections|atlas|balanced)$ && $FC_BUDGET =~ ^(2|4|6|8|14)$ ]] || exit 2
export FC_VIEW=${FC_VIEW:-full} FC_RADIUS=${FC_RADIUS:-6} FC_FAR=${FC_FAR:-512}
[[ $FC_VIEW =~ ^(full|tower|tower-pass|tower-lines|tower-unload|tower-water|tower-deck|tower-farm|current|bend|archive|workshop|relamp|geology|underground|still|spin|fixed|faronly|nearonly|nohud|sky)$ ]] || exit 2
[[ $FC_RADIUS =~ ^(4|6|8)$ && $FC_FAR =~ ^(512|1024)$ ]] || exit 2
if [[ $FC_VIEW =~ ^(geology|underground)$ && $target != ppsspp ]]; then exit 2; fi
if [[ $FC_RENDER =~ ^(${seam_modes})$ ]]; then
    [[ $target == ppsspp && $language == rust &&
       ( ${FC_SCENE:-} =~ ^(walk|glide|build|movie)$ ||
         ( ${FC_SCENE:-} == play && $FC_RENDER == splice-quads && $FC_VIEW == full &&
           $FC_RADIUS == 6 && $FC_FAR == 512 && $FC_BUDGET == 14 && $FC_CLIP == standard ) ) ]] || exit 2
fi
if [[ $FC_RENDER =~ ^(linear|direct|buffered|pipeline)$ ]]; then
    [[ $target == ppsspp && $FC_VIEW == fixed && ${FC_SCENE:-} == walk ]] || exit 2
fi
if [[ $FC_RENDER =~ ^(paced|staged|ahead)$ ]]; then
    [[ $target == ppsspp && $FC_VIEW == full && ${FC_SCENE:-} =~ ^(glide|build|walk|movie)$ &&
       $FC_RADIUS == 6 && $FC_FAR == 512 && $FC_BUDGET == 14 ]] || exit 2
fi
FC_TIMELINE=${FC_TIMELINE:-0}
if [[ $FC_TIMELINE == 1 && ${FC_SCENE:-} == play ]]; then
    [[ $target == ppsspp && $language == rust && $FC_VIEW == full &&
       $FC_RENDER =~ ^(stable|splice-quads)$ && $FC_RADIUS == 6 && $FC_FAR == 512 &&
       $FC_BUDGET == 14 && $FC_CLIP == standard ]] || exit 2
elif [[ $FC_TIMELINE == 1 && $FC_VIEW == bend ]]; then
    [[ $target == ppsspp && $language == rust && ${FC_SCENE:-} == walk &&
       $FC_RENDER =~ ^(stable|window|masks|slices|adaptive|adaptive-15)$ ]] || exit 2
elif [[ $FC_TIMELINE != 0 ]]; then
    [[ $FC_TIMELINE == 1 && $target == ppsspp && $language == rust && ${FC_SCENE:-} == glide &&
       $FC_VIEW == full && $FC_RENDER =~ ^(stable|masks|slices|adaptive|carry|${seam_traces})$ &&
       ${FC_MODE:-} =~ ^(summit|high|forest|dive|turn|coast|frontier)$ ]] || exit 2
fi
if [[ $FC_RENDER == aged || $FC_RENDER == aged-ring || $FC_RENDER == carry ]]; then
    [[ $target == ppsspp && $language == rust && ${FC_SCENE:-} =~ ^(glide|movie)$ && $FC_VIEW == full &&
       ${FC_MODE:-} =~ ^(summit|high|forest|dive|turn|coast|frontier)$ ]] || exit 2
fi
if [[ $FC_RENDER == postwait30 ]]; then
    [[ $FC_RADIUS == 8 && $FC_FAR == 512 ]] || exit 2
fi
if [[ $FC_RENDER == postwait || $FC_RENDER == postwait30 ]]; then
    [[ $target == ppsspp && $language == rust && ${FC_SCENE:-} =~ ^(glide|movie)$ && $FC_VIEW == full &&
       ${FC_MODE:-} =~ ^(summit|high|forest|dive|turn|coast|frontier)$ && $FC_BUDGET == 14 ]] || exit 2
fi
FC_COVERAGE=${FC_COVERAGE:-0}
if [[ $FC_COVERAGE != 0 ]]; then
    [[ $FC_COVERAGE == 1 && $target == ppsspp && $language == rust && ${FC_SCENE:-} == movie &&
       ${FC_MODE:-} =~ ^(summit|high|forest|dive|turn|coast|frontier|bend)$ && ! $FC_RENDER =~ ^(paced|staged|ahead)$ ]] || exit 2
fi
export FC_PER_TICK=${FC_PER_TICK:-0}
[[ $FC_PER_TICK == 0 || ( $FC_PER_TICK == 1 && $FC_COVERAGE == 1 ) ]] || exit 2
export FC_SEED=${FC_SEED:-7}
export FC_SCENE=${FC_SCENE:-hello} FC_MODE=${FC_MODE:-baseline}
export FC_TERRAIN_PASS=${FC_TERRAIN_PASS:-both}
if [[ $FC_TERRAIN_PASS != both ]]; then
    [[ $FC_TERRAIN_PASS =~ ^(detail|horizon)$ && $target == ppsspp && $PV_LINK == 0 &&
       $FC_VIEW =~ ^(current|tower-deck)$ && $FC_SCENE == walk && $FC_RENDER == stable ]] || exit 2
fi
tower_view='^(tower|tower-pass|tower-lines|tower-unload|tower-water|tower-deck|tower-farm|current|bend)$'
if [[ $FC_RENDER =~ ^(${tower_modes})$ && ! $FC_VIEW =~ $tower_view ]]; then exit 2; fi
if [[ $FC_MODE =~ $tower_view && $FC_VIEW != "$FC_MODE" ]]; then exit 2; fi
# The console exception is only the four-second, full night deck.
# The save trial checks below still enforce the exact workload.
deck_window=0
if [[ $FC_VIEW == tower-deck && $FC_RENDER == window && $target == psp &&
      $PV_LINK == 1 && $FC_TERRAIN_PASS == both && $FC_SCENE == walk && $PV_CAPTURE == 0 ]]; then
    deck_window=1
fi
if [[ $FC_RENDER == adaptive-15 ]]; then
    [[ $FC_VIEW == bend && $target == ppsspp && $FC_BUDGET == 14 &&
       ( $FC_TIMELINE == 1 || $FC_COVERAGE == 1 ) ]] || exit 2
fi
diagnostic=0
if [[ $FC_VIEW == bend && $target == ppsspp && $PV_LINK == 0 &&
      ( $FC_TIMELINE == 1 || $FC_COVERAGE == 1 ) && $FC_RENDER =~ ^(masks|slices|adaptive|adaptive-15)$ ]]; then
    diagnostic=1
elif [[ $FC_VIEW == tower-farm && $FC_RENDER != stable ]]; then
    [[ ( $target == ppsspp && $PV_LINK == 0 &&
         $FC_RENDER =~ ^(window|sky-limit|sky-copy|sky-merge|sky-window|sky-cycle)$ ) ||
       ( $target == psp && $PV_LINK == 1 && $PV_CAPTURE == 0 && $FC_SCENE == walk &&
         $FC_TERRAIN_PASS == both && $FC_RENDER == sky-cycle ) ]] || exit 2
    diagnostic=1
elif [[ $FC_VIEW =~ ^(current|bend|tower-deck)$ && $FC_RENDER != stable ]]; then
    [[ ( $target == ppsspp && $PV_LINK == 0 && $FC_RENDER == window ) || $deck_window == 1 ]] || exit 2
    diagnostic=1
fi
if [[ $FC_VIEW == tower-water && ! $FC_RENDER =~ ^(sky-cycle|sky-shallows)$ ]]; then exit 2; fi
if [[ $FC_RENDER == sky-shallows && $FC_VIEW != tower-water ]]; then exit 2; fi
if [[ $FC_RENDER == sky-rims && $target == psp ]]; then
    [[ $PV_LINK == 1 && $PV_CAPTURE == 0 && $FC_SCENE == walk && $FC_TERRAIN_PASS == both ]] || exit 2
fi
if [[ $FC_VIEW == tower-lines && ! $FC_RENDER =~ ^(sky-window|sky-fair|sky-bank|sky-batch|sky-rims|sky-initial)$ ]]; then exit 2; fi
if [[ $FC_RENDER =~ ^(sky-bank|sky-batch|sky-rims|sky-initial)$ && $FC_VIEW != tower-lines ]]; then exit 2; fi
if [[ $FC_VIEW =~ $tower_view ]]; then
    [[ $language == rust && ( ( $FC_SCENE == walk && $FC_MODE == baseline ) ||
       ( $target == ppsspp && $FC_SCENE == movie && $FC_MODE == "$FC_VIEW" ) ) &&
       $FC_SEED == 7 && $FC_RADIUS == 6 && $FC_FAR == 512 &&
       ( $FC_BUDGET == 14 || ( $FC_VIEW == bend && $target == ppsspp &&
                              ( $FC_TIMELINE == 1 || $FC_COVERAGE == 1 ) ) ) &&
       ( $FC_RENDER =~ ^(stable|${tower_modes})$ || $diagnostic == 1 ) && $FC_CLIP == standard && $PV_SECONDS == 4 ]] || exit 2
    # This ordinary game save is generated on the PC. Only the initial
    # island is embedded in the PRX. Expected results stay on the host.
    mkdir -p build/tower
    export FC_TOWER="$ROOT/build/tower/$PV_RUN.fcs"
    tower_example=foundry
    if [[ $FC_VIEW == current || $FC_VIEW == bend ]]; then tower_example=current; fi
    if [[ $FC_VIEW == tower-deck ]]; then tower_example=natural_trap; fi
    cargo run --release --quiet --locked --manifest-path engine/Cargo.toml \
        --features poll-depots --example "$tower_example" -- "--$FC_VIEW" "$FC_TOWER" > "$FC_TOWER.txt"
fi
if [[ $FC_VIEW =~ ^(workshop|relamp)$ || $FC_RENDER =~ ^(lamps|roofs|lit|reach|lightwork|litmask|retain|stride|strata|late|relight)$ || ( $FC_SCENE == movie && $FC_MODE =~ ^(workshop|relamp)$ ) ]]; then
    [[ $target == ppsspp && $language == rust && $FC_RENDER =~ ^(stable|lamps|roofs|lit|reach|lightwork|litmask|retain|stride|strata|late|relight)$ &&
       ( ( $FC_SCENE == build && $FC_VIEW =~ ^(workshop|relamp)$ ) || ( $FC_SCENE == movie && $FC_MODE =~ ^(workshop|relamp)$ ) ) ]] || exit 2
fi
if [[ $FC_VIEW == archive ]]; then
    [[ $target == ppsspp && $FC_SCENE == build && $FC_RENDER =~ ^(stable|ranges|words)$ ]] || exit 2
fi
if [[ $FC_SCENE == movie && $FC_MODE == archive ]]; then
    [[ $target == ppsspp && $FC_RENDER =~ ^(stable|ranges|words)$ ]] || exit 2
elif [[ $FC_RENDER =~ ^(ranges|words)$ ]]; then
    [[ $target == ppsspp && $language == rust && $FC_SCENE =~ ^(walk|build|glide)$ ]] || exit 2
fi
if [[ $FC_RENDER =~ ^(offsets|formats|equipment|colors|inlays|crop|window)$ && $deck_window == 0 ]]; then
    [[ $target == ppsspp && $language == rust && $FC_SCENE =~ ^(walk|glide|build|movie)$ ]] || exit 2
fi
if [[ $FC_RENDER == carts ]]; then
    [[ $target == ppsspp && $FC_SCENE == movie && $language == rust && $FC_MODE =~ ^(depot|shuttle)$ ]] || exit 2
fi
export FC_EDIT_MS=${FC_EDIT_MS:-8}
export FC_LIGHTING=${FC_LIGHTING:-local}
if [[ $FC_EDIT_MS != 8 ]]; then
    [[ $FC_SCENE == play && $FC_RENDER == splice-quads && $FC_LIGHTING == deferred &&
       ( $FC_EDIT_MS == auto || ( $FC_TIMELINE == 1 && $FC_EDIT_MS =~ ^(2|4|6)$ ) ) ]] || exit 2
fi
edit_previews='cycle|fair|bank|batch|initial'
[[ $FC_LIGHTING =~ ^(classic|local|deferred|${edit_previews})$ ]] || exit 2
export FC_MESH_ALLOC=${FC_MESH_ALLOC:-spans}
if [[ $FC_MESH_ALLOC == early-words ]]; then
    [[ $FC_SCENE == play && $target == ppsspp && $FC_RENDER == splice-quads &&
       $FC_TIMELINE == 0 && $FC_EDIT_MS == auto ]] || exit 2
else
    [[ $FC_MESH_ALLOC =~ ^(grow|packed|planned|reserve|shared|windowed|spans)$ ]] || exit 2
fi
export FC_DEPOT_POLICY=${FC_DEPOT_POLICY:-events}
[[ $FC_DEPOT_POLICY =~ ^(events|poll)$ ]] || exit 2
# Reuse the lower unchanged part of small edited meshes. Keep the
# benchmark, PSPLink payload and independent previews on their own paths.
FC_EDIT_COPY=${FC_EDIT_COPY:-prefix}
[[ $FC_EDIT_COPY =~ ^(sections|prefix)$ ]] || exit 2
export FC_EDIT_SHIFT=${FC_EDIT_SHIFT:-words}
[[ $FC_EDIT_SHIFT =~ ^(bytes|words)$ ]] || exit 2
export FC_CARTS=${FC_CARTS:-smooth}
[[ $FC_CARTS =~ ^(step|smooth)$ ]] || exit 2
if [[ $FC_RENDER == singles || $FC_RENDER == parcels ]]; then
    [[ $FC_SCENE == movie && $target == ppsspp && $FC_MODE =~ ^(items96|items192|mixed192)$ ]] || exit 2
fi
if [[ $FC_RENDER == animals || $FC_RENDER == herd ]]; then
    [[ $FC_SCENE == movie && $target == ppsspp && $FC_MODE =~ ^(herd12|herd24|herd48)$ ]] || exit 2
fi
export FC_EQUIPMENT=${FC_EQUIPMENT:-patterned}
[[ $FC_EQUIPMENT =~ ^(classic|patterned)$ ]] || exit 2
export FC_SHALLOWS=${FC_SHALLOWS:-0}
export FC_RIPPLES=${FC_RIPPLES:-0}
if [[ $FC_RIPPLES != 0 ]]; then
    [[ $FC_RIPPLES == 1 && $FC_SHALLOWS == 4 && $target == ppsspp &&
       $FC_SCENE == play && $FC_TIMELINE == 1 && ${FC_WADE:-0} == 0 ]] || exit 2
fi
export FC_WATER_GRADE=${FC_WATER_GRADE:-0}
if [[ $FC_WATER_GRADE != 0 ]]; then
    [[ $FC_WATER_GRADE == 1 && $FC_RIPPLES == 1 && ${FC_LOCAL_TILES:-0} == 0 ]] || exit 2
fi
export FC_WATER_FALLS=${FC_WATER_FALLS:-0}
if [[ $FC_WATER_FALLS != 0 ]]; then
    [[ $FC_WATER_FALLS == 1 && $FC_WATER_GRADE == 1 && ${FC_WATER_RENEW:-0} == 0 ]] || exit 2
fi
export FC_WATER_RENEW=${FC_WATER_RENEW:-0}
if [[ $FC_WATER_RENEW != 0 ]]; then
    [[ $FC_WATER_RENEW == 1 && $FC_WATER_GRADE == 1 ]] || exit 2
fi
export FC_LOCAL_TILES=${FC_LOCAL_TILES:-0}
if [[ $FC_LOCAL_TILES != 0 ]]; then
    [[ $FC_LOCAL_TILES == 1 && $FC_SHALLOWS == 4 && $target == ppsspp &&
       $FC_SCENE == play && $FC_TIMELINE == 1 && ${FC_WADE:-0} == 0 ]] || exit 2
fi
export FC_WADE=${FC_WADE:-0}
[[ $FC_WADE =~ ^[01]$ ]] || exit 2
if [[ $FC_SHALLOWS != 0 || $FC_WADE == 1 ]]; then
    [[ $FC_SHALLOWS =~ ^(0|4|8)$ && $target == ppsspp && $language == rust &&
       $FC_SCENE == play && $FC_TIMELINE == 1 && $FC_RENDER == stable && $FC_LIGHTING == local ]] || exit 2
fi
export FC_SHORE=${FC_SHORE:-0}
[[ $FC_SHORE =~ ^(0|1|camp)$ ]] || exit 2
if [[ $FC_SHORE == camp && $FC_SHALLOWS != 0 ]]; then exit 2; fi
if [[ $FC_SHORE != 0 ]]; then
    [[ $target == ppsspp && $language == rust && $FC_SCENE == play &&
       $FC_TIMELINE == 1 && $FC_RENDER == stable && $FC_LIGHTING == local &&
       $FC_WADE == 0 && $FC_WATER_RENEW == 0 && $FC_LOCAL_TILES == 0 ]] || exit 2
fi
FC_LAVA_LIGHT=${FC_LAVA_LIGHT:-0}
if [[ $FC_LAVA_LIGHT != 0 ]]; then
    if [[ $FC_LAVA_LIGHT =~ ^(spare|bank|batch|rim|tone|hue|current|streams|falls)$ && $FC_EDIT_COPY != prefix ]]; then exit 2; fi
    [[ $FC_LAVA_LIGHT =~ ^(1|bounds|spare|bank|batch|rim|tone|hue|current|streams|falls)$ && $target == ppsspp && $language == rust &&
       $FC_SCENE == play && $FC_TIMELINE == 1 && $FC_RENDER == stable &&
       $FC_LIGHTING == local && $FC_SHORE == 0 && $FC_SHALLOWS == 0 && $FC_WADE == 0 ]] || exit 2
fi
export FC_SEA_REFILL=${FC_SEA_REFILL:-0}
[[ $FC_SEA_REFILL =~ ^[01]$ ]] || exit 2
if [[ $FC_SEA_REFILL == 1 ]]; then
    [[ $FC_SHORE == 1 && $FC_SHALLOWS == 4 && $FC_RIPPLES == 0 ]] || exit 2
fi
export FC_SEA_PAIL=${FC_SEA_PAIL:-0}
[[ $FC_SEA_PAIL == 0 || ( $FC_SEA_PAIL =~ ^(1|all)$ && $FC_SEA_REFILL == 1 ) ]] || exit 2
export FC_POOL=${FC_POOL:-auto}
[[ $FC_POOL == auto || ( $FC_POOL =~ ^(off|walls)$ && $target == ppsspp && $FC_SCENE == play && $language == rust ) ]] || exit 2
export FC_ITEMS=${FC_ITEMS:-parcels}
[[ $FC_ITEMS =~ ^(inline|singles|parcels)$ ]] || exit 2
export FC_ANIMALS=${FC_ANIMALS:-cached}
[[ $FC_ANIMALS =~ ^(inline|cached)$ ]] || exit 2
export FC_ROOM_TRACE=${FC_ROOM_TRACE:-0}
export FC_RESTORE_TRIAL=${FC_RESTORE_TRIAL:-off}
if [[ $FC_RESTORE_TRIAL != off ]]; then
    [[ $FC_RESTORE_TRIAL =~ ^(full|reuse|far|packed|planned|repeat|reserve|shared|windowed|spans|early|early-align|early-words|early-five|reference|frustum)$ && $FC_SCENE == play && $target == ppsspp &&
       $language == rust && $FC_ROOM_TRACE == 0 && $FC_RENDER == stable ]] || exit 2
fi
export FC_ROOM_LOAD=${FC_ROOM_LOAD:-reuse}
[[ $FC_ROOM_LOAD =~ ^(full|reuse)$ ]] || exit 2
export FC_ROOM_REUSE=${FC_ROOM_REUSE:-0}
if [[ $FC_ROOM_REUSE != 0 ]]; then
    [[ $FC_ROOM_TRACE == 1 && $FC_ROOM_REUSE == 1 ]] || exit 2
fi
export FC_ROOM_ROWS=${FC_ROOM_ROWS:-0}
if [[ $FC_ROOM_ROWS != 0 ]]; then
    [[ $FC_ROOM_REUSE == 1 && $FC_ROOM_ROWS == 1 && $FC_RENDER == stable ]] || exit 2
fi
export FC_ROOM_STRIDE=${FC_ROOM_STRIDE:-0}
if [[ $FC_ROOM_STRIDE != 0 ]]; then
    [[ $FC_ROOM_TRACE == 1 && $FC_ROOM_STRIDE == 1 && $FC_ROOM_REUSE == 0 ]] || exit 2
fi
export FC_ROOM_TRANSFER=${FC_ROOM_TRANSFER:-classic}
if [[ $FC_ROOM_TRANSFER != classic ]]; then
    [[ $FC_ROOM_TRACE == 1 && $FC_ROOM_TRANSFER =~ ^(packed|paced|auto)$ ]] || exit 2
fi
if [[ $FC_SCENE == play && ( $FC_RENDER == splice-quads || $FC_TIMELINE == 1 ) ]]; then
    [[ $FC_ROOM_TRACE == 0 && $FC_RESTORE_TRIAL == off && $FC_POOL == auto ]] || exit 2
fi
if [[ $FC_LIGHTING =~ ^(${edit_previews})$ ]]; then
    [[ $FC_SCENE == play && $target == ppsspp && $language == rust && $FC_RENDER == stable &&
       $FC_VIEW == full && $FC_RESTORE_TRIAL == off && $FC_ROOM_TRACE == 0 && $FC_POOL == auto &&
       $FC_MESH_ALLOC == spans && $FC_RADIUS == 6 && $FC_FAR == 512 &&
       $FC_BUDGET == 14 && $FC_CLIP == standard ]] || exit 2
fi
if [[ $FC_ROOM_TRACE != 0 ]]; then
    [[ $FC_ROOM_TRACE == 1 && $FC_SCENE == play && $target == ppsspp && $language == rust ]] || exit 2
fi
if [[ $FC_SCENE != hello ]]; then
    [[ $language == rust && $FC_SCENE =~ ^(save|movie|glide|build|walk|play|pause|horizon|stream|panorama|arch|triangle|islands|grid|flat|ridge|caves|checker)$ ]] ||
        { echo "invalid scene or language" >&2; exit 2; }
    [[ $FC_SEED =~ ^[0-9]{1,10}$ ]] && ((10#$FC_SEED <= 4294967295)) || exit 2
    if [[ $FC_SCENE =~ ^(movie|save)$ && $target != ppsspp ]]; then exit 2; fi
    if [[ $FC_SCENE == movie && $FC_MODE =~ ^(tower|tower-pass|tower-lines|tower-unload|tower-water|tower-deck|tower-farm|current|bend|walk|geology|underground|build|archive|rail|railstep|depot|shuttle|workshop|relamp|herd12|herd24|herd48|items96|items192|mixed192)$ ]]; then
        [[ ! $FC_RENDER =~ ^(paced|staged|ahead)$ ]] || exit 2
    elif [[ $FC_SCENE =~ ^(movie|glide)$ ]]; then
        [[ $FC_MODE =~ ^(summit|high|forest|dive|turn|coast|frontier)$ ]] || exit 2
    elif [[ $FC_SCENE == horizon ]]; then
        [[ $FC_MODE =~ ^(baseline|unculled|far|wide|km)$ ]] || exit 2
    elif [[ $FC_SCENE == stream ]]; then
        [[ $FC_MODE =~ ^(baseline|sliced)$ ]] || exit 2
    elif [[ $FC_SCENE =~ ^(save|play|build|walk|pause|panorama)$ ]]; then
        [[ $FC_MODE == baseline ]] || exit 2
    elif [[ $FC_SCENE == arch ]]; then
        [[ $FC_MODE =~ ^(all|visible|greedy|binary)$ ]] || exit 2
    else
        [[ $FC_MODE =~ ^(baseline|rgb565|i8|i16|indexed|strip|small|reuse|overlap|rgba|clut4|clut8|swizzle|vram|flush)$ ]] || exit 2
    fi
fi
out=$ROOT/build/$language
if [[ $target == standalone ]]; then out=$ROOT/build/standalone; fi
mkdir -p "$out"
if [[ $language == cpp ]]; then
    psp-cmake -G Ninja -S experiments/cpp -B "$out" -DCMAKE_BUILD_TYPE=Release \
        -DPV_RUN="$PV_RUN" -DPV_GIT="$PV_GIT" -DPV_BUILD="$PV_BUILD" \
        -DPV_SECONDS="$PV_SECONDS" -DPV_LINK="$PV_LINK" -DPV_CAPTURE="$PV_CAPTURE" -DPV_BASELINE="$PV_BASELINE"
    cmake --build "$out"
else
    # Panic locations in a PRX should never embed the checkout or SDK location.
    for mapping in "$ROOT=/farcraft" "$(realpath "$LOCAL")=/farcraft/.local"; do
        if [[ -v CARGO_ENCODED_RUSTFLAGS ]]; then
            export CARGO_ENCODED_RUSTFLAGS="${CARGO_ENCODED_RUSTFLAGS:+$CARGO_ENCODED_RUSTFLAGS$'\x1f'}--remap-path-prefix=$mapping"
        else
            export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--remap-path-prefix=$mapping"
        fi
    done
    if [[ $FC_SCENE != hello ]]; then
        cd app
        out=$ROOT/build/farcraft
        if [[ $FC_SCENE == play ]]; then
            out=$ROOT/build/demo-$target
            if [[ $FC_RENDER == splice-quads ]]; then
                out=$ROOT/build/preview-ppsspp
                if [[ $FC_EDIT_MS == auto ]]; then out=$out-auto; fi
                if [[ $FC_MESH_ALLOC == early-words ]]; then out=$out-dense; fi
            fi
            if [[ $FC_LIGHTING =~ ^(${edit_previews})$ ]]; then
                out=$ROOT/build/preview-ppsspp-$FC_LIGHTING
                if [[ $FC_TIMELINE == 1 ]]; then out=$ROOT/build/timing-ppsspp-$FC_LIGHTING; fi
            elif [[ $FC_TIMELINE == 1 ]]; then
                out=$ROOT/build/timing-ppsspp-$FC_RENDER
                if [[ $FC_LIGHTING == deferred ]]; then out=$out-edit-$FC_EDIT_MS; fi
            fi
        fi
        if [[ $FC_ROOM_TRACE == 1 ]]; then
            out=$ROOT/build/trace-ppsspp
            if [[ $FC_ROOM_TRANSFER != classic ]]; then out=$out-$FC_ROOM_TRANSFER; fi
            if [[ $FC_ROOM_REUSE == 1 ]]; then out=$out-reuse; fi
            if [[ $FC_ROOM_ROWS == 1 ]]; then out=$out-rows; fi
            if [[ $FC_ROOM_STRIDE == 1 ]]; then out=$out-stride; fi
        fi
        if [[ $FC_RESTORE_TRIAL != off ]]; then out=$ROOT/build/restore-$FC_RESTORE_TRIAL; fi
        if [[ $FC_SCENE == movie ]]; then out=$ROOT/build/movie; fi
        if [[ $FC_SCENE == save ]]; then out=$ROOT/build/save; fi
        if [[ $FC_POOL != auto ]]; then out=$ROOT/build/pool-$FC_POOL-ppsspp; fi
        if [[ $FC_CLIP != standard && $out == "$ROOT/build/demo-ppsspp" ]]; then
            out=$ROOT/build/clip-$FC_CLIP-ppsspp
        fi
        # Keep the baseline PRX and timing experiments on the original path.
        # FC_CLIP=paired builds the old double submission for comparison.
        if [[ $FC_SCENE == play && $target == ppsspp && $FC_RENDER == stable &&
              $FC_TIMELINE == 0 && $FC_CLIP == standard && $FC_RESTORE_TRIAL == off &&
              $FC_LIGHTING == local && $FC_ROOM_TRACE == 0 ]]; then
            export FC_CLIP=single
        fi
        mkdir -p "$out"
        features=()
        if [[ $FC_RENDER =~ ^(equipment|carts)$ || ( $FC_SCENE == play && $target == ppsspp && $FC_EQUIPMENT == patterned ) ]]; then
            features=(--features farcraft/equipment,farcraft/shade-table)
        elif [[ $FC_RENDER == inlays ]]; then
            features=(--features farcraft/equipment)
        elif [[ $FC_RENDER == colors ]]; then
            features=(--features farcraft/shade-table)
        fi
        # Let the player opt into the effects in the normal PBP. Keep the
        # timing comparisons and HostFS module on their own paths.
        if [[ $out == "$ROOT/build/demo-ppsspp" ]]; then
            features+=(--features play-water)
        fi
        if [[ $target == ppsspp && $FC_SCENE == play && ( $FC_RESTORE_TRIAL =~ ^(spans|early|early-align|early-words|early-five)$ ||
            ( $FC_RESTORE_TRIAL == off && $FC_MESH_ALLOC == spans ) ) ]]; then
            features+=(--features spans)
            case "$FC_RESTORE_TRIAL" in
                early-align) features+=(--features farcraft/span-align) ;;
                early-words) features+=(--features farcraft/span-words) ;;
                early-five) features+=(--features span-five) ;;
            esac
        fi
        if [[ $FC_VIEW =~ $tower_view ]]; then
            features+=(--features tower)
            case "$FC_RENDER" in
                sky-limit) features+=(--features farcraft/lamp-floor) ;;
                sky-copy) features+=(--features farcraft/lamp-prefix) ;;
                sky-bank|sky-batch) features+=(--features tower-bank) ;;
                sky-rims) features+=(--features tower-bank,farcraft/static-rim) ;;
                sky-initial) features+=(--features tower-bank,farcraft/mesh-start) ;;
                sky-fair) features+=(--features farcraft/fair-edits,farcraft/lamp-prefix,farcraft/lamp-roofs) ;;
                sky-shallows) features+=(--features farcraft/lamp-roofs,tower-recall,shallows) ;;
                sky-cycle) features+=(--features tower-recall,farcraft/lamp-roofs) ;;
                sky-merge|sky-slabs|sky-window) features+=(--features farcraft/lamp-prefix,farcraft/lamp-roofs) ;;
            esac
        fi
        if [[ $target == psp || $FC_DEPOT_POLICY == poll ]]; then
            features+=(--features farcraft/poll-depots)
        fi
        if [[ $FC_SCENE == play && $FC_TIMELINE == 1 ]]; then
            features+=(--features play-timing)
            if [[ $FC_LAVA_LIGHT != 0 ]]; then
                variant=light
                if [[ $FC_LAVA_LIGHT != 1 ]]; then variant=$FC_LAVA_LIGHT; fi
                features+=(--features "lava-$variant")
                out=$ROOT/build/timing-ppsspp-lava-$variant
                mkdir -p "$out"
            fi
            if [[ $FC_SHALLOWS != 0 ]]; then
                features+=(--features shallows)
                out=$ROOT/build/timing-ppsspp-shallows-$FC_SHALLOWS
                if [[ $FC_RIPPLES == 1 ]]; then
                    features+=(--features ripples)
                    out=$out-ripples
                fi
                if [[ $FC_WATER_GRADE == 1 ]]; then
                    features+=(--features water-grade)
                    out=$out-grade
                fi
                if [[ $FC_WATER_FALLS == 1 ]]; then
                    features+=(--features water-falls)
                    out=$out-falls
                fi
                if [[ $FC_WATER_RENEW == 1 ]]; then
                    features+=(--features renew-sources)
                    out=$out-renew
                fi
                if [[ $FC_LOCAL_TILES == 1 ]]; then
                    features+=(--features local-tiles)
                    out=$out-tiles
                fi
                mkdir -p "$out"
            fi
            if [[ $FC_SHORE == camp ]]; then
                features+=(--features camp-route)
                out=$out-camp
                mkdir -p "$out"
            elif [[ $FC_SHORE == 1 ]]; then
                features+=(--features shore-route)
                out=$out-shore
                if [[ $FC_SEA_REFILL == 1 ]]; then
                    features+=(--features sea-refill)
                    out=$out-refill
                    if [[ $FC_SEA_PAIL == all ]]; then
                        features+=(--features water-pail)
                        out=$out-water-pail
                    elif [[ $FC_SEA_PAIL == 1 ]]; then
                        features+=(--features sea-pail)
                        out=$out-pail
                    fi
                fi
                mkdir -p "$out"
            fi
            if [[ $FC_WADE == 1 ]]; then
                features+=(--features wade)
                out=$out-wade
                mkdir -p "$out"
            fi
        elif [[ $FC_TIMELINE == 1 ]]; then
            features+=(--features timeline)
        fi
        if [[ $FC_COVERAGE == 1 ]]; then
            features+=(--features movie-coverage)
        fi
        if [[ $FC_RENDER == postwait || $FC_RENDER == postwait30 ]]; then
            features+=(--features postwait)
        elif [[ $FC_RENDER == carry ]]; then
            features+=(--features carry)
        elif [[ $FC_RENDER == aged || $FC_RENDER == aged-ring ]]; then
            features+=(--features "farcraft/$FC_RENDER")
        elif [[ $FC_RENDER =~ ^(${seam_modes})$ ]]; then
            features+=(--features "$FC_RENDER")
        fi
        if [[ $FC_RENDER == words || ( $FC_SCENE == play && $target == ppsspp && $FC_EDIT_SHIFT == words ) ]]; then
            features+=(--features farcraft/edit-words)
        fi
        if [[ $FC_RENDER =~ ^(lamps|lit|lightwork|litmask|retain|stride|strata|late|relight)$ ]]; then
            features+=(--features farcraft/lamp-columns)
        fi
        if [[ $FC_RENDER =~ ^(roofs|lit|lightwork|litmask|retain|stride|strata|late|relight)$ ]]; then
            features+=(--features farcraft/lamp-roofs)
        fi
        if [[ $FC_RENDER =~ ^(reach|lightwork|litmask|retain|stride|strata|late|relight)$ ]]; then
            features+=(--features farcraft/lamp-reach)
        fi
        if [[ $FC_RENDER =~ ^(litmask|retain|stride|strata|late|relight)$ ]]; then
            features+=(--features farcraft/lamp-grid)
        elif [[ $FC_SCENE == play && $target == ppsspp && $FC_LIGHTING != classic ]]; then
            features+=(--features farcraft/lamp-grid,farcraft/lamp-roofs,farcraft/lamp-reach)
            case "$FC_LIGHTING" in
                local)
                    if [[ $FC_EDIT_COPY == prefix && $FC_RENDER == stable && $FC_ROOM_TRACE == 0 &&
                          $FC_RESTORE_TRIAL == off && $FC_POOL == auto ]]; then
                        features+=(--features play-prefix)
                    fi ;;
                cycle) features+=(--features play-cycle) ;;
                fair) features+=(--features play-fair) ;;
                bank|batch) features+=(--features play-bank) ;;
                initial) features+=(--features play-initial) ;;
                deferred) features+=(--features farcraft/lamp-retain,farcraft/lamp-stride) ;;
            esac
        fi
        if [[ $FC_RENDER =~ ^(retain|strata|relight)$ ]]; then
            features+=(--features farcraft/lamp-retain)
        fi
        if [[ $FC_RENDER =~ ^(stride|strata|relight)$ ]]; then
            features+=(--features farcraft/lamp-stride)
        fi
        if [[ $FC_SCENE == play && $FC_RENDER == splice-quads ]]; then
            features+=(--features play-preview)
            if [[ $FC_MESH_ALLOC == early-words ]]; then
                features+=(--features spans,farcraft/span-words)
            fi
        fi
        cargo psp --release --locked "${features[@]}"
        cp target/mipsel-sony-psp/release/farcraft-psp.prx "$out/farcraft-psp.prx"
        if [[ $FC_SCENE == play ]]; then
            if [[ $FC_TIMELINE == 1 ]]; then
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00003 "FarCraft PSP - PPSSPP Timing" "$out/PARAM.SFO"
            elif [[ $FC_LIGHTING == initial ]]; then
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00010 "FarCraft PSP - PPSSPP Initial" "$out/PARAM.SFO"
            elif [[ $FC_LIGHTING == batch ]]; then
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00009 "FarCraft PSP - PPSSPP Batch" "$out/PARAM.SFO"
            elif [[ $FC_LIGHTING == bank ]]; then
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00008 "FarCraft PSP - PPSSPP Bank" "$out/PARAM.SFO"
            elif [[ $FC_LIGHTING == fair ]]; then
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00007 "FarCraft PSP - PPSSPP Fair" "$out/PARAM.SFO"
            elif [[ $FC_LIGHTING == cycle ]]; then
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00006 "FarCraft PSP - PPSSPP Cycle" "$out/PARAM.SFO"
            elif [[ $FC_MESH_ALLOC == early-words ]]; then
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00005 "FarCraft PSP - PPSSPP Dense" "$out/PARAM.SFO"
            elif [[ $FC_EDIT_MS == auto ]]; then
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00004 "FarCraft PSP - PPSSPP Auto" "$out/PARAM.SFO"
            elif [[ $FC_RENDER == splice-quads ]]; then
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00002 "FarCraft PSP - PPSSPP Preview" "$out/PARAM.SFO"
            else
                mksfoex -d MEMSIZE=1 -s DISC_ID=FCRT00001 "FarCraft PSP" "$out/PARAM.SFO"
            fi
            pack-pbp "$out/EBOOT.PBP" "$out/PARAM.SFO" NULL NULL NULL NULL NULL "$out/farcraft-psp.prx" NULL
        else
            cp target/mipsel-sony-psp/release/EBOOT.PBP "$out"
        fi
        echo "$out | $PV_BUILD | $PV_RUN"
        exit
    fi
    cd experiments/rust
    PATH="$CARGO_HOME/bin:$PATH" cargo psp --release --locked
    cp target/mipsel-sony-psp/release/{pvhello.prx,EBOOT.PBP} "$out"
fi
echo "$out | $PV_BUILD | $PV_RUN"
