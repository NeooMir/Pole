# Pole Plugin Development Guide

Pole (NeoMir) supports standalone **Python** and **native Rust** (or any language) plugins that communicate with the IDE over an **IPC Unix Domain Socket** and can register **custom keybindings**, **code snippets**, **Python console actions**, and **interactive UI windows**.

Official repositories:
- **Pole IDE & Rust SDK (`crates/pole-plugin-api`)**: https://github.com/NeooMir/Pole
- **Python SDK (`neoomir-pypole`)**: https://github.com/NeooMir/PyPole
- **Python Example Plugin**: https://github.com/NeooMir/example-plugin
- **Rust Example Plugin**: https://github.com/NeooMir/rust-example-plugin

---

## 1. Plugin Architecture & Discovery

Each plugin lives in its own subdirectory inside one of the plugin search paths:
- User plugins: `~/.local/share/neomir/plugins/<plugin-id>/`
- System plugins: `/usr/share/neomir/plugins/<plugin-id>/` (or `$XDG_DATA_DIRS/neomir/plugins/<plugin-id>/`)

A plugin directory must contain at minimum a `plugin.json` manifest. If the plugin has an executable background/GUI process, specify it in `"entry"`.

Pole also supports single-file `.plug` packages (a `.tar.gz` archive containing `plugin.json` and the plugin executable/script). Users can install `.plug` files via **Settings → Extensions → Select .plug...**.

When Pole launches an enabled plugin process, it injects the following environment variables:
- `NEOMIR_SOCKET` — path to the active Pole IPC socket (typically `$XDG_RUNTIME_DIR/neomir.sock` or `/tmp/neomir.sock`)
- `POLE_SOCKET` — alias pointing to the same IPC socket
- `POLE_PLUGIN_ID` — the plugin's `id` from `plugin.json`

---

## 2. Manifest Specification (`plugin.json`)

```json
{
  "id": "my-plugin",
  "name": "My Awesome Plugin",
  "version": "1.0.0",
  "author": "Your Name",
  "description": "Adds custom templates and interactive tools to Pole.",
  "enabled": true,
  "entry": "main.py",
  "keybindings": [
    {
      "id": "insert_loop",
      "title": "Insert Custom Loop",
      "shortcut": "Ctrl+Shift+L",
      "snippet": "нц 4 раз\n  $CURSOR\nкц\n",
      "python_snippet": "for _ in range(4):\n    $CURSOR\n",
      "emit_event": true
    },
    {
      "id": "step_right",
      "title": "Step Robot Right",
      "shortcut": "Ctrl+Shift+Right",
      "ide_command": "move_right",
      "emit_event": true
    }
  ]
}
```

### Manifest Fields

| Field | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `id` | `string` | Yes | Unique plugin identifier (alphanumeric, `_`, `-`, `.`) |
| `name` | `string` | No | Human-readable display name (defaults to `id`) |
| `version` | `string` | No | Semantic version (defaults to `"1.0.0"`) |
| `author` | `string` | No | Plugin author name |
| `description` | `string` | No | Short summary shown in Settings → Extensions |
| `enabled` | `bool` | No | Auto-start on Pole launch (`true` by default) |
| `entry` | `string` | No | Relative path to executable or `.py` script inside the plugin folder |
| `keybindings` | `array` | No | Declarative keybindings loaded whenever the plugin is enabled |

### Keybinding Entry Fields

| Field | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `id` | `string` | Yes | Unique keybinding identifier within the plugin |
| `title` | `string` | No | Label shown in **Settings → Shortcuts** and the **Insert** popover menu |
| `shortcut` | `string` | Yes | Key combination such as `"Ctrl+Shift+K"`, `"F9"`, `"Ctrl+Alt+T"` |
| `snippet` | `string` | No | Code template inserted in KuMir mode (supports `$CURSOR` and preserves indentation) |
| `python_snippet` | `string` | No | Code template inserted in Python / Jupyter mode (falls back to `snippet` if omitted) |
| `console_exec` | `string` | No | Python expression executed in the integrated Python console when triggered |
| `ide_command` | `string` | No | Built-in IPC command name or JSON string executed immediately in the IDE UI |
| `emit_event` | `bool` | No | Queue a keybinding trigger event for `poll_keybinding_events` (`true` by default) |

Users can customize any plugin keybinding shortcut in **Settings → Shortcuts** (overrides are saved under `plugin.<plugin_id>.<binding_id>` in `~/.config/neomir/keybindings.conf`), or trigger them directly from the editor's **Insert** menu.

---

## 3. IPC Socket Protocol Reference

Communication uses newline-delimited JSON objects (`\n`) over a Unix Domain Socket. Each request returns a single-line JSON response.

### Robot & Turtle Performer Commands

