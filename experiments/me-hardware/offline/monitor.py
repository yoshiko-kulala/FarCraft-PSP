"""HW-12. Immutable, synthetic observations only. No transport or file API."""
from dataclasses import dataclass, replace
from typing import Protocol

MIB = 1 << 20
RESERVE = 2 * MIB
STAGES = tuple(f"HW-T{i:02d}" for i in range(11))
OBSERVED = {24: 25_149_440, 51: 53_456_640, 55: 57_650_944}
PHASES = ("pre1", "pre2", "pre3", "running", "returned", "post1", "post2", "post3")
MAX_REPLY_MS = 250  # fixture threshold, not a hardware timeout recommendation


@dataclass(frozen=True)
class Power:
    external: bool
    percent: int | None
    celsius: int | None
    hot: bool = False

    def check(self, changes: list[int]) -> str:
        if self.external is not True:
            return "power_external"
        if type(self.percent) is not int or not 10 < self.percent <= 100:
            return "power_charge"
        if not changes or changes[-1] != self.percent:
            changes.append(self.percent)
        if len(changes) >= 3 and changes[-3] > changes[-2] > changes[-1]:
            return "power_dropping"
        if self.hot is not False or type(self.celsius) is not int or not 0 <= self.celsius < 45:
            return "temperature"
        return ""


@dataclass(frozen=True)
class Memory:
    partition_mib: int
    free: int
    largest: int

    def valid(self) -> bool:
        return (all(type(n) is int for n in (self.partition_mib, self.free, self.largest))
                and self.partition_mib in OBSERVED
                and 0 < self.largest <= self.free <= self.partition_mib * MIB)

    def compare(self, before: "Memory") -> str:
        if not self.valid():
            return "bad_memory"
        if self.partition_mib != before.partition_mib:
            return "partition_changed"
        if self.free != before.free:
            return "free_changed"
        if self.largest != before.largest:
            return "fragmented"
        return ""


@dataclass(frozen=True)
class Event:
    stage: str
    sequence: int
    token: int
    module: str
    me: str
    memory: Memory
    power: Power
    resident_match: bool
    clean_history: bool | None
    exclusive: bool
    reply_ms: int
    link_ok: bool
    fault: bool
    ge_released: bool
    outstanding: int
    start_returned: bool
    final_reference_gone: bool
    callbacks_quiet: bool
    system_restored: bool


@dataclass(frozen=True)
class Receipt:
    stage: str
    token: int
    cpu_equal: bool
    guard_ok: bool
    generation_ok: bool
    stop_ack: bool
    exit_ok: bool


class ObservationSource(Protocol):
    def take(self) -> Event | None: ...


class ReceiptSource(Protocol):
    def take(self) -> Receipt | None: ...


class FakePSPLink:
    """One-way in-memory event tape. Cannot issue commands."""

    def __init__(self, tape: tuple[Event | None, ...]):
        self.tape = tape
        self.reads = 0

    def take(self) -> Event | None:
        self.reads += 1
        return self.tape[self.reads - 1] if self.reads <= len(self.tape) else None


class FakeHostFS:
    """In-memory result, never a path. Missing or duplicate results fail closed."""

    def __init__(self, records: tuple[Receipt, ...]):
        self.records = records
        self.reads = 0

    def take(self) -> Receipt | None:
        self.reads += 1
        return self.records[0] if self.reads == 1 and len(self.records) == 1 else None


@dataclass(frozen=True)
class Decision:
    phase: str
    reason: str
    review_candidate: str | None = None
    # A review suggestion is not permission. There is no transition action.
    deployment: bool = False
    advance: bool = False


