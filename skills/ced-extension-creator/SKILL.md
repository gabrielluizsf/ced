---
name: ced-extension-creator
description: Create, change or fix an extension for the Ced code editor from what the developer describes. Use whenever they ask for a Ced extension, plugin, panel, button, status bar item, language or color theme, for example "make a Ced extension that shows my pull requests" or "I want a purple theme in Ced". Not for other editors.
---

# Ced extension creator

A Ced extension is a folder with an `extension.json` and, unless it only brings
themes, one TypeScript file. No Node, no npm, no build step: Ced converts the
TypeScript and runs it in its own engine.

Files next to this one:
- `ced.d.ts`: the whole API, with comments. **Read it before writing code**; use nothing that is not in it.
- `examples/panel/`: a complete panel (runs a program, filters, reloads on file changes). Start from it.
- `examples/theme/`: a complete theme. A theme needs only this one file.

## Steps

1. **Understand the request.** Decide what the user sees (a tab, a popup, a
   status bar item, a theme) and where the data comes from. Ask only if a
   choice would change the result and cannot be guessed.
2. **Create the folder** `ced-<name>` where the user asked, or in the current
   folder. Never write in Ced's own configuration folder. Copy `ced.d.ts` into
   it so that the editor completes the API.
3. **Write `extension.json`** with the fewest permissions that work (below).
4. **Write the code**, in one file, in the language the user speaks.
5. **Check it**, and fix until it prints OK:

       ced --extension check ./ced-<name>

   It reads the manifest, runs the code and draws every panel once, without
   running any program. If `ced` is not found on Windows, use
   `%LOCALAPPDATA%\Programs\Ced\ced.exe`.
6. **Offer it to the user:**

       ced --extension install ./ced-<name>

   Ced shows the permissions and **the user decides there**. Never try to go
   around that screen, and do not say it is installed before they accept.
   After a change, run it again: the new version replaces the old one.
7. **Tell the user** in a few lines what it does, which permissions it asks for
   and why. To share it, they put the folder in a public repository and others
   paste the link in the Extensions tab (puzzle piece button). Publish only if they ask.

## extension.json

```json
{
  "id": "my-ext", "name": "My extension", "version": "1.0.0", "author": "me",
  "description": "One sentence.",
  "main": "index.ts", "icon": "icon.svg",
  "permissions": { "exec": ["git"], "workspace": "read", "ui": ["panel"] },
  "modifies": ["Adds the X button to the top bar", "Runs git in the project folder"]
}
```

- `id`: a-z, 0-9 and hyphen, up to 40. `git`, `docker` and `agents` are taken.
- `permissions` and `modifies` are required. `modifies` tells the user, in plain words, everything it changes.
- `exec`: the exact programs, by name. It needs `"workspace": "read"`. `["*"]` shows a red warning: avoid it.
- `ui`: `panel`, `status`, `theme`, `language`: only those used.
- `"opens": ["db"]` (top level, needs ui `panel`, up to 10): clicking such a file opens your panel and calls `onFile(path)` instead of the editor.
- `agents: "read"`: only to read what AI agents did on this computer; `"manage"` also continues their conversations.
- `network: true`: declare it if a program it runs uses the internet.
- `icon`: an SVG, 24x24, white lines (`stroke="#ffffff"`): Ced tints it with the theme.

## What the engine has and does not have

- Plain modern JavaScript, promises and async. **No** `fetch`, `setTimeout`, `require`, `import`, DOM, or file access.
- The world is reached through `ced.exec(program, args)`: no shell, so no pipes, `&&` or `$VAR`; 120 s and 2 MB of output at most. For files or the network, run a program the user already has (`git`, `gh`, `curl`).
- Never build a program name or an option from text that came from outside. Put `--` before file names and other values when the program supports it.
- To repeat something, set `refreshMs` and `onTick` in the panel; they run only while it is open. 3000 ms or more when it runs programs.
- To keep the number on the button right while the panel is closed, set `onBackground` (and `backgroundMs`, 3000 by default): call `ced.ui.setPanelBadge(text)` there and nothing heavy. Ced shortens numbers: 1842 is shown as 1.8k.
- State lives in the module's variables and is lost when Ced closes.

## Making a good panel

- `render()` only turns the state into components; it must be fast and never run programs. Load in `onOpen`, then call `ced.ui.refresh()`.
- Prevent overlapping loads with a flag, as the example does.
- Always show the three states: loading, empty and error (with the program's own message).
- `place: 'tab'` for something to keep open next to the files; `'popup'` for quick actions.
- Use theme colors (`accent`, `dim`, `ok`, `warn`, `err`) and never fixed ones, so it fits every theme.
- Anything that deletes or cannot be undone gets `kind: 'danger'` and a `confirm` text.
- Icons, by name: plus minus check x undo rotate-ccw rotate-cw sync trash arrow-up arrow-down download git-branch git-merge git-commit history archive play stop file-text layers box alert info skip-back edit list chevron-right chevron-down log-in terminal search tag cloud-up container image shield link package cpu thermometer memory robot maximize message.
- Use an icon, not symbols such as arrows or emoji inside a text: the font may not have them.
- Limit long lists (about 300 rows) and put them in `ced.scroll(rows, 'fill')`.

## Themes

Only `extension.json`, as in `examples/theme/`, with `"ui": ["theme"]`. Eight
colors are required and the six for code are optional. The check refuses a text
that cannot be read over the background or the panel and names the color: raise
its contrast. If the user gave only a mood or one color, choose the rest: panel
slightly apart from the background, two accents that differ in hue, red for
error and yellow or orange for warning.
