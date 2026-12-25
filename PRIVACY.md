# Privacy

Toplark has no account and no telemetry. Nobody who works on it receives anything from your PC.

## Kept on your PC

In `%APPDATA%\Toplark`: settings, tasks, notes, reminders, snippets, the clipboard history, the shelf's
list of files, the time you spend in each app, the place you chose for the weather, allowed phones, the
order of your apps, and the words of up to 600 songs if you use lyrics. The clipboard history is
encrypted for your Windows account; the rest is plain files.

To remove everything:

1. In Settings, turn off "Open when I sign in" and, under Coding sessions, choose Disconnect if you
   had connected Claude Code.
2. Quit Toplark and delete that folder.
3. If you had connected Claude Code, delete `settings.json.toplark-backup` in its `.claude` folder.

## Sent to others

Each of these happens only after you set up or use the feature. The service sees your IP address, as
any website does.

| Feature | Service | What it is sent |
|---|---|---|
| Weather, air quality | [Open-Meteo](https://open-meteo.com/en/terms) | the city you typed, then its coordinates |
| Currency | [Frankfurter](https://frankfurter.dev) | nothing about you; it asks for the day's rates |
| Synced lyrics | [LRCLIB](https://lrclib.net) | title, artist, album and length of the song |
| GitHub widget | [GitHub](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement) | the user name you typed |
| Twitch chat | [Twitch](https://www.twitch.tv/p/legal/privacy-notice/) | the channel name; you read along without signing in |
| Calendar links | the address you add | a request for the calendar |
| Ping | the address you add, or 1.1.1.1 (Cloudflare) if you add none | a connection is opened and closed |
| Site watch | the address you add | a page request |
| Websites tab | the site you click; YouTube, Spotify and Wikipedia are there to begin with | your own browser opens it in a small window, with your usual cookies |
| Web search from Start | Google, in your browser | the words you search for, when you choose that entry |

The phone remote and file sharing work inside your own network. They are off until you start them, and
the connection is not encrypted, so use them only on networks you trust.

## Coding sessions

Toplark reads the session files that Claude Code (`.claude/projects`) and Codex (`.codex/sessions`) keep
on your PC, if you have them. It shows each session's title, which can be the start of your last request,
its folder and its state. What it reads stays on your PC. Each has its own switch in Settings, under
Coding sessions and under Agents & scripts. More in [docs/CLAUDE-MONITOR.md](docs/CLAUDE-MONITOR.md).
