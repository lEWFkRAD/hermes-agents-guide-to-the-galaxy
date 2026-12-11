#!/usr/bin/env python3
"""First-class Hermes tools for reading and evolving the Kindle Live Page."""
from __future__ import annotations

import json
import os
import sys
import threading
import urllib.error
import urllib.request
from collections.abc import Mapping
from pathlib import Path
from typing import Any

from mcp.server.fastmcp import FastMCP


def _watch_gateway_ancestors() -> None:
    """Exit when the Windows gateway process tree disappears."""
    if sys.platform != "win32":
        return
    import ctypes

    def watch(ppid: int) -> None:
        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        ntdll = ctypes.WinDLL("ntdll")
        kernel32.OpenProcess.restype = ctypes.c_void_p
        synchronize = 0x00100000
        query_limited = 0x1000
        handles = []
        parent = kernel32.OpenProcess(synchronize | query_limited, False, ppid)
        if not parent:
            return
        handles.append(parent)

        class ProcessBasicInfo(ctypes.Structure):
            _fields_ = [
                ("Reserved1", ctypes.c_void_p),
                ("PebBaseAddress", ctypes.c_void_p),
                ("Reserved2", ctypes.c_void_p * 2),
                ("UniqueProcessId", ctypes.c_void_p),
                ("InheritedFromUniqueProcessId", ctypes.c_void_p),
            ]

        info = ProcessBasicInfo()
        if ntdll.NtQueryInformationProcess(
            ctypes.c_void_p(parent), 0, ctypes.byref(info), ctypes.sizeof(info), None
        ) == 0 and info.InheritedFromUniqueProcessId:
            grandparent = kernel32.OpenProcess(synchronize, False, int(info.InheritedFromUniqueProcessId))
            if grandparent:
                handles.append(grandparent)

        array = (ctypes.c_void_p * len(handles))(*handles)
        kernel32.WaitForMultipleObjects(len(handles), array, False, 0xFFFFFFFF)
        os._exit(0)

    threading.Thread(target=watch, args=(os.getppid(),), daemon=True).start()


REPO_ROOT = Path(__file__).resolve().parents[2]


def _expand_path(raw: str) -> Path:
    return Path(os.path.expanduser(os.path.expandvars(raw)))


def _resolve_hermes_home(
    environ: Mapping[str, str] | None = None,
    *,
    platform: str | None = None,
    home_dir: Path | None = None,
) -> Path:
    """Resolve the active Hermes home across POSIX and Windows packaged 1.0 installs."""
    if environ is None and platform is None and home_dir is None:
        try:
            from hermes_constants import get_hermes_home

            return Path(get_hermes_home())
        except Exception:
            pass
    env = os.environ if environ is None else environ
    plat = sys.platform if platform is None else platform
    raw_home = str(env.get("HERMES_HOME") or "").strip()
    if raw_home:
        return _expand_path(raw_home)
    suffix = str(env.get("HERMES_DATA_DIR_SUFFIX") or "")
    user_home = Path.home() if home_dir is None else Path(home_dir)
    if plat == "win32":
        local_appdata = str(env.get("LOCALAPPDATA") or "").strip()
        base = Path(local_appdata) if local_appdata else user_home / "AppData" / "Local"
        return base / f"hermes{suffix}"
    return user_home / f".hermes{suffix}"


def _resolve_data_dir(
    environ: Mapping[str, str] | None = None,
    *,
    repo_root: Path | None = None,
    platform: str | None = None,
    home_dir: Path | None = None,
) -> Path:
    """Resolve the Notebook data directory for explicit, profile, or packaged Hermes 1.0 layouts."""
    env = os.environ if environ is None else environ
    root = REPO_ROOT if repo_root is None else Path(repo_root)
    explicit = str(env.get("DIARY_DATA_DIR") or "").strip()
    if explicit:
        return _expand_path(explicit)
    if str(env.get("HERMES_HOME") or "").strip():
        return _resolve_hermes_home(env, platform=platform, home_dir=home_dir) / "notebook" / "data"
    legacy_dir = root / "data"
    if legacy_dir.is_dir():
        return legacy_dir
    profile_data = _resolve_hermes_home(env, platform=platform, home_dir=home_dir) / "notebook" / "data"
    if profile_data.is_dir():
        return profile_data
    return legacy_dir


