#!/usr/bin/env python3
"""The library behind Story Adventure: Novel-OS's own MCP server, plus the few tools a story with choices needs.

Run it from the Novel-OS folder with Novel-OS's own Python; lib/novel-os.mjs does that:
    .venv/bin/python story_mcp.py

Novel-OS keeps the author's books too. So every tool that writes takes only books whose id starts with
"adventure-"; all others can be read here and nothing more.

What a scene changed is kept with its number (`log` in a Codex entry, "ch 4: ..." in a plot thread).
That is how rewind_book can take a story back to an earlier choice.
"""
import functools
import os
import re
import sys
from typing import Any, Optional

sys.path.insert(0, os.getcwd())

from sqlmodel import Session, select  # noqa: E402

from server.db import engine  # noqa: E402
from server.mcp_server import build_server  # noqa: E402
from server.models import Chapter, CodexEntry, Memory, PlotThread, Project  # noqa: E402
from server.models.base import now  # noqa: E402

PREFIX = "adventure-"
WRITES = ("write_chapter", "add_codex_entry", "remember")
THREAD_LINE = re.compile(r"^ch (\d+): (\[answered\] )?(.*)$")


def ours(project_id: str) -> str:
    if not re.fullmatch(PREFIX + r"[a-z0-9]{6,24}", project_id or ""):
        raise ValueError(f"'{project_id}' is not an adventure. Other books are read only here.")
    return project_id


def guarded(fn):
    @functools.wraps(fn)
    def run(*args, **kwargs):
        ours(kwargs.get("project_id") or (args[0] if args else ""))
        return fn(*args, **kwargs)
    return run


mcp = build_server()
for name in WRITES:
    tool = mcp._tool_manager.get_tool(name)
    tool.fn = guarded(tool.fn)


def book(s: Session, project_id: str) -> Project:
    p = s.get(Project, ours(project_id))
    if not p:
        raise ValueError(f"No adventure '{project_id}'")
    return p


def settle(entry: CodexEntry, log: list[dict]) -> None:
    """Works out where an entry stands from what the scenes did to it."""
    facts = {k: v for k, v in (entry.facts or {}).items() if k not in ("log", "status", "status_chapter")}
    facts["log"] = log
    for line in log:
        if line.get("status"):
            facts["status"], facts["status_chapter"] = line["status"], line["chapter"]
    entry.facts = facts
    entry.last_chapter = max([line["chapter"] for line in log], default=entry.first_chapter)
    entry.updated_at = now()


@mcp.tool()
def create_book(project_id: str, title: str, genre: str = "", premise: str = "", bible: Optional[dict] = None) -> dict[str, Any]:
    """Start an adventure: a new book with its story bible. The id must start with "adventure-"."""
    with Session(engine()) as s:
        if s.get(Project, ours(project_id)):
            raise ValueError(f"'{project_id}' exists already")
        s.add(Project(id=project_id, title=title, author="Story Adventure", genre=genre, premise=premise,
                      bible=bible or {}, target_words=0, status="drafting"))
        s.commit()
        return {"ok": True, "id": project_id}


@mcp.tool()
def set_book_status(project_id: str, status: str) -> dict[str, Any]:
    """Mark an adventure as drafting, revising (it has an ending) or archived (taken off the shelf)."""
    if status not in ("drafting", "revising", "archived"):
        raise ValueError("status is drafting, revising or archived")
    with Session(engine()) as s:
        p = book(s, project_id)
        p.status, p.updated_at = status, now()
        s.add(p)
        s.commit()
        return {"ok": True}


@mcp.tool()
def plant_thread(project_id: str, name: str, kind: str = "mystery", planted_chapter: int = 1,
                 target_chapter: Optional[int] = None, notes: str = "") -> dict[str, Any]:
    """Add an open question the story has to answer, and the chapter by which it must."""
    with Session(engine()) as s:
        book(s, project_id)
        t = PlotThread(project_id=project_id, name=name, kind=kind, planted_chapter=planted_chapter,
                       target_chapter=target_chapter, notes=notes)
        s.add(t)
        s.commit()
        return {"ok": True, "id": t.id}


