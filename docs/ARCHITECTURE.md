# How Toplark is put together

```
win ─┐ Update                    Event ┌─ ledge, shell, widgets, settings   (Scenes)
     ├────────► app: State+Config ─────┤
services ┘ ◄──────── Action ◄──────────┘
```

| crate | job | platforms |
|---|---|---|
| `gfx` | CPU renderer in logical pixels: shapes, text, icons, glass, springs | all |
| `model` | the contract: `State`, `Update`, `Action`, `Config`, `Theme`, `Scene`; demo data | all |
| `ui` | shared look: surfaces, particles, sliders, text field, number formatting | all |
| `ledge` `shell` `widgets` `settings` | scenes: pure functions of state + their own animation | all |
| `services` | storage, reminders, weather, lyrics, search, phone pages, scripts, agents | all |
| `win` | Windows APIs: media, sound, stats, windows, tray, clipboard, frame events | Windows |
| `app` | windows on screen, input, taskbar replacement, wallpaper, message loop | Windows |

Rules
* Only `win` and `app` may use the `windows` crate. Scenes never do I/O; they return `Action`s.
* Scenes are drawn in logical pixels and never look at DPI.
* No drawing at idle (small background checks still run): `update` returns `Redraw::Idle` whenever nothing moves.
* Colours come from `cx.theme` (check Ink, Field Paper and Clear Prism), backgrounds from
  `toplark_ui::paint_surface`, accents from `toplark_ui::accent`.
* Anything that uses the network is off until the user sets it up.