DATA_DIR = _resolve_data_dir()
SOURCE_FILE = DATA_DIR / "live-page-source.html"
TOKEN_FILE = DATA_DIR / "live-page-write.token"
PORT = int(os.environ.get("DIARY_PORT") or "8791")
BASE_URL = f"http://127.0.0.1:{PORT}"

mcp = FastMCP("live-page")


def _request(path: str, *, method: str = "GET", body: dict[str, Any] | None = None) -> dict[str, Any]:
    headers = {"accept": "application/json"}
    payload = None
    if body is not None:
        payload = json.dumps(body).encode("utf-8")
        headers["content-type"] = "application/json; charset=utf-8"
    if method == "PUT" or path == "/api/live-page/url":
        token = os.environ.get("DIARY_LIVE_WRITE_TOKEN", "").strip()
        if not token:
            token = TOKEN_FILE.read_text(encoding="utf-8").strip()
        headers["x-diary-live-write"] = token
    request = urllib.request.Request(BASE_URL + path, data=payload, headers=headers, method=method)
    try:
        with urllib.request.urlopen(request, timeout=20) as response:
            return json.loads(response.read().decode("utf-8"))
    except urllib.error.HTTPError as error:
        detail = error.read().decode("utf-8", errors="replace")
        try:
            message = json.loads(detail).get("error", detail)
        except json.JSONDecodeError:
            message = detail
        raise RuntimeError(f"Live Page returned HTTP {error.code}: {message}") from error


def _publish(
    html: str,
    *,
    source: str = "",
    session_id: str = "",
    session_title: str = "",
    preserve_origin: bool = False,
) -> dict[str, Any]:
    if not isinstance(html, str) or not html.strip():
        raise ValueError("html must be a non-empty string")
    DATA_DIR.mkdir(parents=True, exist_ok=True)
    temp = SOURCE_FILE.with_suffix(".html.tmp")
    temp.write_text(html, encoding="utf-8")
    body: dict[str, Any] = {"html": html}
    src = (source or os.environ.get("LIVE_PAGE_SOURCE") or "").strip()
    sid = (session_id or os.environ.get("HERMES_SESSION_ID") or os.environ.get("LIVE_PAGE_SESSION_ID") or "").strip()
    stitle = (session_title or os.environ.get("LIVE_PAGE_SESSION_TITLE") or "").strip()
    if src or sid:
        origin: dict[str, str] = {}
        if src:
            origin["source"] = src
        if sid:
            origin["sessionId"] = sid
        if stitle:
            origin["sessionTitle"] = stitle
        body["origin"] = origin
    elif preserve_origin:
        body["preserveOrigin"] = True
    try:
        result = _request("/api/live-page", method="PUT", body=body)
        os.replace(temp, SOURCE_FILE)
    finally:
        if temp.exists():
            temp.unlink(missing_ok=True)
    page = result["page"]
    return {
        "ok": True,
        "title": page["title"],
        "revision": page["revision"],
        "updated_at": page["updatedAt"],
        "origin": page.get("origin"),
        "message": "The living HTML page was published and will appear on the Kindle automatically.",
    }


@mcp.tool()
def live_page_read() -> dict[str, Any]:
    """Read the current editable Live Page HTML before evolving it."""
    metadata = _request("/api/live-page")
    html = SOURCE_FILE.read_text(encoding="utf-8") if SOURCE_FILE.exists() else ""
    return {"page": metadata.get("page", {}), "html": html}


@mcp.tool()
def live_page_publish(
    html: str,
    source: str = "",
    session_id: str = "",
    session_title: str = "",
) -> dict[str, Any]:
    """Publish a complete self-contained HTML/CSS document to the Kindle Live Page.

    Use this when creating the page or substantially changing its structure. Scripts,
    forms, embedded frames, event handlers, and external network URLs are stripped by
    the server. The editable source is retained so later turns can evolve the same page.
    Optional `source` (e.g. 'hermes', 'modesty'), `session_id`, and `session_title`
    tag the page so Kindle send-backs route straight back to this chat session.
    """
    return _publish(html, source=source, session_id=session_id, session_title=session_title)


