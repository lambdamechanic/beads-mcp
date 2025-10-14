# Beads MCP Wrapper

This project provides a Model Context Protocol (MCP) server that exposes the [`bd`](https://github.com/steveyegge/beads) CLI as a tool suite for Codex CLI agents.

## Prerequisites

- Rust toolchain (stable) with `cargo` available on your `PATH`
- [`bd`](https://github.com/steveyegge/beads) installed and available on your `PATH`

You can install `bd` with:

```bash
curl -fsSL https://raw.githubusercontent.com/steveyegge/beads/main/install.sh | bash
```

## Build

Install the server binary locally:

```bash
cargo install --path .
```

This places the `beads-mcp` executable in `~/.cargo/bin`.

## Configure Codex CLI

1. Ensure `~/.cargo/bin` is on your `PATH` so Codex can launch the server (e.g., add `export PATH="$HOME/.cargo/bin:$PATH"` to your shell profile).
2. Register the server with Codex CLI:

   ```bash
   codex mcp add "$HOME/.cargo/bin/beads-mcp" beads
   ```

   The trailing argument (`beads`) is the name that will appear inside Codex.
3. Verify the registration:

   ```bash
   codex mcp list
   ```

Once registered, start Codex CLI as usual; the `beads` MCP server will load automatically, exposing the `bd-*` tools.
