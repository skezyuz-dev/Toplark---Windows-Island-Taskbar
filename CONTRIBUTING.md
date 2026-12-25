# Contributing

Bug reports from real Windows 11 machines help most: say your Windows version, how many displays you
have and at what scale, and what you did.

For code:

1. Run `cargo test --workspace`. It works on Windows and Linux.
2. If something looks different, put pictures in the pull request. `cargo run --release -p
   toplark-widgets --example preview -- out` draws the widgets; `toplark-shell`, `toplark-ledge` and
   `toplark-settings` have the same example.
3. If you add or update a library, run `tools/notices.sh` and commit the result. Libraries need a
   licence listed in `tools/about.toml`.

Only send what you wrote yourself or may pass on under the MIT License, and say where anything else
comes from. Do not copy text, pictures, icons, sounds or theme names from other programs, and do not
imitate one closely. By sending a contribution you agree that it is published under the MIT License.
