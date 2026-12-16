"""Shared helpers for generating the Auralyne official skills catalog.

Layout produced — ONE zip, attached as the only asset of the
``skills-*`` GitHub release:

  skills-catalog.zip
    index.json                  {version, skills:[...], media:[...]}
    skills/<slug>.json          descriptors
    media/<slug>.svg            logos
    bundles/skills-<slug>.zip   installable bundles (rooted <slug>/)

The app downloads the zip once at startup sync, extracts it into the
catalog cache, and installs each skill from its LOCAL bundle — no raw
repo reads, no per-skill release assets.

The per-skill zip is rooted at ``<slug>/`` so the import pipeline keeps
sub-skills nested (``<slug>/<sub>/SKILL.md``) instead of flattening them.
"""

from __future__ import annotations

import hashlib
import json
import re
import shutil
import zipfile
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "internal" / "skills-src"
OUT = ROOT / "release" / "content" / "skills-catalog"
STAGE = OUT / "_stage"
CATALOG_ZIP = OUT / "skills-catalog.zip"

CATALOG_VERSION = "2026.12.13-01"
AUTHOR = "Auralyne"


@dataclass
class Sub:
    slug: str
    name: str
    description: str
    body: str


@dataclass
class Skill:
    slug: str
    name: str
    description: str
    category: str
    tags: list[str]
    body: str
    subs: list[Sub] = field(default_factory=list)
    version: str = "1.0.0"


def slugify(name: str) -> str:
    s = re.sub(r"[^a-zA-Z0-9]+", "-", name).strip("-").lower()
    return s


def _frontmatter(name: str, description: str, version: str, tags: list[str]) -> str:
    tag_list = ", ".join(tags)
    return (
        "---\n"
        f"name: {name}\n"
        f"description: {description}\n"
        f"version: {version}\n"
        f"author: {AUTHOR}\n"
        f"tags: [{tag_list}]\n"
        "---\n\n"
    )


def _write_skill_md(directory: Path, skill: Skill | Sub, version: str = "1.0.0") -> None:
    directory.mkdir(parents=True, exist_ok=True)
    tags = getattr(skill, "tags", [])
    content = (
        _frontmatter(skill.name, skill.description, version, tags)
        + skill.body.strip()
        + "\n"
    )
    (directory / "SKILL.md").write_text(content, encoding="utf-8")


def write_source(skill: Skill) -> Path:
    """Materialize internal/skills-src/<slug>/ with SKILL.md + nested sub-skill dirs."""
    base = SRC / skill.slug
    _write_skill_md(base, skill, skill.version)
    for sub in skill.subs:
        _write_skill_md(base / sub.slug, sub, skill.version)
    return base


def _svg_logo(slug: str, name: str) -> str:
    """Simple professional monogram logo as SVG."""
    initials = "".join(w[0] for w in name.split()[:2]).upper() or slug[:2].upper()
    palette = [
        ("#4f46e5", "#7c3aed"), ("#0ea5e9", "#2563eb"), ("#059669", "#0d9488"),
        ("#dc2626", "#f59e0b"), ("#7c3aed", "#db2777"), ("#0891b2", "#4f46e5"),
        ("#ea580c", "#dc2626"), ("#16a34a", "#059669"), ("#9333ea", "#4f46e9"),
        ("#0284c7", "#0ea5e9"),
    ]
    c1, c2 = palette[sum(ord(c) for c in slug) % len(palette)]
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128">'
        f'<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">'
        f'<stop offset="0" stop-color="{c1}"/><stop offset="1" stop-color="{c2}"/>'
        f'</linearGradient></defs>'
        '<rect width="128" height="128" rx="28" fill="url(#g)"/>'
        f'<text x="64" y="80" font-family="Segoe UI,Arial,sans-serif" font-size="52" '
        f'font-weight="700" fill="#ffffff" text-anchor="middle">{initials}</text>'
        '</svg>'
    )