@mcp.tool()
def live_page_patch(
    find: str,
    replace: str,
    count: int = 1,
    source: str = "",
    session_id: str = "",
    session_title: str = "",
) -> dict[str, Any]:
    """Evolve the existing Live Page by replacing exact source text and republishing.

    Read the source first. Use a specific `find` string. With the default count of 1,
    the string must occur exactly once so an ambiguous edit cannot damage the page.
    Preserves the existing page origin unless a new `source`/`session_id` is provided.
    """
    if not SOURCE_FILE.exists():
        raise FileNotFoundError("No editable Live Page source exists; use live_page_publish first")
    if not isinstance(find, str) or not find:
        raise ValueError("find must be a non-empty string")
    if not isinstance(replace, str):
        raise ValueError("replace must be a string")
    if not isinstance(count, int) or count < 1 or count > 50:
        raise ValueError("count must be between 1 and 50")
    html = SOURCE_FILE.read_text(encoding="utf-8")
    occurrences = html.count(find)
    if occurrences < count:
        raise ValueError(f"find text occurs {occurrences} times, fewer than requested count {count}")
    if count == 1 and occurrences != 1:
        raise ValueError(f"find text occurs {occurrences} times; make it more specific")
    return _publish(
        html.replace(find, replace, count),
        source=source,
        session_id=session_id,
        session_title=session_title,
        preserve_origin=True,
    )


@mcp.tool()
def live_page_publish_url(
    url: str,
    title: str = "",
    mode: str = "snapshot",
    source: str = "",
    session_id: str = "",
    session_title: str = "",
) -> dict[str, Any]:
    """Capture a live web page URL (http/https) and publish it to the Kindle Live Page.

    Use mode='snapshot' (default) for a full rendered e-ink screenshot of the webpage,
    or mode='reader' for clean article typography. Optional origin fields tag the page
    so Kindle stylus markups route straight back to this chat session.
    """
    clean_url = (url or "").strip()
    if not clean_url:
        raise ValueError("url must be a non-empty http/https URL")
    body: dict[str, Any] = {"url": clean_url, "title": title, "mode": mode or "snapshot"}
    src = (source or os.environ.get("LIVE_PAGE_SOURCE") or "").strip()
    sid = (session_id or os.environ.get("HERMES_SESSION_ID") or os.environ.get("LIVE_PAGE_SESSION_ID") or "").strip()
    stitle = (session_title or os.environ.get("LIVE_PAGE_SESSION_TITLE") or "").strip()
    if src or sid:
        origin: dict[str, str] = {}
        if src:
            origin["source"] = src
        if sid:
            origin["sessionId"] = sid
        if stitle:
            origin["sessionTitle"] = stitle
        body["origin"] = origin
    result = _request("/api/live-page/url", method="POST", body=body)
    page = result.get("page", {})
    return {
        "ok": True,
        "title": page.get("title"),
        "revision": page.get("revision"),
        "url": page.get("sourceUrl") or clean_url,
        "mode": result.get("mode"),
        "origin": page.get("origin"),
        "message": "The web page was captured and published to the Kindle Live Page.",
    }


@mcp.tool()
def live_page_status() -> dict[str, Any]:
    """Return the current Live Page title, revision, and update time without its HTML."""
    return _request("/api/live-page").get("page", {})


@mcp.tool()
def art_studio_publish(file_path: str, title: str = "", prompt: str = "") -> dict[str, Any]:
    """Publish a generated or edited local image file to the Kindle Scribe Art Studio canvas."""
    if not isinstance(file_path, str) or not file_path.strip():
        raise ValueError("file_path must be a non-empty string")
    result = _request(
        "/api/art/current",
        method="PUT",
        body={"filePath": file_path.strip(), "title": title, "prompt": prompt},
    )
    artwork = result.get("artwork", {})
    return {
        "ok": True,
        "artwork": artwork,
        "message": "The artwork was published to the Kindle Scribe Art Studio canvas.",
    }


if __name__ == "__main__":
    _watch_gateway_ancestors()
    mcp.run(transport="stdio")
