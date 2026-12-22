"""Thread-safe ring buffer of timestamped frames with async waiting."""

from __future__ import annotations

import asyncio
import threading
from collections import deque

from ..types import Frame


# How long _settle waits for a frame's metadata (and its `captured`) after the JPEG.
META_GRACE_S = 0.05


class FrameRing:
    def __init__(self, size: int = 8):
        self._frames: deque[Frame] = deque(maxlen=size)
        self._lock = threading.Lock()
        self._waiters: set[tuple[asyncio.AbstractEventLoop, asyncio.Event]] = set()
        self._seq = 0
        self.last_changed_t: float | None = None
        # Counts frames marked changed. Unlike last_changed_t it never ties
        # with a clock reading taken just before (coarse clocks on Windows).
        self.changes = 0

    def push(self, frame: Frame, *, seq: int | None = None) -> Frame:
        with self._lock:
            self._seq = self._seq + 1 if seq is None else seq
            frame.seq = self._seq
            self._frames.append(frame)
            if frame.changed:
                self.last_changed_t = frame.t
                self.changes += 1
            waiters = self._take_waiters()
        self._wake(waiters)
        return frame

    def notify(self) -> None:
        """Wake readers after a kept frame changed in place (its metadata arrived
        after the pixels): a predicate may match it now without a new push."""
        with self._lock:
            waiters = self._take_waiters()
        self._wake(waiters)

    def _take_waiters(self) -> set[tuple[asyncio.AbstractEventLoop, asyncio.Event]]:
        # Under the lock. Coalesce a burst until each reader has rescanned the ring.
        waiters, self._waiters = self._waiters, set()
        return waiters

    @staticmethod
    def _wake(waiters: set[tuple[asyncio.AbstractEventLoop, asyncio.Event]]) -> None:
        # Capture can run on a worker thread. Wake each reader on its own loop.
        for loop, ready in waiters:
            try:
                loop.call_soon_threadsafe(ready.set)
            except RuntimeError:
                if not loop.is_closed():
                    raise

    def latest(self, n: int = 1) -> list[Frame]:
        with self._lock:
            return list(self._frames)[-n:] if n > 0 else []

    def newest(self) -> Frame | None:
        with self._lock:
            return self._frames[-1] if self._frames else None

    @property
    def seq(self) -> int:
        return self._seq

    def changed_after(self, t: float) -> Frame | None:
        """First kept frame marked changed with capture time > t."""
        with self._lock:
            for f in self._frames:
                if f.changed and f.t > t:
                    return f
        return None

    async def wait_for(self, predicate, timeout: float, poll: float | None = None) -> Frame | None:
        """Wait for a matching frame. Pass poll for predicates that can change without a push."""
        loop = asyncio.get_running_loop()
        deadline = loop.time() + timeout
        while True:
            with self._lock:
                for f in self._frames:
                    if predicate(f):
                        return f
                remaining = deadline - loop.time()
                if remaining <= 0:
                    return None
                if poll is None:
                    # Register under the scan lock so a frame cannot arrive in the gap.
                    ready = asyncio.Event()
                    self._waiters.add((loop, ready))
            if poll is not None:
                await asyncio.sleep(min(poll, remaining))
                continue
            try:
                async with asyncio.timeout_at(deadline):
                    await ready.wait()
            except TimeoutError:
                # A push may have won the lock just before the timeout callback.
                # Scan once more against the same deadline.
                continue
            finally:
                with self._lock:
                    self._waiters.discard((loop, ready))

    async def wait_first(self, timeout: float = 5.0) -> Frame | None:
        return await self.wait_for(lambda f: True, timeout)

    async def wait_change_after(self, t: float, timeout: float, client_t: float | None = None) -> Frame | None:
        """First frame marked changed that shows the screen after an action.

        `t` is session time (for a client, when its acknowledgement arrived).
        With `client_t`, when the client posted the input on its own clock, a
        frame whose meta carries `captured` (when its pixels were captured, same
        clock) is judged by that instead: such a frame can reach the brain
        before the acknowledgement does, and one captured before the input
        never counts, however late it arrives.

        Clients send a frame's JPEG before its `media.frame.meta`. With
        `client_t`, a frame whose meta has not arrived yet is not judged by its
        arrival time at once: it waits up to META_GRACE_S for `captured`, so a
        late frame captured before the input is not taken in that gap. A client
        that sends no metadata at all only costs that wait."""
        loop = asyncio.get_running_loop()
        seen: dict[int, float] = {}
        timers: dict[int, asyncio.TimerHandle] = {}

        def wake(key: int) -> None:
            timers.pop(key, None)
            self.notify()

        def shows(f: Frame) -> bool:
            if not (f.changed and shows_after(f, t, client_t)):
                return False
            if client_t is None or "captured" in f.meta or f.meta.get("meta_received"):
                return True
            now = loop.time()
            end = seen.setdefault(id(f), now) + META_GRACE_S
            if now >= end:
                return True
            # wait_for wakes on a push only: wake it again when the grace ends,
            # or a client that sends no metadata waits out the whole timeout.
            if id(f) not in timers:
                timers[id(f)] = loop.call_at(end, wake, id(f))
            return False

        try:
            return await self.wait_for(shows, timeout)
        finally:
            for h in timers.values():
                h.cancel()


def shows_after(f: Frame, t: float, client_t: float | None) -> bool:
    captured = f.meta.get("captured")
    if client_t is not None and isinstance(captured, (int, float)) and not isinstance(captured, bool):
        return captured > client_t
    return f.t > t
