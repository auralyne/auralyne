"""Live model catalogs (OpenRouter, Vercel AI Gateway) filtered to models that
can drive Freefall: they take images and call tools.

The catalog request is a plain GET of the public model list: no key, no
cookie, no prompt, no screen. It goes to the same host as the provider
(`config.base_url(vendor) + "/models"`), with a client of its own so no
default header of the model clients can ride along. The result is cached in
the profile folder (`data_dir/catalog/<vendor>.json`) with its fetch date for
24 hours; when the network fails, the cache is used whatever its age and its
date is shown.

`tested_models.json` (committed next to this file) lists the models that
passed the Freefall benchmark; they are marked "tested with
Freefall".
"""

from __future__ import annotations

import json
import os
import tempfile
import time
from dataclasses import asdict, dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable

import httpx

from .config import Config

CATALOG_VENDORS = ("openrouter", "vercel")
TTL_S = 24 * 3600
TIMEOUT = httpx.Timeout(15.0)
USER_AGENT = "freefall-catalog/1"
TESTED_FILE = Path(__file__).with_name("tested_models.json")
MAX_BYTES = 16 * 1024 * 1024  # a model list, not a download


class CatalogError(RuntimeError):
    pass


@dataclass
class Model:
    id: str
    name: str
    vision: bool
    tools: bool
    context: int = 0
    tested: bool = False

    def drives_freefall(self) -> bool:
        return self.vision and self.tools


@dataclass
class Catalog:
    vendor: str
    models: list[Model]
    fetched_at: float  # epoch seconds
    source: str  # network, cache or stale cache, plus any fetch or write failure

    @property
    def date(self) -> str:
        return datetime.fromtimestamp(self.fetched_at, timezone.utc).strftime("%Y-%m-%d %H:%M UTC")

    def filtered(self, *, vision: bool = False, tools: bool = False) -> list[Model]:
        return [m for m in self.models if (m.vision or not vision) and (m.tools or not tools)]


# ------------------------------------------------------------------ parsing
def _openrouter(entry: dict[str, Any]) -> Model | None:
    arch = entry.get("architecture") or {}
    inputs = arch.get("input_modalities") or []
    outputs = arch.get("output_modalities") or ["text"]
    if "text" not in outputs:
        return None
    params = entry.get("supported_parameters") or []
    return Model(
        id=str(entry["id"]),
        name=str(entry.get("name") or entry["id"]),
        vision="image" in inputs,
        tools="tools" in params,
        context=int(entry.get("context_length") or 0),
    )


def _vercel(entry: dict[str, Any]) -> Model | None:
    if entry.get("type", "language") != "language":
        return None
    tags = entry.get("tags") or []
    mods = entry.get("modalities") or {}
    if "text" not in (mods.get("output") or ["text"]):
        return None
    return Model(
        id=str(entry["id"]),
        name=str(entry.get("name") or entry["id"]),
        vision="vision" in tags or "image" in (mods.get("input") or []),
        tools="tool-use" in tags or "tools" in (entry.get("supported_parameters") or []),
        context=int(entry.get("context_window") or 0),
    )


PARSERS: dict[str, Callable[[dict[str, Any]], Model | None]] = {"openrouter": _openrouter, "vercel": _vercel}


def parse(vendor: str, body: Any) -> list[Model]:
    data = body.get("data") if isinstance(body, dict) else None
    if not isinstance(data, list):
        raise CatalogError(f"{vendor} catalog: no model list in the answer")
    out = []
    for entry in data:
        if not isinstance(entry, dict) or not entry.get("id"):
            continue
        try:
            model = PARSERS[vendor](entry)
        except (TypeError, ValueError):
            continue
        if model:
            out.append(model)
    return sorted(out, key=lambda m: m.id)


