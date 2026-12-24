# queuestack

Minimal, scriptable task and issue tracker (`qs`), optimized for agents. Items are plain Markdown files.

User documentation (commands, storage format, config) is in `README.md`. Keep it in sync with the code.

## Guides (MANDATORY)
Read in full before touching the matching code:
- Rust style (`.rs`): `~/Agents/Style/rust-style-guide.md`

## Quality Gate (MANDATORY)
```bash
cargo fmt --check && cargo clippy -- -D warnings && cargo build && cargo test
```
Also runs as pre-commit hook, installed by `./scripts/install-hooks.sh`.

## Testing (MANDATORY)
Automated tests go through `TestEnv` (`tests/common/mod.rs`), which redirects both the project and the global config to temp dirs.

**NEVER** test with real `qs` items or the user's global config when running the binary (CLI or TUI):
- Use the dev build, `target/debug/qs`. The installed `qs` is only for tracking this repo's own items.
- Create scratch projects with `qs init` in a temp dir, outside of any repo. `qs` searches parent directories for a `.queuestack` file, so in a subdirectory of a real project it changes that project's items.
- Always set `HOME` to a temp dir, for that command only. Otherwise `qs` reads the user's `~/.config/queuestack/config`, and `qs setup` rewrites it along with the installed shell completions.
  ```bash
  QS="$PWD/target/debug/qs"
  DIR=$(mktemp -d)
  mkdir -p "$DIR/home/.config/queuestack" "$DIR/project"
  echo 'user_name = "Test"' > "$DIR/home/.config/queuestack/config"
  cd "$DIR/project" && HOME="$DIR/home" "$QS" init
  ```
- If a test needs a git remote, use a local bare repo in the temp dir, never a real remote.
- Afterwards, end any `tmux` sessions you started and remove the temp dirs.

## Rules
- **Non-interactive output is an API**: plain, newline-terminated data, one entry per line. No colors, headers or messages, except for the empty results in `constants.rs`. Scripts and the Mac app (separate project) parse it, along with the mirror paths of remote items.
- **Category is never stored in the frontmatter**, it is derived from the item's folder.
- **`--id` and `--file`**: commands that accept one also accept the other, mutually exclusive.
- **Remote items are read-only**: commands that change an item have to get it with `ItemRef::resolve_for_change`, which refuses them.
- **New config options** go in both `GlobalConfig` and `ProjectConfig`, resolved in `Config` (project overrides global). Also add them to `REQUIRED_FIELDS` or `OPTIONAL_FIELDS` and to the config templates in `GlobalConfig::save()` and `ProjectConfig::save_with_comments()`.

## Changelog (MANDATORY)
All important user-facing changes must be written to `CHANGELOG.md`. If CLI commands or arguments change, mention that `qs setup` has to be run again to update the shell completions.

## Release
1. Bump the version in `Cargo.toml` and commit: `Bump version to X.Y.Z`
2. Push `master` to both remotes (`origin` and `github.com`), then run `publish`. It tags and pushes the tag, CI then builds the GitHub release and updates the formula in `domzilla/homebrew-tap`.

If CI fails to update the formula, do it manually in the local checkout of the tap: `/Users/dom/GIT/Homebrew/homebrew-tap/Formula/queuestack.rb`
