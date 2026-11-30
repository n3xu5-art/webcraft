# Keeping your site up with Claude

This guide is for the person who looks after a website that its designer made in WebCraft and handed over. You will use
WebCraft and the Claude desktop app side by side. Claude can read your site, suggest and make changes you can watch and undo,
and make a private draft. Only you can make a draft the live site.

It holds no password, key or personal detail of anyone's. You will not type any into it.

## What you need

- WebCraft, installed, and the site file your designer sent you (it ends in `.webcraft`).
- The Claude desktop app, installed. It is available for macOS, Windows and Linux (see the links at the end).
- The place on your computer where `webcraft-cli` is. It is installed beside WebCraft. If you don't know where, ask your designer.

## 1. Let agents use WebCraft's window

1. Open WebCraft.
2. Open the Edit menu and choose Preferences….
3. Tick "Let agents use this window".
4. Close Preferences. The window's title now says "Agents connected" while Claude is using it.

It is off until you turn it on. Untick it any time to shut Claude out again.

## 2. Add WebCraft to the Claude desktop app

Claude Desktop starts programs like `webcraft-cli` from a settings file. This is how Claude Desktop's own documentation says to
add one (see the links at the end).

1. In the Claude desktop app, open its Settings, then the Developer tab, then choose Edit Config. That opens the settings file
   `claude_desktop_config.json`, and makes it if it isn't there. Claude Desktop keeps it here:
   - macOS: `~/Library/Application Support/Claude/claude_desktop_config.json`
   - Windows: `%APPDATA%\Claude\claude_desktop_config.json`
   - Linux: `~/.config/Claude/claude_desktop_config.json`
2. Add WebCraft to it. If the file is empty, make it exactly this, with `/full/path/to/webcraft-cli` replaced by the full path to
   `webcraft-cli` on your computer (on Windows, use double backslashes, for example `C:\\Program Files\\WebCraft\\webcraft-cli.exe`):

   ```json
   {
     "mcpServers": {
       "webcraft": {
         "command": "/full/path/to/webcraft-cli",
         "args": ["mcp"]
       }
     }
   }
   ```

   If the file already has an `"mcpServers"` part, add only the `"webcraft": { … }` part inside it, with a comma after the one
   before. The path must be a full path, not a short one.
3. Save the file, then quit the Claude desktop app completely and open it again. It reads the file only when it starts.
4. In a new conversation, look for the connectors control at the bottom left of the message box and open "Manage connectors".
   "webcraft" should be listed with its tools. If it isn't, see "If it doesn't connect" below.

## 3. Open your site and ask

1. In WebCraft, choose File, Open…, and pick your `.webcraft` file. A site that was handed over opens in simple mode: only the
   parts you may change are offered, and a line at the top says so.
2. In the Claude app, say first:

   > Read the site guide and help me change the opening hours.

   Claude reads the guide WebCraft wrote for your site (`SITE-GUIDE.md`, beside the site file), finds the words, and changes them in
   the WebCraft window while you watch. Each change can be undone with Edit, Undo.
3. If Claude asks to change something your designer locked, WebCraft refuses and says who to ask. Claude can't unlock anything, and
   nothing you or it types here can.

## 4. Go live, only when you say so

1. Ask Claude: "Make a draft." It makes a private copy of the site and tells you its link. Look at it first.
2. Ask Claude: "Ask me to publish it." A question appears in WebCraft's window starting "Claude asks:". The keyboard is on Cancel,
   and Esc says no.
3. If you are happy, choose the button that makes the draft live. Nothing goes live otherwise, whatever Claude says.

An earlier version can be put back the same way: ask Claude to ask you, then choose the button.

## If it doesn't connect

- WebCraft must be open, with "Let agents use this window" ticked (step 1).
- The file must be valid JSON and the path to `webcraft-cli` a full one. Claude Desktop writes logs you can read: on macOS in
  `~/Library/Logs/Claude`, on Windows in `%APPDATA%\Claude\logs`, on Linux in `~/.config/Claude/logs` (the file `mcp.log`).
- Quit and reopen the Claude app after any change to the file.

## Where this comes from

- Model Context Protocol, "Connect to local MCP servers" (the Claude Desktop steps and file locations above):
  https://modelcontextprotocol.io/docs/develop/connect-local-servers
- Claude Help Center, "Getting started with local MCP servers on Claude Desktop" (Claude Desktop also installs local servers as
  extensions; WebCraft is added by the settings file above):
  https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop
- WebCraft's own README, "An agent in your open window", lists every tool.