@mcp.tool()
def list_threads(project_id: str) -> list[dict[str, Any]]:
    """Every plot thread of a book, the answered ones too, with what each chapter added."""
    with Session(engine()) as s:
        rows = s.exec(select(PlotThread).where(PlotThread.project_id == project_id)).all()
        return [{"name": t.name, "kind": t.kind, "status": t.status, "planted_chapter": t.planted_chapter,
                 "target_chapter": t.target_chapter, "last_advanced_chapter": t.last_advanced_chapter,
                 "notes": t.notes} for t in sorted(rows, key=lambda t: (t.target_chapter or 0, t.name))]


@mcp.tool()
def advance_thread(project_id: str, name: str, chapter: int, note: str = "", answered: bool = False) -> dict[str, Any]:
    """Record that a chapter touched a plot thread, or answered it."""
    with Session(engine()) as s:
        book(s, project_id)
        t = s.exec(select(PlotThread).where(PlotThread.project_id == project_id, PlotThread.name == name)).first()
        if not t:
            raise ValueError(f"No thread '{name}'")
        line = f"ch {chapter}: {'[answered] ' if answered else ''}{' '.join(note.split())}"
        t.notes = f"{t.notes}\n{line}".strip()
        t.last_advanced_chapter = max(chapter, t.last_advanced_chapter or 0)
        if answered:
            t.status = "resolved"
        s.add(t)
        s.commit()
        return {"ok": True, "status": t.status}


@mcp.tool()
def change_codex_entry(project_id: str, name: str, chapter: int, status: str = "", note: str = "") -> dict[str, Any]:
    """Record what a chapter did to a person, place or thing: a new status (alive, hurt, dead, lost,
    destroyed, gone) and what was learned about it."""
    with Session(engine()) as s:
        book(s, project_id)
        e = s.exec(select(CodexEntry).where(CodexEntry.project_id == project_id, CodexEntry.name == name)).first()
        if not e:
            raise ValueError(f"No entry '{name}'")
        line = {"chapter": chapter}
        if status:
            line["status"] = status
        if note:
            line["note"] = note
        settle(e, [*((e.facts or {}).get("log") or []), line])
        s.add(e)
        s.commit()
        return {"ok": True, "facts": e.facts}


@mcp.tool()
def describe_chapter(project_id: str, number: int, synopsis: str, act: int = 1, pov: str = "",
                     beats: Optional[list[str]] = None) -> dict[str, Any]:
    """Give a written chapter its one-line synopsis, act and beats, as get_book lists them."""
    with Session(engine()) as s:
        book(s, project_id)
        c = s.exec(select(Chapter).where(Chapter.project_id == project_id, Chapter.number == number)).first()
        if not c:
            raise ValueError(f"Chapter {number} doesn't exist yet.")
        c.synopsis, c.act, c.pov, c.beats, c.target_words = synopsis, act, pov, beats or [], 0
        s.add(c)
        s.commit()
        return {"ok": True}


@mcp.tool()
def rewind_book(project_id: str, chapter: int) -> dict[str, Any]:
    """Take an adventure back to the end of a chapter: later chapters go, and so does all they changed."""
    with Session(engine()) as s:
        p = book(s, project_id)
        gone = 0
        for c in s.exec(select(Chapter).where(Chapter.project_id == p.id, Chapter.number > chapter)).all():
            s.delete(c)
            gone += 1
        for m in s.exec(select(Memory).where(Memory.project_id == p.id, Memory.chapter > chapter)).all():
            s.delete(m)
        for e in s.exec(select(CodexEntry).where(CodexEntry.project_id == p.id)).all():
            if (e.first_chapter or 0) > chapter:
                s.delete(e)
                continue
            log = (e.facts or {}).get("log") or []
            kept = [line for line in log if line["chapter"] <= chapter]
            if len(kept) != len(log):
                settle(e, kept)
                s.add(e)
        for t in s.exec(select(PlotThread).where(PlotThread.project_id == p.id)).all():
            lines = [(THREAD_LINE.match(line), line) for line in t.notes.split("\n")]
            kept = [(m, line) for m, line in lines if not m or int(m.group(1)) <= chapter]
            if len(kept) != len(lines):
                steps = [m for m, _ in kept if m]
                t.notes = "\n".join(line for _, line in kept)
                t.last_advanced_chapter = max([int(m.group(1)) for m in steps], default=None)
                t.status = "resolved" if any(m.group(2) for m in steps) else "open"
                s.add(t)
        p.status, p.updated_at = "drafting", now()
        s.add(p)
        s.commit()
        return {"ok": True, "chapters_removed": gone}


if __name__ == "__main__":
    mcp.run("stdio")
