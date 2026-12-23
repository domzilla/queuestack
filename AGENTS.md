# queuestack

## Project Overview
`queuestack` is a minimal, scriptable task and issue tracker optimized for agent-driven project management. Items are stored as plain Markdown files, making them human-readable, grep-friendly, and easy to integrate into any workflow.

## Tech Stack
- **Language**: Rust (stable, minimum 1.88)
- **Build**: cargo
- **Test**: cargo test
- **Linting**: clippy (pedantic)
- **Formatting**: rustfmt

## Code Quality (MANDATORY)

### Pre-commit Hook
A git pre-commit hook enforces the quality gate automatically. Install it after cloning:
```bash
./scripts/install-hooks.sh
```

The hook runs on every commit:
```bash
cargo fmt --check && cargo clippy -- -D warnings && cargo build && cargo test
```

To bypass temporarily (not recommended): `git commit --no-verify`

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

## Key Files
- Entry point: `src/main.rs`
- Library root: `src/lib.rs`
- CLI commands: `src/commands/*.rs`
- Item schema: `src/item/mod.rs`
- Config schema: `src/config/*.rs`
- TUI components: `src/tui/*.rs`
- Filter logic: `src/item/search.rs`

## Key Internal Types
- `FilterCriteria` (`item/search.rs`) — Unified filter criteria for item filtering (search, labels, category, author). Used by both CLI commands and TUI.
- `ListOptions` (`commands/list.rs`) — CLI flags for `list` command (status, sort, labels/categories mode).
- `InteractiveArgs` (`ui.rs`) — Resolves `--interactive`/`--no-interactive` flags with `is_enabled(config)` method.

## Dependencies
- `clap` + `clap_complete` - CLI argument parsing (derive) + shell completions
- `serde` + `yaml_serde` - YAML frontmatter serialization
- `toml` - Config file parsing
- `chrono` - Date/time handling
- `anyhow` - Error handling
- `walkdir` - Directory traversal
- `rand` - Random ID generation
- `owo-colors` - Colored terminal output
- `ratatui` + `crossterm` - Terminal UI (interactive selection, wizard)
- `unicode-width` - Display width calculation for CJK/emoji alignment
- `shlex` - Shell-style argument parsing for editor command

## CLI Commands
```bash
qs init                                    # Initialize project
qs new "Title" --label bug urgent --category bugs # Create item
qs new                                     # Launch wizard
qs new "Title" --no-interactive            # Create without editor
qs new "Title" -i                          # Force editor open
qs list --open --sort date                 # List items
qs list --label bug --author "John"        # Filter items
qs list --category bugs                    # Filter by category
qs list --labels                           # List all unique labels
qs list --categories                       # List all unique categories
qs list --attachments --id 260109          # List attachments for item
qs list --attachments --file queuestack/260109-*.md  # Use file path instead of ID
qs list --meta --id 260109                 # Show item metadata/frontmatter
qs search "query"                          # Search and select
qs search "bug" --full-text --no-interactive  # Full-text search
qs list --remote                           # List items on the upstream that don't exist locally
qs list --remote --closed                  # Same for closed items, plus local open ones closed on the remote
qs list --remote --templates               # Same for templates
qs list --remote --fetch                   # Fetch first (default: state of the last fetch, no network)
qs search "bug" --remote                   # Search remote items (also with --closed, --full-text, --fetch)
qs update --id 260109 --title "New Title"  # Update item
qs update --id 26 --label urgent           # Partial ID match
qs update --id 26 --remove-label urgent    # Remove label
qs update --id 26 --remove-category        # Move to queuestack root
qs update --file path/to/item.md --title X # Update by file path
qs close --id 260109                       # Archive item
qs close --file queuestack/260109-*.md     # Close by file path
qs reopen --id 260109                      # Restore item
qs reopen --file queuestack/.archive/260109-*.md  # Reopen by file path
qs attachments add --id 260109 file.png    # Add file attachment
qs attachments add --file path/to/item.md file.png  # Add by file path
qs attachments add --id 260109 https://... # Add URL attachment
qs attachments remove --id 260109 1        # Remove by index
qs setup                                   # One-time setup
qs completions zsh                         # Generate completions

# Templates
qs new "Bug Report" --as-template          # Create a template
qs new "Bug Report" --as-template --category bugs  # Template in category
qs list --templates                        # List all templates (interactive)
qs list --templates --no-interactive       # List template file paths
qs new "My Bug" --from-template "Bug Report"  # Create from template by title
qs new "My Bug" --from-template bug-report # Create from template by slug
qs new "My Bug" --from-template 260109     # Create from template by ID
qs new --from-template                     # Template selection TUI
```

