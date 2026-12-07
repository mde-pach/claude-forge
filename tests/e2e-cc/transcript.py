"""Reads one session's transcript (claude -p stream-json with --include-hook-events) for analyze.py."""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path

TOOL_EVENTS = ("PreToolUse", "PostToolUse", "PostToolUseFailure")


@dataclass
class Hook:
    event: str
    name: str
    output: dict
    raw: str
    outcome: str
    tool: "Tool | None"


@dataclass
class Tool:
    id: str
    name: str
    input: dict
    result: str = ""
    is_error: bool = False
    hooks: list[Hook] = field(default_factory=list)

    def text(self) -> str:
        return self.input.get("command") or json.dumps(self.input)


@dataclass
class Session:
    name: str
    hooks: list[Hook] = field(default_factory=list)
    tools: list[Tool] = field(default_factory=list)
    texts: list[str] = field(default_factory=list)
    result: dict = field(default_factory=dict)

    def decisions(self, tool: Tool) -> list[tuple[str, str]]:
        out = []
        for h in tool.hooks:
            hso = h.output.get("hookSpecificOutput") or {}
            if hso.get("permissionDecision"):
                out.append((hso["permissionDecision"], hso.get("permissionDecisionReason", "")))
        return out

    def agent_texts(self) -> list[tuple[str, str]]:
        """What Forge put in front of the agent: hook context, reasons, and tool output."""
        out = []
        for h in self.hooks:
            o, hso = h.output, h.output.get("hookSpecificOutput") or {}
            for k in ("additionalContext", "permissionDecisionReason"):
                if hso.get(k):
                    out.append((f"{h.event} {k}", hso[k]))
            if o.get("decision") == "block" and o.get("reason"):
                out.append((f"{h.event} block reason", o["reason"]))
            if h.raw and not h.output and h.outcome != "success":
                out.append((f"{h.event} stderr", h.raw))
        for t in self.tools:
            if t.result:
                out.append((f"{t.name} result", t.result))
        return out


def json_object(raw: str) -> dict:
    """A hook's output read as a JSON object; {} when it is not one."""
    try:
        return json.loads(raw) if raw.startswith("{") else {}
    except ValueError:
        return {}


def result_text(content) -> str:
    """A tool result's text: a string, or the text parts of a list."""
    if isinstance(content, list):
        content = "\n".join(x.get("text", "") for x in content if isinstance(x, dict))
    return content or ""


class Reader:
    """Builds a Session event by event."""

    def __init__(self, name: str):
        self.session = Session(name)
        self.by_id: dict[str, Tool] = {}
        self.last: Tool | None = None
        self.started: dict[str, Tool | None] = {}  # hook id -> the call its tool hook belongs to

    def hook_started(self, e: dict) -> None:
        # a tool hook belongs to the latest call of its tool (calls may run in parallel)
        ev, _, tname = e.get("hook_name", "").partition(":")
        if ev in TOOL_EVENTS:
            calls = reversed(self.session.tools)
            self.started[e.get("hook_id")] = next((t for t in calls if t.name == tname), self.last)

    def hook_response(self, e: dict) -> None:
        raw = (e.get("stdout") or e.get("output") or "").strip()
        ev = e.get("hook_event", "")
        tool = self.started.get(e.get("hook_id")) if ev in TOOL_EVENTS else None
        h = Hook(ev, e.get("hook_name", ""), json_object(raw), raw or (e.get("stderr") or ""), e.get("outcome", ""), tool)
        self.session.hooks.append(h)
        if tool:
            tool.hooks.append(h)

    def assistant(self, e: dict) -> None:
        for c in e["message"].get("content", []):
            if c.get("type") == "tool_use":
                self.last = Tool(c["id"], c["name"], c.get("input") or {})
                self.by_id[self.last.id] = self.last
                self.session.tools.append(self.last)
            elif c.get("type") == "text":
                self.session.texts.append(c["text"])

    def user(self, e: dict) -> None:
        content = e["message"].get("content")
        results = [c for c in content if c.get("type") == "tool_result"] if isinstance(content, list) else []
        for c in results:
            t = self.by_id.get(c.get("tool_use_id"))
            if t:
                t.result, t.is_error = result_text(c.get("content")), bool(c.get("is_error"))

    def result(self, e: dict) -> None:
        self.session.result = e

    def read(self, e: dict) -> None:
        typ = e.get("type")
        handler = {
            ("system", "hook_started"): self.hook_started,
            ("system", "hook_response"): self.hook_response,
            "assistant": self.assistant,
            "user": self.user,
            "result": self.result,
        }.get((typ, e.get("subtype")) if typ == "system" else typ)
        if handler:
            handler(e)


def load(d: Path, name: str) -> Session:
    """The session `<d>/<name>.jsonl` records; lines that are not JSON are skipped."""
    reader = Reader(name)
    for line in (d / f"{name}.jsonl").read_text().splitlines():
        try:
            e = json.loads(line)
        except ValueError:
            continue
        reader.read(e)
    return reader.session