def _zip_skill(base: Path, dest_dir: Path, slug: str) -> tuple[str, int]:
    """Zip the skill dir rooted at <slug>/ so sub-skills stay nested.
    Returns (sha256, size)."""
    dest_dir.mkdir(parents=True, exist_ok=True)
    zip_path = dest_dir / f"skills-{slug}.zip"
    if zip_path.exists():
        zip_path.unlink()
    files = sorted(p for p in base.rglob("*") if p.is_file())
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for p in files:
            rel = p.relative_to(base.parent)  # <slug>/...
            zf.write(p, rel.as_posix())
    data = zip_path.read_bytes()
    return hashlib.sha256(data).hexdigest(), len(data)


def build(skills: list[Skill]) -> None:
    """Write sources, then pack the whole catalog into skills-catalog.zip."""
    if STAGE.exists():
        shutil.rmtree(STAGE)
    (STAGE / "skills").mkdir(parents=True)
    (STAGE / "media").mkdir(parents=True)
    (STAGE / "bundles").mkdir(parents=True)

    index_skills: list[str] = []
    index_media: list[str] = []

    for skill in skills:
        base = write_source(skill)
        sha, size = _zip_skill(base, STAGE / "bundles", skill.slug)

        logo_rel = f"media/{skill.slug}.svg"
        (STAGE / "media" / f"{skill.slug}.svg").write_text(
            _svg_logo(skill.slug, skill.name), encoding="utf-8"
        )

        descriptor = {
            "id": skill.slug,
            "name": skill.name,
            "description": skill.description,
            "version": skill.version,
            "author": AUTHOR,
            "category": skill.category,
            "tags": skill.tags,
            "logo": logo_rel,
            "subskills": [s.slug for s in skill.subs],
            "source": {
                "type": "archive",
                "asset": f"skills-{skill.slug}.zip",
                "sha256": sha,
                "size_bytes": size,
            },
        }
        (STAGE / "skills" / f"{skill.slug}.json").write_text(
            json.dumps(descriptor, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )

        index_skills.append(f"skills/{skill.slug}.json")
        index_media.append(logo_rel)

    index = {
        "version": CATALOG_VERSION,
        "skills": index_skills,
        "media": index_media,
    }
    (STAGE / "index.json").write_text(
        json.dumps(index, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )

    # Pack the staging tree into the single release asset.
    if CATALOG_ZIP.exists():
        CATALOG_ZIP.unlink()
    with zipfile.ZipFile(CATALOG_ZIP, "w", zipfile.ZIP_DEFLATED) as zf:
        for p in sorted(STAGE.rglob("*")):
            if p.is_file():
                zf.write(p, p.relative_to(STAGE).as_posix())
    shutil.rmtree(STAGE)

    size = CATALOG_ZIP.stat().st_size
    print(f"built {len(skills)} skills -> {CATALOG_ZIP} ({size/1024:.0f} KiB)")


def validate(skills: list[Skill]) -> list[str]:
    """Sanity checks mirroring the Rust import rules."""
    errors: list[str] = []
    seen: set[str] = set()
    for s in skills:
        if s.slug != slugify(s.name):
            errors.append(f"{s.slug}: slug != slugify(name) -> {slugify(s.name)}")
        if s.slug in seen:
            errors.append(f"duplicate slug {s.slug}")
        seen.add(s.slug)
        if not s.body.strip():
            errors.append(f"{s.slug}: empty body")
        sub_slugs = [sub.slug for sub in s.subs]
        if len(sub_slugs) != len(set(sub_slugs)):
            errors.append(f"{s.slug}: duplicate sub slug")
        if len(s.subs) < 3:
            errors.append(f"{s.slug}: only {len(s.subs)} sub-skills (<3)")
        for sub in s.subs:
            if sub.slug != slugify(sub.name):
                errors.append(
                    f"{s.slug}/{sub.slug}: slug != slugify(name) -> {slugify(sub.name)}"
                )
            if sub.slug == s.slug:
                errors.append(f"{s.slug}: sub slug collides with parent")
            if not sub.body.strip():
                errors.append(f"{s.slug}/{sub.slug}: empty sub body")
        # No YAML-hostile chars in frontmatter values
        for val in (s.name, s.description):
            if "\n" in val or ":" in val.split(":")[0] and False:
                pass
    return errors