class Trial:
    """One immutable plan. Even a second call only returns the prior decision."""

    def __init__(self, stage: str, token: int, need: int,
                 observations: ObservationSource, results: ReceiptSource):
        self.stage, self.token, self.need = stage, token, need
        self.observations, self.results = observations, results
        self.terminal: Decision | None = None

    def evaluate(self) -> Decision:
        if self.terminal is None:
            # A source that raises or fails mid-read must not be retried.
            self.terminal = Decision("interrupted", "monitor_error")
            try:
                self.terminal = self._evaluate()
            except Exception:
                return self.terminal
        return self.terminal

    def _evaluate(self) -> Decision:
        if (self.stage not in STAGES or type(self.token) is not int or self.token <= 0
                or type(self.need) is not int or self.need <= 0):
            return Decision("plan", "bad_plan")
        before = None
        changes: list[int] = []
        for n, phase in enumerate(PHASES):
            try:
                e = self.observations.take()
            except Exception:
                return Decision(phase, "source_error")
            if e is None:
                return Decision(phase, "disconnected")
            if (type(e) is not Event or e.link_ok is not True
                    or type(e.reply_ms) is not int or not 0 <= e.reply_ms <= MAX_REPLY_MS):
                return Decision(phase, "link_reply")
            if (type(e.sequence) is not int or e.sequence != n or e.stage != self.stage
                    or type(e.token) is not int or e.token != self.token):
                return Decision(phase, "wrong_event")
            if e.fault is not False:
                return Decision(phase, "exception")
            if type(e.power) is not Power or type(e.memory) is not Memory:
                return Decision(phase, "bad_telemetry")
            if problem := e.power.check(changes):
                return Decision(phase, problem)
            if not e.memory.valid():
                return Decision(phase, "bad_memory")
            if before is None:
                before = e.memory
                if before.largest < self.need or before.free < self.need + RESERVE:
                    return Decision(phase, "no_space")
            if e.memory.partition_mib != before.partition_mib:
                return Decision(phase, "partition_changed")
            if e.clean_history is not True or e.exclusive is not True:
                return Decision(phase, "conflict")
            if e.resident_match is not True:
                return Decision(phase, "resident_changed")
            expected_module = {"running": "active", "returned": "exiting"}.get(phase, "absent")
            if e.module != expected_module:
                return Decision(phase, "unexpected_module")
            expected_me = "off"
            if self.stage != STAGES[0] and n >= 3:
                expected_me = "running" if phase == "running" else "stopped"
            if e.me != expected_me:
                return Decision(phase, "me_state")
            if type(e.outstanding) is not int or not 0 <= e.outstanding <= 4:
                return Decision(phase, "bad_queue")
            if type(e.ge_released) is not bool:
                return Decision(phase, "owner_not_released")
            if phase != "running" or self.stage == STAGES[0]:
                if e.ge_released is not True or e.outstanding != 0:
                    return Decision(phase, "owner_not_released")
            if n >= 4:
                if e.start_returned is not True:
                    return Decision(phase, "module_start_pending")
                if e.final_reference_gone is not True or e.callbacks_quiet is not True:
                    return Decision(phase, "reference_unconfirmed")
                if e.system_restored is not True:
                    return Decision(phase, "system_unconfirmed")
            if phase in ("running", "returned"):
                if e.memory.free > before.free or before.free - e.memory.free > self.need:
                    return Decision(phase, "memory_budget")
            elif problem := e.memory.compare(before):
                return Decision(phase, problem)
            if phase == "returned":
                try:
                    r = self.results.take()
                except Exception:
                    return Decision(phase, "result_error")
                if (type(r) is not Receipt or r.stage != self.stage
                        or type(r.token) is not int or r.token != self.token):
                    return Decision(phase, "receipt_identity")
                if r.stop_ack is not True or r.exit_ok is not True:
                    return Decision(phase, "unconfirmed_exit")
                if r.cpu_equal is not True or r.guard_ok is not True or r.generation_ok is not True:
                    return Decision(phase, "invalid_result")
        i = STAGES.index(self.stage) + 1
        return Decision("end", "review_only", STAGES[i] if i < len(STAGES) else None)


@dataclass(frozen=True)
class Fixture:
    name: str
    stage: str
    token: int
    events: tuple[Event | None, ...]
    receipts: tuple[Receipt, ...]
    expect: str = "review_only"

    def trial(self, need: int) -> Trial:
        return Trial(self.stage, self.token, need, FakePSPLink(self.events), FakeHostFS(self.receipts))


def clean(stage: str, mib: int = 24) -> Fixture:
    # A deterministic identifier for one simulation only, never a device ID.
    token = 100 * (STAGES.index(stage) + 1) + mib
    events = []
    for i, phase in enumerate(PHASES):
        active = phase in ("running", "returned")
        free = OBSERVED[mib] - (64 * 1024 if active else 0)
        me = "off"
        if stage != "HW-T00" and i >= 3:
            me = "running" if phase == "running" else "stopped"
        module = "active" if phase == "running" else ("exiting" if active else "absent")
        events.append(Event(stage, i, token, module, me, Memory(mib, free, free),
                            Power(True, 80, 31), resident_match=True, clean_history=True,
                            exclusive=True, reply_ms=4, link_ok=True, fault=False,
                            ge_released=True, outstanding=0, start_returned=True,
                            final_reference_gone=phase != "running",
                            callbacks_quiet=phase != "running", system_restored=phase != "running"))
    receipt = Receipt(stage, token, cpu_equal=True, guard_ok=True, generation_ok=True,
                      stop_ack=True, exit_ok=True)
    return Fixture(f"nominal_{stage}_{mib}", stage, token, tuple(events), (receipt,))