| Command (`cmd`) | Extra Fields | Description |
| :--- | :--- | :--- |
| `up`, `down`, `left`, `right` | — | Move Robot one cell (also accepts `move_up`, etc.) |
| `paint` | — | Paint current Robot cell |
| `reset` | — | Reset Robot field execution |
| `step_back` | — | Undo last Robot step |
| `get_state` | — | Query coordinates, wall sensors, painted status, temperature, radiation |
| `turtle_forward`, `turtle_backward` | `dist` (`f64`) | Move Turtle by `dist` pixels |
| `turtle_left`, `turtle_right` | `angle` (`f64`) | Rotate Turtle heading by `angle` degrees |
| `turtle_pen_down`, `turtle_pen_up` | — | Lower or raise Turtle pen |
| `turtle_clear`, `turtle_reset` | — | Clear canvas or reset Turtle |
| `console_print` | `text` (`string`) | Print informational message to Pole console |
| `console_clear` | — | Clear Pole console buffers |
| `exec_console` | `text` (`string`) | Execute Python snippet in the integrated console |

### Dynamic Keybinding Commands

Plugins can register, update, remove, list, and poll keybindings dynamically at runtime:

- **Register or update a keybinding:**
  ```json
  {
    "cmd": "register_keybinding",
    "plugin_id": "my-plugin",
    "id": "custom_action",
    "title": "Run Custom Action",
    "shortcut": "Ctrl+Shift+Y",
    "snippet": "алг Действие\nнач\n  $CURSOR\nкон\n",
    "python_snippet": "def action():\n    $CURSOR\n",
    "emit_event": true
  }
  ```
  Response: `{"status":"ok","plugin_id":"my-plugin","id":"custom_action","shortcut":"Ctrl + Shift + Y"}`

- **Poll triggered keybinding events (drains queue for `plugin_id`):**
  ```json
  {"cmd": "poll_keybinding_events", "plugin_id": "my-plugin"}
  ```
  Response: `{"status":"ok","plugin_id":"my-plugin","events":[{"plugin_id":"my-plugin","id":"custom_action","shortcut":"Ctrl + Shift + Y","timestamp_ms":1765380000000}]}`

- **List keybindings:**
  ```json
  {"cmd": "list_keybindings", "plugin_id": "my-plugin"}
  ```

- **Unregister one / clear dynamic keybindings:**
  ```json
  {"cmd": "unregister_keybinding", "plugin_id": "my-plugin", "id": "custom_action"}
  {"cmd": "clear_plugin_keybindings", "plugin_id": "my-plugin"}
  ```

Dynamic bindings registered by a running plugin are automatically cleared when the plugin stops.

---

## 4. Writing a Python Plugin (`neoomir-pypole`)

Install the official Python SDK:
```bash
pip install neoomir-pypole
```

Example Python plugin registering a dynamic keybinding and handling trigger events:

```python
#!/usr/bin/env python3
import time
from pypole import PoleClient, Robot

client = PoleClient.default()
robot = Robot(client=client, verbose=False)

# Register a shortcut dynamically
client.register_keybinding(
    binding_id="quick_patrol",
    shortcut="Ctrl+Shift+P",
    title="Quick Patrol Step",
    snippet="вправо\nзакрасить\n$CURSOR",
    python_snippet="robot.right()\nrobot.paint()\n$CURSOR",
    emit_event=True,
)

# Poll for keybinding presses from Pole IDE
while True:
    for event in client.poll_keybinding_events():
        if event["id"] == "quick_patrol":
            robot.right()
            robot.paint()
            client.send_command({"cmd": "console_print", "text": "Patrol step executed!\n"})
    time.sleep(0.25)
```

For full GTK4/Libadwaita UI integration and Meson `.plug` packaging, see https://github.com/NeooMir/example-plugin.

---

## 5. Writing a Rust Native Plugin (`pole-plugin-api`)

Add the official SDK crate in your `Cargo.toml`:

```toml
[dependencies]
pole-plugin-api = { git = "https://github.com/NeooMir/Pole", package = "pole-plugin-api" }
```

Example Rust usage:

```rust
use pole_plugin_api::{PluginKeybindingRequest, PoleClient};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = PoleClient::new()?;

    // Register a keybinding dynamically (automatically uses POLE_PLUGIN_ID if set)
    let req = PluginKeybindingRequest::new("rust_square", "Ctrl+Shift+Q")
        .with_title("Insert Square Template")
        .with_snippet("нц 4 раз\n  вперед 50\n  вправо 90\nкц\n")
        .with_python_snippet("for _ in range(4):\n    forward(50)\n    right(90)\n")
        .with_emit_event(true);
    client.register_keybinding(&req)?;

    // Poll events when running an interactive plugin window/loop
    for ev in client.poll_keybinding_events(None)? {
        if ev.id == "rust_square" {
            client.console_print("Rust plugin keybinding triggered!\n")?;
        }
    }
    Ok(())
}
```

For a complete native GTK4 + Libadwaita plugin template with Meson `.plug` packaging, see https://github.com/NeooMir/rust-example-plugin.

---

## 6. Packaging as `.plug`

A `.plug` file is a gzipped tar archive containing `plugin.json` and your script or compiled binary at the archive root:

```bash
tar -czf my-plugin.plug -C path/to/plugin_dir plugin.json my_plugin_entry
```

Make sure executable binaries and `.py` entry scripts have `+x` permissions (`chmod +x`).
