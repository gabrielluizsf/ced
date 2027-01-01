# Ced

**The code editor you make your own.**

`Customizable` · `TypeScript extensions` · `AI controllable`

![Ced: the code, the live graph of the agents, opening a file, dragging an icon of the top bar, an edit made by an AI agent and the themes](.github/demo.gif)

A code editor for Linux and Windows, with **LSP**, an **embedded terminal**, a file tree, quick search, Markdown preview, 7 themes (and more from extensions) and **TypeScript extensions**.

**No AI needed.** Ced is a complete editor without any agent installed. To remove the robot button, open **Extensions** and turn **Agents** off.

Press `F11` to toggle full screen.

## Build and run

```sh
cargo run --release            # opens the editor
cargo run --release -- ./my-project   # opens a folder (or a file) right away
```

### Install (shows up in the system search)

```sh
make install        # Linux and Windows, no sudo/administrator
make uninstall
```

Without `make`: `cargo run --release -- --install` (and `-- --uninstall`).

- **Linux:** binary in `~/.local/bin`, icon and `ced.desktop` in `~/.local/share` (change it with `make install PREFIX=/other/place`). Make sure `~/.local/bin` is in your `PATH`.
- **Windows:** binary in `%LOCALAPPDATA%\Programs\Ced`, a **Ced** shortcut in the Start Menu (Windows search), **Open in Ced** when you right-click a file or folder, the `ced` command in new terminals (`ced ./`), and an entry in Settings > Apps, where you can uninstall it. On Windows, `make` comes from Git for Windows/MSYS2 (`make`) or `choco install make`.

The installation is done by `ced --install` itself, so the Makefile is the same on both systems.

### Updates

When a newer version is out, an **Update** button appears at the top. One click downloads it from this repository's releases, checks it against `SHA256SUMS`, makes sure it runs on your computer and puts it in place of the old one; then Ced asks whether to restart. If anything fails, the version you have stays. The search happens when Ced opens and every half hour, sends nothing about you, and can be turned off in Settings. It needs the `curl` program.

### Computers without a graphics card

When Ced opens, it checks that the graphics card really drew the window. If the card is missing, too old, stuck or shows a black screen, Ced opens again by itself and draws with the processor, with the same look. To choose it yourself, turn on **Draw without the graphics card** in Settings or run `ced --software`.

### Agents

The robot button opens a tab, next to your files, with a live graph of the AI agents on this computer: **Claude Code**, **Codex** and **OpenCode**, one tab each, and one tab per project inside them.

- Each card is an agent; the lines show who created whom and how many messages they exchanged. What is working glows.
- Click a card to see what it is running now, its commands with their output, and its messages. Click a line to read that conversation.
- CPU usage, CPU temperature and free memory stay at the top of the tab (Linux). While you are in your files they are in the status bar, which is another extension, **System monitor**: you can turn off either one and keep the other.
- Drag to move, scroll to zoom, close it like any file (`Ctrl+W`, middle click or the ×).
- **Continue** reopens a closed conversation in a Ced terminal, from where it stopped. Work that is finished leaves the list by itself, so nobody repeats it.
- Tasks the agents report show up as a timeline, with the estimate of each step (learned per project) and the latest picture, in three tabs: Open, Finished and Rejected.
- It only reads the records those programs already keep, and only while the tab is open. Nothing is sent anywhere.

### Let the agents use Ced (MCP)

`ced --mcp` is an MCP server. With it the agents report their tasks in the Agents panel (Ced opens by itself when a task begins) and can see and drive the editor: open files and pictures, open, use and read terminals, use the extension panels, run the editor's commands, take a picture of the window, read the selection and the problems, search, change the theme, run the file or the tests.

Everything you do by hand has a tool, so an agent can also edit the text (you can undo it), select, save, create, rename, move and delete files, read the search results, ask for definitions, documentation and completions, change shortcuts, language and top bar, turn extensions on and off, arrange the terminals and update Ced. You keep the last word: the file tree tool only reaches the open folder, agents never type in a busy terminal, and what asks for confirmation waits for you. Settings has a switch, off by default, that lets agents answer those questions; the permissions of a new extension are always yours.

