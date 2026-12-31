# KeXeL

A Windows spreadsheet with the classic ribbon layout, a fast multi-core calculation engine, graphics-card
totals, and AI in cells and on its own tab. It opens and saves `.xlsx`, `.xls` and `.csv`, and saves `.pdf`.

## Install

1. Download `KeXeL_<version>_x64-setup.exe` from the [latest release](https://github.com/kenrunio/KeXeL/releases/latest).
2. Run it. It installs for your own Windows account, so it does not ask for an administrator.
3. Windows may say "Windows protected your PC", because the installer is not signed. Choose **More info**, then **Run anyway**.

KeXeL then appears on the Start menu and the desktop, and under **Open with** for `.xlsx` and `.xls` files. To
make it the default for those files, right-click a workbook, choose **Open with**, **Choose another app**,
**KeXeL**, **Always**. To remove it, use **Settings**, **Apps**, **Installed apps**.

It needs:

- Windows 10 or 11, 64-bit, on a processor from about 2013 or later (one with AVX2).
- Microsoft's WebView2, which Windows 11 has; on Windows 10 the installer fetches it if it is missing.
- For the AI features only: [Claude Code](https://claude.com/claude-code) or OpenAI's Codex on the same computer, signed in with your own account. KeXeL holds no keys and has no account of its own.

## Newer versions

Once a week KeXeL asks GitHub whether a newer version is out and, if so, offers to install it. It does not ask
in the first week after you first start it, and you can switch this off in **File**, **Preferences**, **General**,
where **Check now** looks straight away. Only the question "what is the latest release?" is sent; nothing about
you or your workbooks.

## What goes on the web

Nothing, unless you ask: the weekly version question above, the web functions (`IMPORTDATA`, `STOCKHISTORY`
and the like, which fetch the addresses you give them, and ask first in a workbook opened from a file), and
AI instructions, which go through the Claude or Codex program on your computer.

KeXeL is an independent project. It is not made by, affiliated with or endorsed by Microsoft or Google. Excel is
a trademark of Microsoft; Google Sheets is a trademark of Google. Licence: [MIT](LICENSE).

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org). (Applied for; until it is granted the installer is not signed.)

- The installer is built on GitHub from the code in this repository, by the
  [Build installer](https://github.com/kenrunio/KeXeL/actions/workflows/build.yml) workflow.
- Committers, reviewers and approvers: [kenrunio](https://github.com/kenrunio), the project's owner.
- Privacy: see "Newer versions" and "What goes on the web" above. Apart from the weekly question to GitHub about the latest
  release, which can be switched off, the program transfers nothing unless the user asks.

## For developers

- Tools: [Rust](https://rustup.rs) (stable, MSVC), and Node.js for the installer. Some comparison scripts in `tools/` need Python and a copy of Excel.
- `crates/engine` calculation, formulas and the workbook; `crates/gpu` the graphics card; `crates/files` xlsx, xls and csv; `crates/app` the window (`ui/` is plain HTML, CSS and JavaScript).
- Install file: `npx --yes @tauri-apps/cli@2 build` in `crates/app` makes `release/bundle/nsis/KeXeL_<version>_x64-setup.exe` in the build folder (it installs for the current user, no admin needed).
- Build: `cargo build --release -p kexel --bin kexel`. Set `CARGO_TARGET_DIR` to build somewhere other than `target/`.
- Test: `cargo test --workspace`. `node --experimental-websocket tools/drive_window.mjs <program> <folder>` drives the real window.
- Compare with Excel: `python tools/ask_excel.py` (answers), `python tools/excel_speed.py arith balance ...` (speed), against `cargo run --release -p gpu --example speed`.
- Releasing: raise `version` in `crates/app/Cargo.toml` and `crates/app/tauri.conf.json` together, run the Build installer workflow on GitHub (so the program carries no path from anyone's computer), and attach the install file it makes to a GitHub release tagged `v<version>`. The weekly check (`src/update.rs`, `ui/update.js`) offers whatever the latest release holds.
- Page only, in a browser: `cargo run -p kexel --example dev`, then http://localhost:8791.

Files: `.xlsx`, `.xls` (Excel 97 to 2003) and `.csv` open and save; `.pdf` saves. In `.xlsx`, charts Excel has are real Excel charts and the rest go in as pictures. `.xls` opens with its charts, but saving as `.xls` cannot keep charts, mini charts, LET and LAMBDA formulas or { } instructions; the program says so first.

Charts: 76 kinds, in `ui/charts.js`, and mini charts inside cells. Printing and PDF (`ui/print.js`) use the screen's own painter.

Checking against Excel: `tools/excel_xls.py`, `tools/excel_charts.py`, and `tools/drive_window.mjs` for the real window.

Preferences (`ui/prefs.js`, `src/prefs.rs`) are kept in `%APPDATA%/KeXeL/settings.json`; the test server has its own file. R1C1 (`ui/rc.js`) is only how names are shown and typed: the engine always works in A1. `node tools/rc_check.mjs` compares it with Excel's own answers.

Shortcuts (`ui/keys.js`): Excel's Alt letters, and a quick access toolbar as Alt+1 onwards (`QUICK` in `ui/ribbon.js`). `drive_window.mjs <program> <folder> keys` tries them in the real window.

Page Layout (`ui/pagesetup.js`, `src/setup.rs`, `files/src/page.rs`): margins, orientation, paper, print area, breaks, titles that repeat, fit to pages, header and footer, and right-to-left sheets for Hebrew. All of it saves in `.xlsx`; in `.xls` only right-to-left does so far.

Grouping and Subtotal (`ui/outline.js`): rows and columns, up to 7 levels, with the + and − buttons and level numbers beside the headings.

Filters (`ui/filters.js`, `src/filters.rs`): ticked values, text, number and date conditions, Top 10, above or below average, and fill or text colour. Excel reads them back as its own filters. A filter for "no fill" works here but is not saved.

Comments (`ui/comments.js`, `src/talk.rs`, `files/src/threads.rs`): threads with replies, resolved or open, saved as Excel 365 comments (older Excel shows the text as a note). A cell has a comment or a note, not both. The name on them is set in Preferences; empty means the name Office uses.

Saving as you go (`src/history.rs`, `ui/history.js`): a workbook with an `.xlsx` file is saved into it a few seconds after each change ("Save as I work" in Preferences, on). Keeping earlier versions is off unless turned on in Preferences; then whole `.xlsx` copies go in `%APPDATA%/KeXeL/Versions`, one folder per workbook, thinned as they age and capped at 500 MB a workbook and 2 GB in all. File, Version history opens them. Workbooks never saved are kept there for 30 days.

Drop-down lists and tick boxes (`src/choices.rs`, `ui/choices.js`): saved as Excel's data validation lists, tick boxes as TRUE/FALSE lists.

From Google Sheets:
- REGEXMATCH, REGEXEXTRACT, REGEXREPLACE (and Excel's REGEXTEST), SPLIT and JOIN.
- QUERY (`engine/src/funcs/query.rs`): select, where, group by, order by, limit, offset and label. Pivot and format are not yet.
- SPARKLINE in a cell: line, column, bar and win/loss.
- Web data (`engine/src/web.rs`, `src/web.rs`, `ui/web.js`): IMPORTDATA, IMPORTHTML, IMPORTXML, and prices from Yahoo Finance through GOOGLEFINANCE and Excel's STOCKHISTORY. Pages are fetched in the background with Windows' curl, http and https only. A workbook opened from a file asks before it reaches any site. Excel shows #NAME? for the Google-only ones but keeps the last values.
- Alternating colours (Home, Styles): kept as conditional formatting, written as Excel's ROW() and MOD() rules.
- Named functions (Formulas, Defined names): names holding a LAMBDA, as Excel keeps them.
- Protected ranges (Review, Protect) (`src/protect.rs`): changes to them are refused. In `.xlsx` they are Excel's protectedRanges, which Excel enforces only once the sheet itself is protected.

Ribbon pictures are our own drawings in `ui/icons.js`, in the manner of current Office (thin grey outlines, one coloured part), not copies of Excel's.

Excel add-ins cannot run here. Formulas from data add-ins such as FactSet keep the last figure Excel left (`SUPPLIED` in `ast.rs`).

OpenAI: Codex is looked for on the PATH, then inside the ChatGPT desktop app (`%LOCALAPPDATA%/OpenAI/Codex/bin`, newest copy).

Not built yet: pivot tables, macros, entry rules other than drop-down lists, table references such as `Table1[Price]`, maps, 3-D charts, and recovery after a power cut.