### Template System

Templates are reusable item patterns with `status: template`. They live in the `.templates/` directory (configurable via `template_dir`).

**Creating templates:**
- `--as-template` flag creates a template instead of a regular item
- Templates can have labels, categories, attachments, and body content

**Using templates:**
- `--from-template [REF]` creates an item from a template
- Reference can be: ID (partial match), title (case-insensitive), or slug (from filename)
- Omitting the reference shows an interactive template selector

**Inheritance from templates:**
- Labels: Merged (template labels + CLI labels, no duplicates)
- Category: Inherited if not specified on CLI
- Attachments: File attachments are copied, URLs are added directly
- Body content: Copied from template

**Template lookup order:**
1. ID match (partial, case-insensitive)
2. Title match (case-insensitive, contains)
3. Slug match (from filename, case-insensitive)

### --file Option (Scriptability)
Commands that accept `--id` also accept `--file` as an alternative. This enables:
- Shell tab completion for file paths
- Piping file paths from other commands (e.g., `qs list | xargs -I{} qs list --meta --file {}`)
- Working with items without knowing their ID

The `--id` and `--file` options are mutually exclusive.

### Remote Items

`--remote` lists read-only copies of items in the git directory (see `storage/remote.rs`). `list --meta` and `list --attachments` accept their paths. Commands that change an item have to get it with `ItemRef::resolve_for_change`, which refuses them.

`--fetch` and an open item list (interactive `qs list`) move the remote-tracking branch, which weakens a plain `git push --force-with-lease`.

## Non-Interactive Output Format
All non-interactive outputs (`--no-interactive` flag) must be **plain, scriptable, line-separated lists**:

- **No ANSI color codes** - Output must be plain text without escape sequences
- **No headers or labels** - Just the data, one item per line
- **No explanatory messages** - Except for empty results ("No items found.", "No labels found.", "No categories found.", "No attachments.", "No templates found."). `search` fails with "No items found matching …" instead. The Mac app matches "No items found", "No labels found." and "No categories found."
- **Newline-terminated** - Every output ends with a newline for proper piping

### Output Formats by Command

| Command | Output Format |
|---------|--------------|
| `list --no-interactive` | File paths, one per line |
| `list --remote --no-interactive` | Absolute file paths, one per line |
| `search <query> --no-interactive` | Like `list`, also with `--remote` |
| `list --labels --no-interactive` | Label names, one per line |
| `list --categories --no-interactive` | Category names, one per line |
| `list --attachments --id <ID>` | Attachment names/URLs, one per line |
| `list --meta --id <ID>` | `key: value` per line (YAML-like) |

Tests for output format compliance are in `tests/output_format.rs`.

## Shell Completions
Shell completion scripts are generated statically by `clap_complete`. When adding, removing, or modifying CLI commands or arguments, users must regenerate completions by running `qs setup` again. This should be noted in release notes when CLI changes occur.

## Storage Layout
```
project-root/
├── .queuestack             # Project config (TOML)
└── queuestack/             # Item storage
    ├── .archive/       # Closed items (hidden, preserves category structure)
    │   ├── bugs/       # Archived items from bugs category
    │   │   ├── 260109-02F7K9M-fix-login-styling.md
    │   │   └── 260109-02F7K9M-fix-login-styling.attachments/
    │   │       └── 1-screenshot.png
    │   └── 260109-02F8L1P-old-task.md
    ├── .templates/     # Templates (hidden, preserves category structure)
    │   ├── bugs/       # Templates in bugs category
    │   │   └── 260109-02F7K9M-bug-report.md
    │   └── 260109-02F8L1P-feature-request.md
    ├── bugs/           # Category subdirectory
    │   ├── 260109-02F7K9M-fix-login-styling.md
    │   └── 260109-02F7K9M-fix-login-styling.attachments/
    │       ├── 1-screenshot.png
    │       └── 2-notes.md
    └── 260109-02F8L1P-add-dark-mode.md  # Uncategorized item in root
```

**Category**: Derived from folder path, NOT stored in item metadata. Moving an item to a different folder changes its category.

**Templates**: Stored in `.templates/` directory with `status: template`. Category structure mirrors the main item storage.