```sh
claude mcp add --scope user ced -- ced --mcp
opencode mcp add ced --global -- ced --mcp
codex mcp add ced -- ced --mcp
```

Codex does not pass the screen to its servers; add `env_vars = ["DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR"]` under `[mcp_servers.ced]` in `~/.codex/config.toml` so that Ced can open by itself.

- It talks to the open Ced through a folder only your user can read; there is no network port.
- An agent never types in a busy terminal: it cannot answer a permission prompt for you nor interrupt another agent.
- In scripts: `ced --task step ID N running`.
- Take a finished agent out of the panel with the ✓ on its details, or ask for it by name: `ced --task finish Maia` (`unfinish ID` brings it back). Its records are kept.

### Pictures

PNG, JPEG, WebP, GIF (first frame), BMP, ICO, TGA and SVG open in a tab: scroll to zoom, drag to move, double click to fit, arrow keys for the next one in the folder. A picture that changes on disk reloads by itself.

### Security: permissions

Every extension declares what it needs in `extension.json`; whatever is not declared it **cannot do** (the engine blocks it, it is not just a warning):

```json
{
  "id": "my-ext", "name": "My extension", "version": "1.0.0", "author": "me",
  "main": "index.ts", "icon": "icon.svg",
  "permissions": {
    "exec": ["git"],            // programs it may run (no shell). ["*"] = any program (red warning)
    "workspace": "read",        // sees the project folder (programs run in it)
    "ui": ["panel", "status"],  // parts of the app it changes: button+panel, status bar ("theme": themes, "language": languages)
    "agents": "read",           // reads what the AI agents on this computer did; "manage" also continues their conversations
    "network": false            // declares internet use (informational)
  },
  "modifies": ["Adds button X to the bar", "Runs git in the project folder"]
}
```

- `permissions` and `modifies` are **required**; an unknown permission makes the installation fail.
- Ced stores what you accepted (`extensions.json`). If the installed file starts asking for **more** than what was accepted, the extension is **blocked** until you reinstall and review it.
- On an update, the screen shows what changed ("now it also wants to run «curl»").
- Limits: only text files from the repository root (`.ts .js .json .svg .md .txt`), up to 1 MiB each and 5 MiB in total; dangerous paths (`..`, absolute) and symbolic links are rejected; each program runs without a shell, with a time limit (120 s) and an output limit (2 MiB); infinite loops are interrupted.
- The network access of an external program cannot be filtered: whoever gets `exec` for `git` can do whatever `git` can. That is why Ced shows the permission first. **Only install from people you trust.**

### A theme as an extension

A theme needs no code: a repository with just this `extension.json` adds it to the theme list. Install it from the link, like any other extension.

```json
{
  "id": "sunset", "name": "Sunset", "version": "1.0.0", "author": "me",
  "permissions": { "ui": ["theme"] },
  "modifies": ["Adds the Sunset theme"],
  "themes": [{
    "id": "sunset", "name": "Sunset",
    "colors": {
      "background": "#1a1020", "panel": "#24162c", "text": "#ffe9dc", "dim": "#a07f95",
      "accent": "#ff8a5c", "accent2": "#ffc857", "error": "#ff5c7a", "warning": "#ffd166",
      "keyword": "#ff8a5c", "string": "#ffc857", "number": "#f78fb3",
      "comment": "#80627a", "type": "#c39bff", "function": "#ffb38a"
    }
  }]
}
```

- Up to 20 themes per extension, light or dark. The last six colors (syntax) are optional.
- Text that cannot be read over the background is refused, with the name of the color.
- If you remove the extension, Ced goes back to the first theme.

### File icons as an extension

