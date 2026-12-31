# Keeping your site up with Claude

This guide is for the person who takes care of a website that a designer made in WebCraft and handed over. You use WebCraft and the Claude desktop app side by
side. Claude can read your site, suggest changes, make them, and make a private draft. You can see and undo each change. Only you can make a
draft the live site.

This guide has no password, key or personal data. You will not type any of these into it.

## What you need

- WebCraft, and the site file that your designer sent you. The name of the file ends in `.webcraft`.
- The Claude desktop app. It is available for macOS, Windows and Linux (see the links at the end).
- The place of `webcraft-cli` on your computer. It is installed next to WebCraft. If you do not know the place, ask your designer.

## 1. Let agents use the window of WebCraft

1. Open WebCraft.
2. Open the Edit menu, and choose Preferences….
3. Tick "Let agents use this window".
4. Close Preferences.

While Claude uses the window, its title says "Agents connected". This setting is off until you turn it on. To stop Claude, clear the box. You
can do this at any time.

## 2. Add WebCraft to the Claude desktop app

Claude Desktop starts programs such as `webcraft-cli` from a settings file. These steps come from the documentation of Claude Desktop (see the
links at the end).

1. In the Claude desktop app, open Settings, then the Developer tab, and then choose Edit Config. This opens the settings file
   `claude_desktop_config.json`. If there is no file, it makes one. The file is here:
   - macOS: `~/Library/Application Support/Claude/claude_desktop_config.json`
   - Windows: `%APPDATA%\Claude\claude_desktop_config.json`
   - Linux: `~/.config/Claude/claude_desktop_config.json`
2. Add WebCraft to the file. If the file is empty, use exactly this text:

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

3. Replace `/full/path/to/webcraft-cli` with the full path of `webcraft-cli` on your computer. A short path does not work. On Windows, use
   double backslashes, for example `C:\\Program Files\\WebCraft\\webcraft-cli.exe`.
4. If the file already has an `"mcpServers"` part, add only the `"webcraft": { … }` part inside it. Put a comma after the part before it.
5. Save the file.
6. Quit the Claude desktop app completely, and open it again. It reads the file only when it starts.
7. In a new conversation, find the control for connectors at the bottom left of the message box. Open "Manage connectors". The list must have
   "webcraft" with its tools. If it does not, see "If it does not connect" below.

## 3. Open your site, and ask

1. In WebCraft, choose File, Open…, and choose your `.webcraft` file. A site that a designer handed over opens in simple mode. It offers only the parts
   that you can change, and a line at the top says so.
2. In the Claude app, say this first:

   > Read the site guide and help me change the opening hours.

   Claude reads the guide that WebCraft wrote for your site (`SITE-GUIDE.md`, next to the site file). Then it finds the words, and changes them
   in the WebCraft window while you watch.
3. To undo a change, choose Edit, Undo.

If Claude tries to change a part that your designer locked, WebCraft refuses, and says whom to ask. Claude cannot unlock a part. Nothing that you
or Claude type here can unlock it.

## 4. Go live, only when you say so

1. Ask Claude: "Make a draft." It makes a private copy of the site, and gives you the link. Look at the draft first.
2. Ask Claude: "Ask me to publish it." The WebCraft window shows a question that starts with "Claude asks:". The keyboard is on Cancel, and Esc
   says no.
3. If the draft is correct, choose the button that makes it live.

If you do not press that button, nothing goes live, whatever Claude says.

You can put back an earlier version in the same way. Tell Claude to ask you, and then choose the button.

## If it does not connect

- Make sure that WebCraft is open, and that "Let agents use this window" has a tick (part 1).
- Make sure that the file is valid JSON, and that the path to `webcraft-cli` is a full path.
- After each change to the file, quit the Claude app and open it again.
- Read the logs of Claude Desktop, in the file `mcp.log`:
  - macOS: `~/Library/Logs/Claude`
  - Windows: `%APPDATA%\Claude\logs`
  - Linux: `~/.config/Claude/logs`

## Where this comes from

- Model Context Protocol, "Connect to local MCP servers" (the Claude Desktop steps and file locations above):
  https://modelcontextprotocol.io/docs/develop/connect-local-servers
- Claude Help Center, "Getting started with local MCP servers on Claude Desktop". It says that Claude Desktop also installs local servers as
  extensions. WebCraft uses the settings file above:
  https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop
- [Working with an agent](../guide/agents.md) lists each tool of WebCraft.