**Attachments**: File attachments are stored in a sibling directory named `{item-stem}.attachments/`. This prevents markdown attachments from being picked up as items.

## Item File Format
```yaml
---
id: 260109-02F7K9M
title: Fix Login Styling
author: Dominic Rodemer
created_at: 2026-01-09T12:34:56Z
status: open
labels:
  - bug
  - ui
attachments:
  - 1-screenshot.png
  - https://github.com/org/repo/issues/42
---

Description and notes go here in Markdown.
```

**Status values:** `open`, `closed`, `template`

Note: Category is NOT stored in frontmatter - it's derived from the item's folder location.

**Attachment format**: File attachments use format `{counter}-{name}.{ext}` (e.g., `1-screenshot.png`). The files are stored in a `.attachments/` sibling directory.

**Label/Category Normalization**: Non-alphanumeric characters (except `-` and `_`) in labels and categories are silently replaced with hyphens, and letters are lowercased (`My Label` → `my-label`, `level1/level2` → `level1-level2`).

## ID Generation
Default pattern `%y%m%d-%T%RRR` produces IDs like `260109-0A2B3C4`:
- `%y%m%d` - Date (YYMMDD)
- `%T` - 4-char encoded time (seconds since midnight)
- `%RRR` - 3 random chars

## Error Handling
- Use `anyhow::Result` for application errors
- Provide context with `.context("message")?`
- Colored error output via `owo-colors`

## Config System
Both global (`~/.config/queuestack/config`) and project (`.queuestack`) configs support the same 8 options.
Project values override global values when set.

| Option | Type | Default |
|--------|------|---------|
| `user_name` | `Option<String>` | None |
| `use_git_user` | `bool` | `true` |
| `editor` | `Option<String>` | None (supports shell quoting, e.g., `nvim -c ":normal G"`) |
| `interactive` | `bool` | `true` |
| `id_pattern` | `String` | `"%y%m%d-%T%RRR"` |
| `stack_dir` | `String` | `"queuestack"` |
| `archive_dir` | `String` | `".archive"` |
| `template_dir` | `String` | `".templates"` |

When adding a new config option:
1. Add the field to both `GlobalConfig` and `ProjectConfig`
2. Add resolution logic in `Config` (merged config) - project overrides global
3. Add it to `REQUIRED_FIELDS` or `OPTIONAL_FIELDS` in `config/global.rs`, and to the documented templates in `GlobalConfig::save()` and `ProjectConfig::save_with_comments()`
4. Update test harness builders in `tests/common/mod.rs`

## Style & Conventions
Follow the Rust style guide: `~/Agents/Style/rust-style-guide.md`

References:
- [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)
- [Clippy Lints](https://rust-lang.github.io/rust-clippy/)

## Changelog (MANDATORY)
**All important user facing changes** (fixes, additions, deletions, changes) must be written to CHANGELOG.md.
Changelog format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Homebrew Distribution

queuestack is distributed via Homebrew tap: `domzilla/tap`

### Release Workflow

Releases are automated via GitHub Actions (`.github/workflows/homebrew-tap.yaml` and `github-release-linux.yaml`):

1. **Bump version** in `Cargo.toml`
2. **Commit**: `git commit -am "Bump version to X.Y.Z"`
3. **Release**: `homebrew-publish` (tags and pushes)
4. **CI automatically**:
   - Builds bottles for macOS arm64 and x86_64
   - Creates GitHub release with bottles attached
   - Updates formula in `domzilla/homebrew-tap` with SHA256 hashes

### Related Repositories

| Repository | Purpose |
|------------|---------|
| `domzilla/homebrew-tap` | Homebrew tap with queuestack formula |
| Local: `/Users/dom/GIT/Homebrew/homebrew-tap` | Local checkout of tap |

### Configuration Files

| File | Purpose |
|------|---------|
| `.publish` | Config for the publish script |
| `.github/workflows/homebrew-tap.yaml` | GitHub Actions bottle build workflow |
| `.github/workflows/github-release-linux.yaml` | GitHub Actions Linux build workflow |

### GitHub Secrets Required

| Secret | Purpose |
|--------|---------|
| `HOMEBREW_TAP_TOKEN` | PAT with write access to `homebrew-tap` repo |

### Manual Formula Update

If CI fails, manually update the formula:
1. Get source SHA256: `curl -sL <tarball_url> | shasum -a 256`
2. Edit `/Users/dom/GIT/Homebrew/homebrew-tap/Formula/queuestack.rb`
3. Commit and push the tap repo
