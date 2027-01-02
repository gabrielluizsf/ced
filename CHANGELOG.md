# Changelog

## v0.6.1

### Fixed

- **git:** keep the number of changes up to date with the panel closed, and fit numbers of any size

## v0.6.0

### New

- **agents:** take a finished agent out of the panel by name

## v0.5.0

### New

- **extensions:** keep the system monitor when the Agents extension is off

## v0.4.0

### New

- **git:** compare a changed file before and after, side by side
- **windows:** open from the right-click menu and the terminal, and uninstall from Settings
- **search:** center the quick search in a cleaner card
- **lsp:** show the installer code before installing a language server
- **git:** leave the comparison only through the back button

### Fixed

- **windows:** make the window respond to the mouse and open without a black frame
- **terminal:** never run or test in a terminal that is in use
- **topbar:** move the icon, not the window, when dragging it
- **terminal:** find the usual developer tools on Windows
- **windows:** give the program as much stack as on Linux so it opens
- **windows:** open inside small screens and redraw what was off the screen

## v0.3.0

### New

- **git:** show changed file count in navbar
- **ext:** propagate panel badge state
- **ext:** add panel badge API
- **ui:** render extension badges
- **ui:** center navbar actions

### Fixed

- **ui:** support draggable icon buttons
- **theme:** keep egui color mode aligned

## v0.2.0

### New

- **update:** update Ced from its own window
- **picker:** open a file from its own button
- complete top bar controls and agent editor tools

## v0.1.0

The first version of Ced, the code editor you make your own, for Linux and Windows.

### Editor

- Syntax highlighting for many languages, done in the background in large files
- Files with many GB open at once, read only: Ced loads just what is on the screen
- Any encoding opens (UTF-8, UTF-16, Windows-1252, Shift_JIS and others) and saving keeps the same one
- Atomic saving: an interrupted save never corrupts the file
- Quick search by file name and by content
- Markdown preview, and pictures in tabs (PNG, JPEG, WebP, GIF, BMP, ICO, TGA and SVG)
- Full screen with `F11`, and shortcuts you can change

### File tree

- Create, rename and delete files and folders; `Delete` or `Shift+Delete` asks before deleting
- Drag files and folders to another folder to move them: Ced asks first and never replaces a file
- Files from outside move to the project when dropped on the tree, and only open when dropped on the editor

### Language servers and terminal

- Errors, suggestions, documentation and go to definition through LSP
- When a language server is missing, Ced offers to install it for your user
- Built-in terminal with splits, and buttons to run the file and the tests of the project

### AI agents

- Agents panel: a live graph of Claude Code, Codex and OpenCode, with their tasks and messages
- Continue a closed conversation from where it stopped
- MCP server (`ced --mcp`), so agents can report their tasks and drive the editor

### Extensions

- TypeScript extensions with declared permissions: what is not declared is blocked
- Git, Docker, Agents, language icons and the Carbon theme are built in
- 7 more themes, and new themes and icons without writing code
- Extensions reload live while you write them, and a Claude Code skill creates them for you

### Download

- **Linux:** `ced-linux-x86_64.tar.gz`
- **Windows:** `ced-windows-x86_64.zip`
- `SHA256SUMS` has the checksums of both

Unpack it and run `ced --install` to add Ced to the system menu, without sudo or administrator rights.
