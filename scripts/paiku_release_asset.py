#!/usr/bin/env python3
"""Pick a Paiku GitHub Release asset by substring + suffix."""

from __future__ import annotations

import argparse
import json
import sys
from typing import Any


def pick_asset(
    release: dict[str, Any], *, want_substr: str, suffix: str
) -> tuple[str, str, str]:
    tag = str(release.get("tag_name") or "")
    want = want_substr.lower()
    suf = suffix.lower()
    for a in release.get("assets") or []:
        name = str(a.get("name") or "")
        url = str(a.get("browser_download_url") or "")
        lower = name.lower()
        if not url or not lower.endswith(suf):
            continue
        if want in lower:
            return tag, name, url
    raise LookupError(
        f"no asset matching want={want_substr!r} suffix={suffix!r} in tag={tag!r}"
    )


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser()
    p.add_argument("release_json")
    p.add_argument("--want", required=True)
    p.add_argument("--suffix", required=True)
    args = p.parse_args(argv)
    with open(args.release_json, encoding="utf-8") as f:
        data = json.load(f)
    try:
        tag, name, url = pick_asset(data, want_substr=args.want, suffix=args.suffix)
    except LookupError as e:
        print(str(e), file=sys.stderr)
        return 2
    print(f"{tag}\t{name}\t{url}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
