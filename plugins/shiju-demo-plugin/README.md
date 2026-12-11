# VibeWindow Demo Plugin

This plugin is a compact reference package for the plugin surfaces currently read by VibeWindow.

It includes:

- `.vibewindow-plugin/plugin.json` with required metadata and interface presentation fields.
- `skills/demo-plugin-guide/SKILL.md` for plugin-packaged skill discovery.
- `.mcp.json` with a local stdio MCP server.
- `scripts/demo_mcp_server.py` implementing `initialize`, `tools/list`, `tools/call`, `resources/list`, `resources/read`, and `prompts/list`.
- `hooks/hooks.json` plus `scripts/demo_hook.py` for lifecycle hook declarations.
- `assets/` referenced by the interface block.

Runtime notes:

- ShiJu discovers workspace plugins from `plugins/<name>` and `.vibewindow/plugins/<name>` in the configured workspace.
- The MCP server runs from the plugin directory and requires Python 3 on the gateway host. The built-in package uses `python` on Windows and `python3` on macOS and Linux.
- Hooks are declared here, but execution still requires the existing plugin hook trust flow.
- App manifests are not included because the current VibeWindow plugin loader does not read an `apps` field.

From the repository root, audit and install the demo into the active CLI configuration:

```bash
shiju plugins audit ./plugins/shiju-demo-plugin
shiju plugins install ./plugins/shiju-demo-plugin
shiju plugins list
```
