# Making it yours

Nearly everything can be changed in Settings, and most of it by right-clicking the thing itself.

## Widgets

There are 27 kinds. You can place as many as you like, also several of the same kind, and each one has
its own settings. Right-click a widget, or press Customise next to it in Settings > Widgets. "All of
them" there changes every widget at once.

| Setting | Choices |
|---|---|
| Look | Automatic, Card, No card, Outline, Solid colour, Gradient, Paper, Night, Glass, Blueprint, Postage stamp |
| Lettering | Mixed, Serif, Plain, Typewriter |
| Corners | Automatic, Square, Soft, Round |
| Colour | from the theme, a swatch, or any `#rrggbb` |
| Size | from the menu, or a slider in Settings |
| How solid | from see-through to solid |

Many kinds can also be laid out differently:

| Widget | Layouts |
|---|---|
| Date and time, Text (Style) | Almanac, Ribbon, Minimal, Mono, Stacked, In words, Blocks |
| Analog clock | Leaf, Numerals, Orbits, One hand |
| World clock | Day strips, Dials |
| Weather | Page, Big figure, Next hours |
| Batteries | Rows, Jars, Dials |
| PC stats | Graphs, Dials, Rows |
| Calendar | Month, Week, Day page |
| Record sleeve | Sleeve, Wide, Full picture |
| Visualizer | Cells, Ridge, Beads, Mirror |
| Focus timer | Line, Dial |
| Countdown | Line, Page |
| Daylight | Strip, Arc |
| Day and year | Cells, Year in dots |
| To do | List, Next one |

![Layouts](images/layouts.jpg)

![Looks](images/looks.jpg)

## Themes

Settings > Appearance has the built-in themes and an editor for your own. A theme sets the surface,
the text, the accent and an optional decoration such as snow or embers. Widgets, ledge, taskbar, Start
and Settings all follow it.

The finish is a separate choice: **Soft** has filled cards, round ends and smooth graphs, **Crisp** has thin
lines, small corners and graphs in columns. Any theme can wear either.

## Bar, ledge and the rest

- The taskbar can be a full bar or a dock, at the bottom, left or right, with the parts you choose.
- The ledge can sit against the edge or float, on three sides, with the tabs you choose in the order
  you choose.
- Alt+Tab has three styles. Every shortcut can be changed or switched off.
- The wallpaper can be a video, a picture or the built-in First Light scene, per display.

## Backing up and sharing a setup

Your setup is in `%APPDATA%\Toplark\config.json`; notes, tasks, reminders and snippets are separate files
beside it. Settings > General can save it to a file and load it
again. Look through the file before you give it to anyone: it can hold your city, calendar links and
user names.

## Adding a widget in code

1. Add the kind to `WidgetKind` in `crates/model/src/config.rs`.
2. Give it a name, an icon and, if you like, layouts in `crates/widgets/src/kinds.rs`.
3. Give it a size and call your drawing function in `crates/widgets/src/tile.rs`.
4. Run the preview: `cargo run --release -p toplark-widgets --example preview -- out`.

Looks, lettering, corners and colour come for free if you draw with the `Ink` you are handed.