The built-in **Icons** extension shows the logo of each language next to its files (it is part of the editor and cannot be turned off). Yours can add or replace icons, also without code: declare `"ui": ["icons"]` and list which drawing each file name ending uses, with the `.svg` files next to the `extension.json`:

```json
"icons": { "rs": "rust.svg", "toml": "gear.svg" }
```

The drawings can only have shapes and colors (no images, text, styles or `<use>`), up to 64 KiB each.

### Create an extension with Claude Code

`ced --install` also adds the **ced-extension-creator** skill to Claude Code (in `~/.claude/skills`). Just ask, in any project:

> make a Ced extension that lists my open pull requests

Claude writes it, checks it and hands it to Ced, which shows the permissions for you to accept. `ced --uninstall` removes the skill; if you edited it, it stays.

### Writing an extension

`ced --extension check FOLDER` finds mistakes without installing, and `ced --extension install FOLDER` opens the review screen. In the Extensions tab you can also paste the folder's path instead of a link.

Installed from a folder, the extension is live: save a file there and the open Ced reloads it. Code with a syntax error is not loaded (the version that works stays), and new permissions wait for you to accept them. To edit the built-in extensions the same way, point Ced to their source in `settings.ini`:

```ini
[extensions]
dev=/path/to/ced/extensions
```


`ced --write-types ced.d.ts` writes the API types (`ced.exec`, `ced.ui.registerPanel`, UI builders such as `ced.item`, `ced.section`, `ced.ibtn`…) so you get autocompletion. TypeScript runs inside Ced itself: there is nothing else to install. Real examples live in `extensions/git` and `extensions/docker`. Installed extensions are kept in `~/.config/ced/extensions/` (Linux) or `%APPDATA%\ced\extensions\` (Windows).

## Top bar

Drag the icons at the top to put them in the order you like, on either side of the title, extensions included. `Esc` gives up while dragging, and Settings has a button to restore the order.

## Opening files and folders

- The first two buttons at the top open a file (`Ctrl+O`) and a folder (`Ctrl+Shift+O`). The arrows go back, forward and up one folder, and the house goes to your home folder.
- With no project open, the folder of the file you choose becomes the project.

## File tree

- Drag a file or a folder to another folder to move it; the empty area below the tree is the project folder. A closed folder opens when you wait over it, and `Esc` gives up. Ced asks before moving and never replaces a file that is already there.
- Files dragged from outside Ced: over the tree they move to that folder of the project (Ced asks first); over the editor they only open, and stay where they are.
- `Delete` or `Shift+Delete` deletes the selected item. It does not go to the trash, so Ced asks first. `F2` renames it.

## Files and highlighting

- **Highlighting for every supported language**, with dedicated grammars for Zig, TypeScript and TSX/JSX, plus TOML, Dockerfile and others (the `bat` set, through `two-face`).
- **Large files are colored too.** Above 128 KB, highlighting runs in the background, starting with what is on the screen, and each edit only redoes the part that changed. Above 8 MB, files open **read only and at once, even with many GB**: Ced reads and colors just what is on the screen, with selection, copy and go to line. Up to 64 MB there is an *Edit* button, which tells you how much memory editing takes; code suggestions stay off in these files. UTF-16 files above 8 MB are the exception: Ced asks before loading them whole.
- **Any encoding opens:** UTF-8, UTF-16, Windows-1252, Shift_JIS and others are detected, and saving keeps the same one. If you type a character that does not exist in it, the file moves to UTF-8 and Ced tells you. Binaries open byte by byte; opening and saving without editing never changes a byte.
- **Saving is atomic:** an interrupted save never corrupts the file. Symbolic links are followed and permissions are preserved. For a read-only file, Ced asks whether to write anyway.
- **Language servers:** when one is missing, Ced offers to install it for your user, on Linux (`~/.local`) and Windows (`%LOCALAPPDATA%\ced`), without sudo or administrator rights.

## License

Ced is released under the [MIT license](LICENSE). The libraries it uses and their licenses are listed in Settings, under Licenses.