def failures():
    case = clean("HW-T05")

    def event(name, reason, at=3, **fields):
        events = list(case.events)
        events[at] = replace(events[at], **fields)
        return replace(case, name=name, events=tuple(events), expect=reason)

    def receipt(name, reason, **fields):
        return replace(case, name=name, receipts=(replace(case.receipts[0], **fields),), expect=reason)

    yield event("timeout", "link_reply", reply_ms=MAX_REPLY_MS + 1)
    yield event("negative_latency", "link_reply", reply_ms=-1)
    yield event("bad_reply", "link_reply", link_ok=False)
    yield replace(case, name="disconnect", events=case.events[:4] + (None,) + case.events[5:],
                  expect="disconnected")
    yield event("duplicate", "wrong_event", sequence=2)
    yield event("reorder", "wrong_event", sequence=4)
    yield event("old_event", "wrong_event", token=case.token - 1)
    yield event("wrong_stage", "wrong_event", stage="HW-T04")
    yield event("exception", "exception", fault=True)
    yield event("module_before", "unexpected_module", 0, module="active")
    yield event("module_after", "unexpected_module", 5, module="exiting")
    yield event("unknown_history", "conflict", 0, clean_history=None)
    yield event("prior_capture", "conflict", 0, clean_history=False)
    yield event("other_client", "conflict", 3, exclusive=False)
    yield event("resident", "resident_changed", 6, resident_match=False)
    yield event("me_unconfirmed", "me_state", 4, me="unknown")
    yield event("me_reappears", "me_state", 7, me="running")
    yield event("ge_fence", "owner_not_released", 4, ge_released=False)
    yield event("busy", "owner_not_released", 4, outstanding=1)
    yield event("queue_overflow", "bad_queue", outstanding=5)
    yield event("unplugged", "power_external", 4, power=Power(False, 50, 27))
    yield event("charge_unknown", "power_charge", 0, power=Power(True, None, 27))
    yield event("charge_low", "power_charge", power=Power(True, 10, 27))
    yield event("sensor_missing", "temperature", 0, power=Power(True, 80, None))
    yield event("overtemperature", "temperature", 6, power=Power(True, 80, 45))
    yield event("heat_report", "temperature", power=Power(True, 80, 27, True))
    drops = tuple(replace(e, power=Power(True, n, 27))
                  for e, n in zip(case.events, [80, 79, 79, 78, 80, 80, 80, 80]))
    yield replace(case, name="two_drops", events=drops, expect="power_dropping")
    base = case.events[0].memory
    yield event("bad_memory", "bad_memory", 0, memory=replace(base, free=42))
    yield event("low_memory", "no_space", 0, memory=replace(base, largest=4096))
    yield event("pre_unstable", "free_changed", 2, memory=Memory(24, 10_000_000, 10_000_000))
    yield event("partition", "partition_changed", 6, memory=replace(base, partition_mib=51))
    yield event("overbudget", "memory_budget", memory=Memory(24, 1024, 1024))
    yield event("leak", "free_changed", 7, memory=Memory(24, base.free - 64, base.largest - 64))
    yield event("fragmentation", "fragmented", 5, memory=replace(base, largest=base.largest - 64))
    yield replace(case, name="no_receipt", receipts=(), expect="receipt_identity")
    yield replace(case, name="duplicate_receipt", receipts=case.receipts * 2, expect="receipt_identity")
    yield receipt("old_receipt", "receipt_identity", token=case.token - 1)
    yield receipt("missing_ack", "unconfirmed_exit", stop_ack=False)
    yield receipt("exit", "unconfirmed_exit", exit_ok=False)
    yield receipt("data", "invalid_result", cpu_equal=False)
    yield receipt("guard", "invalid_result", guard_ok=False)
    yield receipt("stale", "invalid_result", generation_ok=False)
