"""Minimal SSE (Server-Sent Events) parser over an HTTP response stream.

Stdlib only: works on the file-like object returned by
``urllib.request.urlopen`` (supports ``readline()`` and iterates decoded
bytes — http.client transparently de-chunks).
"""

import json
from typing import Any, Dict, Iterator, Optional


class SSEEvent:
    """One parsed SSE event."""

    __slots__ = ("event", "data")

    def __init__(self, event: str, data: str) -> None:
        self.event = event
        self.data = data

    def __repr__(self) -> str:  # pragma: no cover - cosmetic
        return f"SSEEvent(event={self.event!r}, data={self.data[:80]!r})"


def iter_sse(stream) -> Iterator[SSEEvent]:
    """Yield SSE events from a byte/text stream with ``readline()``.

    Handles multi-line ``data:`` fields, comments (``:`` keep-alives) and
    CRLF. ``id:``/``retry:`` fields are ignored.
    """
    event_name = "message"
    data_lines = []

    def dispatch():
        nonlocal event_name, data_lines
        if not data_lines:
            event_name = "message"
            return None
        ev = SSEEvent(event_name, "\n".join(data_lines))
        event_name = "message"
        data_lines = []
        return ev

    while True:
        raw = stream.readline()
        if not raw:
            break
        if isinstance(raw, bytes):
            line = raw.decode("utf-8", errors="replace").rstrip("\r\n")
        else:
            line = raw.rstrip("\r\n")

        if line == "":
            ev = dispatch()
            if ev is not None:
                yield ev
        elif line.startswith(":"):
            continue  # comment / keep-alive
        else:
            field, _, value = line.partition(":")
            if value.startswith(" "):
                value = value[1:]
            if field == "event":
                event_name = value
            elif field == "data":
                data_lines.append(value)
            # id:/retry: ignored

    ev = dispatch()
    if ev is not None:
        yield ev


def parse_json_event(ev: SSEEvent) -> Optional[Dict[str, Any]]:
    """Parse an SSE ``data:`` payload as JSON; None on ``[DONE]``/bad JSON."""
    data = ev.data.strip()
    if not data or data == "[DONE]":
        return None
    try:
        return json.loads(data)
    except json.JSONDecodeError:
        return None
