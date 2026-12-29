"""HW-10. Byte accounting, not a target memory map or a grant to load a PRX."""
from monitor import MIB, OBSERVED, RESERVE

KIB = 1024
SLOT = 64 + 256 + 64 + 65536 + 64 + 64
STANDARD = 4
ME_STACK = 64 * KIB
GE = (2 * 131072 + 8192) * 4
VRAM = 512 * 272 * (4 * 2 + 2)
# Historical image sizes from the isolated PPSSPP ONLY ME-41 replay PT_LOAD.
# The CPU image already includes the list statics. Use only its residual as
# an order of magnitude check for a future, independently built game image.
REFERENCE_CPU = 1_766_036
REFERENCE_ME = 1_833_140
DISTANCES = (512, 1024, 2048)
PHASES = ("startup", "normal", "peak", "exit")


def patches(metres):
    radius = metres // 64 + 1
    return (2 * radius + 1) ** 2


def far_geometry(metres):
    step = 16 if metres >= 1024 else 8
    return patches(metres) * (64 // step) ** 2 * 4 * 8


def game(metres, phase):
    if metres not in DISTANCES or phase not in PHASES:
        raise ValueError("unknown scenario")
    exit_phase = phase == "exit"
    heavy = phase in ("startup", "peak")
    # Exit means allocator-owned world state released AFTER stop and GE fence,
    # before final image unload. On uncertainty retain the full peak instead.
    return dict(
        game_image=MIB,
        cpu_stack=512 * KIB,
        game_heap=0 if exit_phase else (3 if heavy else 2) * MIB,
        load_or_save={"startup": 2 * MIB, "peak": 4 * MIB}.get(phase, 0),
        me_code=128 * KIB,
        me_stack=ME_STACK,
        shared=SLOT * STANDARD,
        near_mesh=0 if exit_phase else (8 if heavy else 4) * MIB,
        terrain=0 if exit_phase else (
            169 * KIB + 1024 * 8 + 512 * KIB + 16 * patches(metres)),
        far_vertices=0 if exit_phase else far_geometry(metres),
        # Clip buffer, skirts, seam segments and order/strip scratch.
        seams=0 if exit_phase else 12288 * 24 + 8192 * 8 + 256 * KIB,
        ge_lists=GE,
        queue=16 * KIB,
        cpu_fallback=0 if exit_phase else 24576 * 4 * 8 + 256 * KIB,
        isolation=256 * KIB,
    )


def probe(kind):
    # T01_ONE is a smaller design alternative, not the standard built profile.
    slots = {"HW-T00": 0, "T01_ONE": 1, "T01_STANDARD": STANDARD}[kind]
    return dict(
        game_image=128 * KIB, cpu_stack=64 * KIB, game_heap=0, load_or_save=128 * KIB,
        me_code=32 * KIB if slots else 0, me_stack=ME_STACK if slots else 0,
        shared=slots * SLOT, near_mesh=0, terrain=0, far_vertices=0, seams=0,
        ge_lists=0, queue=4 * KIB if slots else 0, cpu_fallback=0, isolation=64 * KIB,
    )


def row(profile, mib, metres, phase, items, vram):
    available = OBSERVED[mib]
    total = sum(items.values())
    # Track a policy reserve separate from actual line items. A headroom
    # shortfall is not a prediction that an allocator would necessarily fail.
    reserve = RESERVE
    return dict(profile=profile, partition_mib=mib, distance_m=metres, phase=phase,
                resident_p2=mib * MIB - available, observed_free=available,
                **items, planned_p2=total, free_after=available - total, reserve=reserve,
                margin=available - total - reserve, separate_vram=vram)


def budgets():
    for mib in OBSERVED:
        for distance in DISTANCES:
            for phase in PHASES:
                yield row("game", mib, distance, phase, game(distance, phase), VRAM)
    for kind in ("HW-T00", "T01_ONE", "T01_STANDARD"):
        yield row(kind, 24, 0, "peak", probe(kind), 0)


def required(stage):
    if stage == "HW-T10":
        sizes = game(512, "peak")
    elif stage == "HW-T00":
        sizes = probe(stage)
    else:
        sizes = probe("T01_STANDARD")
    return sum(sizes.values())
