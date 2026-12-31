"""Error type for non-2xx Auralyne responses."""

from typing import Any, Optional


class AuralyneAPIError(Exception):
    """Raised for any non-2xx response from the Auralyne API.

    Attributes:
        status: HTTP status code.
        code: Machine-readable error code (``missing_api_key``,
            ``invalid_api_key``, ``insufficient_scope``, ``engine_busy``,
            ``not_found``, ``bad_request``, ``conflict``, ``internal`` ...).
        details: Optional extra payload from the server.
    """

    def __init__(
        self,
        status: int,
        code: str,
        message: str,
        details: Optional[Any] = None,
    ) -> None:
        super().__init__(message)
        self.status = status
        self.code = code
        self.details = details

    def __repr__(self) -> str:  # pragma: no cover - cosmetic
        return f"AuralyneAPIError(status={self.status}, code={self.code!r}, message={str(self)!r})"


def is_engine_busy(exc: BaseException) -> bool:
    """True when the inference engine was busy (HTTP 503 ``engine_busy``).

    The GUI holds the engine mutex for whole agentic turns, so API calls
    made during a GUI generation can receive this after a bounded wait —
    retry shortly.
    """
    return isinstance(exc, AuralyneAPIError) and exc.code == "engine_busy"