# ------------------------------------------------------------------- tested
def tested_ids(vendor: str, path: Path | None = None) -> set[str]:
    try:
        data = json.loads((path or TESTED_FILE).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return set()
    models = data.get("models") if isinstance(data, dict) else None
    ids = models.get(vendor) if isinstance(models, dict) else None
    return {i for i in ids if isinstance(i, str)} if isinstance(ids, list) else set()


# -------------------------------------------------------------------- fetch
def catalog_url(vendor: str, cfg: Config) -> str:
    if vendor not in CATALOG_VENDORS:
        raise CatalogError(f"no public catalog for {vendor!r}; pick one of: {', '.join(CATALOG_VENDORS)}")
    return f"{cfg.base_url(vendor)}/models"


def fetch(url: str, transport: httpx.BaseTransport | None = None) -> Any:
    """GET the public model list. Only user-agent and accept headers are sent:
    no key, no cookie (a fresh client with no cookie jar shared with anything)."""
    # trust_env=False: no ~/.netrc credentials and no proxy auth from the environment.
    with httpx.Client(
        timeout=TIMEOUT,
        transport=transport,
        follow_redirects=False,
        trust_env=False,
        headers={"user-agent": USER_AGENT, "accept": "application/json"},
    ) as c:
        resp = c.get(url)
        if resp.status_code >= 400:
            raise CatalogError(f"HTTP {resp.status_code} from {httpx.URL(url).host}")
        if len(resp.content) > MAX_BYTES:
            raise CatalogError(f"catalog from {httpx.URL(url).host} is larger than {MAX_BYTES // 2**20} MB")
        try:
            return resp.json()
        except ValueError:
            raise CatalogError(f"catalog from {httpx.URL(url).host} is not JSON") from None


def cache_path(cfg: Config, vendor: str) -> Path:
    return Path(cfg.data_dir).expanduser() / "catalog" / f"{vendor}.json"


def _valid_cached_model(row: Any) -> bool:
    # A string such as "false" would pass the capability filters by truthiness.
    return (
        isinstance(row, dict)
        and isinstance(row.get("id"), str)
        and bool(row["id"].strip())
        and isinstance(row.get("name"), str)
        and isinstance(row.get("vision"), bool)
        and isinstance(row.get("tools"), bool)
        and type(row.get("context")) is int
        and row["context"] >= 0
    )


def _read_cache(path: Path) -> tuple[float, list[Model]] | None:
    try:
        data = json.loads(path.read_text())
        if not isinstance(data["models"], list) or not all(_valid_cached_model(row) for row in data["models"]):
            return None
        models = [Model(**{k: m[k] for k in ("id", "name", "vision", "tools", "context")}) for m in data["models"]]
        return float(data["fetched_at"]), models
    except (OSError, ValueError, KeyError, TypeError):
        return None


def _replace_cache(src: str, path: Path) -> None:
    # On Windows another refresh can briefly hold the destination open.
    # Retry only the rename, never the download.
    for delay in (0.001, 0.004, 0.016, 0.032):
        try:
            os.replace(src, path)
            return
        except PermissionError as exc:
            if getattr(exc, "winerror", None) not in (5, 32):
                raise
            time.sleep(delay)
    os.replace(src, path)


def _write_cache(path: Path, fetched_at: float, models: list[Model]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    rows = [{k: v for k, v in asdict(m).items() if k != "tested"} for m in models]
    # Concurrent refreshes need separate files. Close before replacing on Windows.
    tmp = tempfile.NamedTemporaryFile("w", dir=path.parent, encoding="utf-8", delete=False)
    try:
        with tmp:
            json.dump({"fetched_at": fetched_at, "models": rows}, tmp)
        _replace_cache(tmp.name, path)
    except OSError:
        Path(tmp.name).unlink(missing_ok=True)
        raise


def load(
    vendor: str,
    cfg: Config,
    *,
    refresh: bool = False,
    now: Callable[[], float] = time.time,
    transport: httpx.BaseTransport | None = None,
    tested_path: Path | None = None,
) -> Catalog:
    """The catalog for `vendor`: from the cache when under 24 h old (unless
    `refresh`), else from the network, else the stale cache with its date."""
    url = catalog_url(vendor, cfg)
    path = cache_path(cfg, vendor)
    cached = _read_cache(path)
    t = now()
    if cached and not refresh and 0 <= t - cached[0] < TTL_S:
        cat = Catalog(vendor, cached[1], cached[0], "cache")
    else:
        try:
            models = parse(vendor, fetch(url, transport))
        except (CatalogError, httpx.HTTPError) as exc:
            reason = str(exc) if isinstance(exc, CatalogError) else type(exc).__name__
            if not cached:
                raise CatalogError(
                    f"could not fetch the {vendor} catalog ({reason}) and there is no cached copy"
                ) from None
            cat = Catalog(vendor, cached[1], cached[0], f"stale cache (network failed: {reason})")
        else:
            cat = Catalog(vendor, models, t, "network")
            try:
                _write_cache(path, t, models)
            except OSError:
                cat.source = "network (cache write failed)"
    tested = tested_ids(vendor, tested_path)
    for m in cat.models:
        m.tested = m.id in tested
    return cat


def to_json(cat: Catalog, models: list[Model]) -> dict[str, Any]:
    """Shape the app reads (`freefall models --json`)."""
    return {
        "vendor": cat.vendor,
        "fetched_at": cat.date,
        "source": cat.source,
        "models": [asdict(m) for m in models],
    }
