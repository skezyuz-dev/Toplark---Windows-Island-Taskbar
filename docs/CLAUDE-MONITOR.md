# The Claude monitor

Toplark watches Claude Code sessions on this PC. There is no API key and no request to Anthropic or
anyone else.

## Without connecting

Toplark reads the session logs Claude Code keeps in `.claude/projects`. It never writes there. From
them it takes the session's title, folder, model, state and token counts.

## After choosing Connect

Status becomes instant and plan limits appear. Connect edits Claude Code's `settings.json`:

- Six `http` hooks that report to `http://127.0.0.1:47313/hook`: UserPromptSubmit,
  PermissionRequest, Notification, Stop, StopFailure and SessionEnd.
- A status line command, `toplark.exe --claude-status`, only if you have no status line of your own.
  It is the only source of plan limits.

The first time, the old file is saved next to it as `settings.json.toplark-backup`. Everything else in
the file stays. Disconnect takes out exactly what Connect added.

## Safeguards

- The listener is bound to 127.0.0.1 and wants a random token, stored encrypted for your Windows
  account. The hook entries in `settings.json` hold the same token in plain text.
- Requests from web pages are refused.
- Each hook gets an empty answer straight away, which Claude Code takes as "no opinion". Toplark
  cannot approve, deny or change anything. If Toplark is closed, a hook gives up after one second.
- Hook data can contain prompts and file contents. Toplark keeps only the session, folder, model, tool
  name and status, and discards the rest.
