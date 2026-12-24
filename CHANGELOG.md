# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.6.0] - 2026-12-24

### Added
- Added `list --remote` and `search --remote`, which show items that were pushed by others, but not pulled yet. With `--closed`, they also show items that were closed on the remote, but are still open locally.
- Added `--fetch` to update the remote items first, without ever asking for credentials. Run `qs setup` again to complete the new options in your shell.
- Added items that aren't pulled yet to interactive lists and `search`, and a mark for local items that were closed on the remote.
- Added the `r` key and an update every minute to the item list, which reload local and remote items.

### Changed
- Made `close` and `reopen` refuse templates and items outside of the project.
- Disallowed categories with the name of the archive or template directory.
- Removed the quotes around IDs and dates in item files.
- Raised the minimum Rust version for building from source to 1.88.

### Fixed
- Fixed changing the title separating an item from its attachments.
- Fixed changing the category of a closed item or template moving it to the open items.
- Fixed items with a custom `id_pattern` or a renamed file not being found by ID.
- Fixed templates whose slug is a single word not being found by `--from-template`.
- Fixed an empty `--id` matching the only item of a project.
- Fixed moving or creating an item and adding an attachment overwriting existing files.
- Fixed items ending up in the archive with an open status if their file couldn't be written.
- Fixed saving an item removing fields that queuestack doesn't know.
- Fixed `qs setup` breaking configs whose values contain quotes, and saving the user name removing the comments.
- Fixed global configs that contain both the old and the new name of the ID pattern failing to load.
- Fixed editing an item in the TUI not renaming the file, removing attachments, normalizing labels and categories, or skipping the editor with `Ctrl+Alt+S`.
- Fixed editing an item in the TUI discarding changes made to the file in the meantime.
- Fixed the wizard dropping the labels and file attachments of a template, and attachments that were typed but not confirmed with `Enter`.
- Fixed `qs new --no-interactive` opening the wizard or asking for a name.
- Fixed `list` only finding labels and categories in their exact spelling, and ignoring its filters with `--templates`.
- Fixed `update --remove-label` not removing labels that were written by hand.
- Fixed removing an attachment deleting files outside of the item's attachment directory.
- Fixed an attachment that couldn't be copied discarding the ones added before it and all other changes.
- Fixed repeated labels being added more than once.
- Fixed long lists and long text in input fields not scrolling in parts of the TUI.
- Fixed an empty `$VISUAL` or `$EDITOR` being used as the editor.
- Fixed `Ctrl+C` not working everywhere in the TUI.
- Fixed `qs list` crashing if its output was closed early, like by `head`.
- Fixed bash completions suggesting placeholders like `<QUERY>`. Run `qs setup` again to update them.

## [0.5.7] - 2026-02-20

### Changed
- `list --labels --no-interactive` and `list --categories --no-interactive` now output plain names, one per line, with no count suffix. Uncategorized items are omitted from the categories list.

## [0.5.6] - 2026-02-04

### Fixed
- Markdown files inside `.attachments/` directories no longer appear as items in `qs list`.

## [0.5.5] - 2026-02-01

### Fixed
- The Linux release workflow now uploads the tarball under its stable filename.

## [0.5.4] - 2026-02-01

### Changed
- The Linux release tarball uses a stable, version-agnostic filename for predictable download URLs.

## [0.5.3] - 2026-02-01

### Fixed
- TUI delete falls back to `git rm` (or permanent delete) on Linux, where the `trash` command is unavailable.

## [0.5.2] - 2026-02-01

### Added
- Linux/WSL support with prebuilt x86_64 binaries published in GitHub releases.

## [0.5.1] - 2026-02-01

### Fixed
- TUI delete now also trashes the item's `.attachments/` directory.

## [0.5.0] - 2026-02-01

### Changed
- Attachments are now stored in a sibling `.attachments/` directory next to the item, with simplified `{counter}-{name}.{ext}` filenames.

## [0.4.1] - 2026-01-22

### Changed
- Global config moved to the XDG path `~/.config/queuestack/config`.

## [0.4.0] - 2026-01-18

### Changed
- Renamed the project from qstack to queuestack. The CLI command is now `qs`.

## [0.3.0] - 2026-01-17

### Added
- Ctrl+Alt+S shortcut to save the wizard without opening the editor.

### Changed
- Redesigned the wizard with a two-panel layout and Tab navigation.
- The Content step is gone; the wizard now opens an external editor instead.
- Selection and status info is integrated into widget titles, and unfocused widget content is muted.

### Fixed
- Editor configuration now respects shell-quoted arguments.

## [0.2.0] - 2026-01-16

### Added
- Template system for reusable item patterns, with slug lookup and attachment inheritance.
- Config validation and auto-update during the setup command.

## [0.1.3] - 2026-01-14

### Added
- Option+Arrow word navigation in the content editor.
- Item ID is shown in the wizard header when editing.
- Paste (CMD+V) support across all TUI text inputs.

### Fixed
- Several content editor improvements: disabled vim-style modal editing and enabled soft line wrap.

## [0.1.2] - 2026-01-14

### Added
- GitHub Actions workflow for Homebrew bottle builds, plus installation documentation.

### Fixed
- Corrected bottle filename format and tags for macOS builds.

## [0.1.0] - 2026-01-14

### Added
- Initial CLI release with `new`, `list`, `update`, `close`, and `search` commands.
- Interactive TUI wizard for creating items, built on ratatui.
- File and URL attachments, labels, and categories for organizing items.
- Interactive selection mode in `list`, with filter overlay and action menu popup.
- Shell autocompletion for bash, zsh, and fish.
- Global and project-level configuration system, plus git integration for tracking item changes.
- Full UTF-8 support with proper CJK and emoji column alignment.
- `--file` option as an alternative to `--id` for item operations.

### Changed
- Labels and categories are normalized to lowercase with hyphens.
- Category is derived from the item's path rather than stored in frontmatter.
- Output format simplified to plain lists and TUI columns.

### Fixed
- Column alignment uses display width to handle CJK characters and emoji correctly.
- Selection state is preserved when cloning a `SelectList`.
- The `--closed` flag is now honored in labels/categories modes.
- Git commands are skipped for untracked or ignored files.
- Cancelling a selection with ESC exits silently.

[Unreleased]: https://github.com/domzilla/queuestack/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/domzilla/queuestack/compare/v0.5.7...v0.6.0
[0.5.7]: https://github.com/domzilla/queuestack/compare/v0.5.6...v0.5.7
[0.5.6]: https://github.com/domzilla/queuestack/compare/v0.5.5...v0.5.6
[0.5.5]: https://github.com/domzilla/queuestack/compare/v0.5.4...v0.5.5
[0.5.4]: https://github.com/domzilla/queuestack/compare/v0.5.3...v0.5.4
[0.5.3]: https://github.com/domzilla/queuestack/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/domzilla/queuestack/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/domzilla/queuestack/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/domzilla/queuestack/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/domzilla/queuestack/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/domzilla/queuestack/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/domzilla/queuestack/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/domzilla/queuestack/compare/v0.1.3...v0.2.0
[0.1.3]: https://github.com/domzilla/queuestack/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/domzilla/queuestack/compare/v0.1.0...v0.1.2
[0.1.0]: https://github.com/domzilla/queuestack/releases/tag/v0.1.0
