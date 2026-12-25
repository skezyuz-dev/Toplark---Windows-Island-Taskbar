# Security

Please report a security problem privately, with "Report a vulnerability" on this repository's
Security tab, and not in a public issue. Say what an attacker could do, how to repeat it, and which
version you used. Toplark is kept up by volunteers, so there is no promised response time. Only the
newest version gets fixes.

What is worth a look:

- the phone remote and file sharing, which listen on the local network while switched on;
- the script port `127.0.0.1:47311` and the Claude Code port `127.0.0.1:47313`, which want a token;
- the changes made to Claude Code's `settings.json`;
- anything that could leave Windows' own taskbar hidden.
