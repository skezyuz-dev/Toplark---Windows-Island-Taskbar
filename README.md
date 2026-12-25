# Toplark

A fast desktop for Windows 11 that you can shape the way you like: taskbar, Start, widgets, a pull-down
bar at the top of the screen, and live wallpaper. Written in Rust, free, and open source under the MIT
License.

![The whole desktop: widgets, the ledge open on music at the top, and the taskbar at the bottom](docs/images/desktop.jpg)

> **Early version.** Toplark passes its automated tests, and its main features were tried in the running
> program under Wine. It has had little or no testing on real Windows 11 PCs. Please report what breaks.

The pictures here are drawn by Toplark's own code, with sample data.

## The taskbar

Your apps, the clock, music, and live processor, graphics and memory figures. Add weather and battery, keep it
at the edge or let it float, and put it at the bottom or on a side. It is off until you switch it on. Windows' own
taskbar hides while it runs and returns when you quit.

![The same taskbar in five themes](docs/images/taskbar.jpg)

## The ledge

A small bar at the edge of the screen that unfolds under the pointer. Slide the dial to change page.

![Nine pages of the ledge: music, controls, widgets, clipboard, shelf, performance, notifications, coding sessions and phone remote](docs/images/ledge.jpg)

There are more pages, such as reminders, calls and agents. Choose which ones you want, and their order.

## Widgets

27 kinds, which stay on the desktop behind your apps. Each one has its own look, lettering, corners, colour,
size and, for many, layout. [See them all](docs/CUSTOMISE.md).

![Widgets in many looks: gradient, paper, stamp, blueprint, glass, outline and solid colours](docs/images/widgets.jpg)

## Phone remote

Scan a code and your phone's browser becomes a pointer, keyboard, sound control, app launcher and slide remote.
There is nothing to install on the phone. It works on your own network only, and each phone has to be allowed on
the PC first.

![Five pages of the phone remote: pointer, sound, open, remotes and computer](docs/images/phone.jpg)

You can also send files both ways between the shelf and a phone.

## Start, search and Alt+Tab

| Start | Command palette |
|---|---|
| ![Start, with pinned apps, recent files and the app list](docs/images/start.jpg) | ![The command palette](docs/images/palette.jpg) |

Alt+Tab comes in three styles: ring, fan and flip.

![The three Alt+Tab styles](docs/images/alttab.jpg)

## Themes

16 themes, an editor for your own, and two finishes for all of them: Soft, with filled cards and round
ends, and Crisp, with thin lines and small corners.

![The desktop in six themes](docs/images/themes.jpg)

Everything is changed in one place:

![Settings, open on the themes](docs/images/settings.jpg)

## And also

- **First Light**, a wallpaper that moves slowly, or your own video or picture.
- **Screenshots, screen recording and a colour picker.**
- **A script API** on your own PC, so your tools can show notices and progress.

Toplark draws with its own small renderer, has no web view, and sleeps when nothing on screen moves.

## Install

There is no signed installer yet. Build it, then start `toplark.exe`; it needs no administrator rights.

On Windows, with [Rust](https://rustup.rs) and the MSVC build tools:

```
cargo build --release -p toplark
```

The program is then `target\release\toplark.exe`. [PRIVACY.md](PRIVACY.md) says how to remove it completely.

From Linux: install `mingw-w64`, run `rustup target add x86_64-pc-windows-gnu`, and add
`--target x86_64-pc-windows-gnu`.

If you pass the program on, include `LICENSE` and `THIRD-PARTY-NOTICES.txt`.

## Shortcuts

| Keys | Action |
|---|---|
| Ctrl+Alt+Space | Command palette |
| Ctrl+Alt+L | Show or hide the ledge |
| Ctrl+Alt+V | Clipboard history |
| Ctrl+Alt+C | Colour picker |
| Ctrl+Alt+M | Microphone on or off |

Change them in Settings, under Shortcuts.

## Start options

| Option | Effect |
|---|---|
| `--settings` | Opens Settings |
| `--demo` | Sample data; reads and changes nothing real |
| `--safe` | Ledge only, for when something misbehaves |
| `--quit` | Closes the running Toplark |

If Windows' taskbar ever stays hidden, start Toplark once and quit it, or restart Explorer.

## Coding sessions

Toplark can show your Claude Code and Codex sessions: which are working, which wait for you and which are done, and
for Claude Code today's tokens. It only watches. It has no API key, sends nothing off your PC, and never answers for
you. See [docs/CLAUDE-MONITOR.md](docs/CLAUDE-MONITOR.md).

## Privacy

There is no account and nothing is reported to anyone. Features that need the internet contact their
service only once you set them up. [PRIVACY.md](PRIVACY.md) lists each one and what it is sent.

## Data from others

- Weather and air quality: [Weather data by Open-Meteo.com](https://open-meteo.com/), under
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Toplark uses its free service, which is
  for [non-commercial use](https://open-meteo.com/en/terms). If you use Toplark at work or sell
  something based on it, you need your own arrangement with Open-Meteo. Air quality comes from the CAMS
  ENSEMBLE forecasts of the Copernicus Atmosphere Monitoring Service, city names from
  [GeoNames](https://www.geonames.org).
- Exchange rates: [Frankfurter](https://frankfurter.dev). Lyrics: [LRCLIB](https://lrclib.net), shown
  while you listen and kept in a small cache; the words belong to their writers and publishers.

## Working on it

`cargo test --workspace` runs on Windows and Linux. The drawing code does not need Windows, so
`cargo run --release -p toplark-widgets --example preview -- out` writes pictures of the widgets on any
system. `cargo run --release -p toplark --example readme -- out` draws the scenes used on this page.
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) shows how the parts fit together, and
[CONTRIBUTING.md](CONTRIBUTING.md) what to send.

## Licence and credits

Toplark is under the [MIT License](LICENSE). The icons were drawn for it. The
fonts (Onest, Inter, JetBrains Mono, Fraunces), the night light format (nightlight-cli by Nathan Babcock) and the Rust libraries have their
own licences, all in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Much of the code, text and artwork was made with the help of an AI model.

## Not affiliated

The idea of putting these tools together in one app was inspired by NotchPixel. Toplark is an
independent project with its own code, artwork and design. It is not affiliated with, endorsed by or
sponsored by NotchPixel, Microsoft, Anthropic, OpenAI, Twitch, GitHub or any other company named here. Windows
is a trademark of the Microsoft group of companies; Claude is a trademark of Anthropic; Codex is a product of OpenAI. All names belong
to their owners and are used only to say what Toplark works with.
