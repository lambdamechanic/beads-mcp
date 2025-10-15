#!/usr/bin/env python3
"""Minimal MCP client harness for beads-mcp.

Launches the installed `beads-mcp` binary, performs the initialize → listTools
→ callTool("bd-list") handshake, and prints every framed message to stderr so
we can debug Codex-startup issues outside the Codex CLI.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import uuid
from dataclasses import dataclass
from typing import Any, Dict


DEFAULT_PROTOCOL = "2025-06-18"


@dataclass
class FramedMessage:
    """Represents a single MCP line-delimited JSON frame."""

    payload: Dict[str, Any]

    def encode(self) -> bytes:
        data = json.dumps(self.payload)
        header = f"Content-Length: {len(data)}\r\n\r\n"
        return header.encode() + data.encode()

    @staticmethod
    def decode(stream: subprocess.Popen) -> "FramedMessage":
        header = stream.stdout.readline()
        if not header:
            raise RuntimeError("EOF while reading Content-Length header")
        header_text = header.decode().strip()
        if not header_text.lower().startswith("content-length:"):
            raise RuntimeError(f"Unexpected header: {header_text!r}")
        _, length_text = header_text.split(":", 1)
        length = int(length_text.strip())

        separator = stream.stdout.readline()
        if separator != b"\r\n":
            raise RuntimeError("Malformed frame: missing CRLF separator")

        body = stream.stdout.read(length)
        if len(body) != length:
            raise RuntimeError("Truncated MCP payload")

        message = json.loads(body.decode())
        return FramedMessage(message)


def log(direction: str, message: Dict[str, Any]) -> None:
    print(f"[{direction}] {json.dumps(message, indent=2)}", file=sys.stderr)


def send(process: subprocess.Popen, payload: Dict[str, Any]) -> None:
    frame = FramedMessage(payload)
    process.stdin.write(frame.encode())
    process.stdin.flush()
    log("send", payload)


def drain_stderr(process: subprocess.Popen) -> str:
    if process.stderr is None:
        return ""
    data = process.stderr.read()
    return data.decode() if data else ""


def receive(process: subprocess.Popen) -> Dict[str, Any]:
    try:
        frame = FramedMessage.decode(process)
    except RuntimeError as exc:
        try:
            process.kill()
        except ProcessLookupError:
            pass
        try:
            process.wait(timeout=5)
        except Exception:
            pass
        stderr = drain_stderr(process)
        if stderr:
            print("SERVER STDERR:\n", stderr, file=sys.stderr)
        raise RuntimeError(str(exc)) from exc
    log("recv", frame.payload)
    return frame.payload


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary",
        default="beads-mcp",
        help="Path to the beads-mcp binary (default: %(default)s)",
    )
    parser.add_argument(
        "--protocol-version",
        default=DEFAULT_PROTOCOL,
        help="Protocol version to advertise during initialize",
    )
    parser.add_argument(
        "--db",
        default=None,
        help="Optional explicit database path passed to bd-list",
    )
    args = parser.parse_args()

    env = os.environ.copy()
    env.setdefault("RUST_LOG", "beads_mcp=debug,pmcp=debug")

    with subprocess.Popen(
        [args.binary],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
    ) as proc:
        assert proc.stdin is not None and proc.stdout is not None

        try:
            init_id = str(uuid.uuid4())
            send(
                proc,
                {
                    "jsonrpc": "2.0",
                    "id": init_id,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": args.protocol_version,
                        "capabilities": {},
                        "clientInfo": {
                            "name": "smoke-harness",
                            "version": "0.1.0",
                        },
                    },
                },
            )
            init_response = receive(proc)
            print("INITIALIZE RESPONSE:\n", json.dumps(init_response, indent=2))

            # Send the optional Initialized notification to mirror pmcp client behaviour.
            send(
                proc,
                {
                    "jsonrpc": "2.0",
                    "method": "notifications/initialized",
                    "params": {},
                },
            )

            send(
                proc,
                {
                    "jsonrpc": "2.0",
                    "id": str(uuid.uuid4()),
                    "method": "tools/list",
                    "params": {},
                },
            )
            tools_response = receive(proc)
            print("LISTTOOLS RESPONSE:\n", json.dumps(tools_response, indent=2))

            send(
                proc,
                {
                    "jsonrpc": "2.0",
                    "id": str(uuid.uuid4()),
                    "method": "tools/call",
                    "params": {
                        "name": "bd-list",
                        "arguments": ({"db": args.db, "json": True}
                                       if args.db else {"json": True}),
                    },
                },
            )
            list_response = receive(proc)
            print("BD-LIST RESPONSE:\n", json.dumps(list_response, indent=2))
        finally:
            try:
                proc.kill()
            except ProcessLookupError:
                pass
            try:
                proc.wait(timeout=5)
            except Exception:
                pass
            stderr = drain_stderr(proc)
            if stderr:
                print("SERVER STDERR:\n", stderr, file=sys.stderr)

    return 0


if __name__ == "__main__":
    sys.exit(main())
