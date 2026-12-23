# queuestack Architecture

This document describes the internal architecture of queuestack, a minimal task and issue tracker designed for scriptability and agent-driven workflows.

## Design Principles

1. **Plain text first** — Items are Markdown files that can be read, edited, and searched with standard Unix tools
2. **Scriptable** — `new`, `list` and `search` work non-interactively via `--no-interactive` flag, the other commands never ask; items can be identified by `--id` or `--file` for shell completion and piping
3. **Git-aware** — File operations use `git mv` when available to preserve history
4. **Layered configuration** — Project settings override global defaults
5. **Minimal dependencies** — Only what's necessary for the task

## High-Level Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                         CLI Layer                               │
│                      (src/main.rs)                              │
│  ┌──────────────────────────────────────────────────────────┐   │
│  │  clap derive API: Commands → Subcommands → Args          │   │
│  └──────────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                      Command Layer                              │
│                   (src/commands/*.rs)                           │
│  ┌─────┐ ┌─────┐ ┌──────┐ ┌────────┐ ┌──────┐ ┌───────┐ ┌──────┐│
│  │init │ │ new │ │ list │ │ search │ │update│ │ close │ │attach││
│  └─────┘ └─────┘ └──────┘ └────────┘ └──────┘ └───────┘ └──────┘│
└─────────────────────────────────────────────────────────────────┘
                              │
              ┌───────────────┼───────────────┐
              ▼               ▼               ▼
┌─────────────────┐ ┌─────────────────┐ ┌─────────────────┐
│   Config Layer  │ │   Item Layer    │ │  Storage Layer  │
│ (src/config/)   │ │  (src/item/)    │ │ (src/storage/)  │
│                 │ │                 │ │                 │
│ • GlobalConfig  │ │ • Frontmatter   │ │ • walk_items()  │
│ • ProjectConfig │ │ • Item          │ │ • find_by_id()  │
│ • Config (merged)│ │ • parser       │ │ • create_item() │
│                 │ │ • search        │ │ • archive_item()│
│                 │ │ • slug          │ │ • Attachments   │
└─────────────────┘ └─────────────────┘ └─────────────────┘
              │               │               │
              └───────────────┼───────────────┘
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                      Core Services                              │
│  ┌──────────────┐ ┌──────────────┐ ┌──────────────┐             │
│  │  ID Generator│ │ Git Integration│ │    Editor  │             │
│  │  (src/id/)   │ │ (storage/git) │ │ (src/editor) │             │
│  └──────────────┘ └──────────────┘ └──────────────┘             │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                         TUI Layer                               │
│                       (src/tui/)                                │
│  ┌──────────────────┐  ┌──────────────────────────────────────┐ │
│  │     Screens      │  │              Widgets                 │ │
│  │ • select         │  │ • TextInput    • SelectList          │ │
│  │ • item_actions   │  │ • MultiSelect  • ActionMenu          │ │
│  │ • confirm        │  │ • FilterOverlay                      │ │
│  │ • wizard         │  │                                      │ │
│  └──────────────────┘  └──────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────┘
```

## Module Breakdown

### Entry Point (`src/main.rs`)

The CLI entry point uses clap's derive API to define commands and arguments. Each command maps to a function in `src/commands/`.

```rust
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Init,
    New(NewArgs),
    List { ... },
    // ...
}
```

### Library Root (`src/lib.rs`)

Exports the public API for use by commands and tests:

```rust
pub mod commands;
pub mod config;
pub mod constants;
pub mod editor;
pub mod id;
pub mod item;
pub mod storage;
pub mod tui;
pub mod ui;
```

### Item Module (`src/item/`)

The core data model representing a task or issue.

#### `mod.rs` — Item and Frontmatter

```rust
pub struct Frontmatter {
    pub id: String,
    pub title: String,
    pub author: String,
    pub created_at: DateTime<Utc>,
    pub status: Status,
    pub labels: Vec<String>,
    pub attachments: Vec<String>,
    pub extra: String, // Unknown fields as text, kept when the item is saved
}

pub struct Item {
    pub frontmatter: Frontmatter,
    pub body: String,
    pub path: Option<PathBuf>,
}
```

Key methods:
- `Item::load(path)` — Parse from disk
- `Item::save(path)` — Serialize to disk
- `Item::filename()` — Generate `{id}-{slug}.md`

#### `parser.rs` — YAML Frontmatter

Handles parsing and serializing Markdown files with YAML frontmatter:

```
---
id: 260109-0A2B3C4
title: Fix Login Bug
...
---

Body content here.
```

Uses `yaml_serde` for YAML (de)serialization.

#### `search.rs` — Search and Filter (Single Source of Truth)

This module provides unified filtering logic used by both CLI commands and TUI.

**FilterCriteria** — Unified filter criteria:

```rust
pub struct FilterCriteria {
    pub search: String,           // Text search query
    pub labels: Vec<String>,      // Labels to filter by (OR logic)
    pub category: Option<String>, // Category filter
    pub author: Option<String>,   // Author filter
}
```

**Core filtering function:**

```rust
pub fn matches_filter(item: &Item, criteria: &FilterCriteria, item_category: Option<&str>) -> bool
```

Labels and categories are normalized on both sides before they're compared.

**Simple query matching** (for search command):

```rust
pub fn matches_query(item: &Item, query: &str, full_text: bool) -> bool
```

#### `slug.rs` — Title Slugification

Converts titles to URL-safe filenames: `"Fix Login Bug"` → `"fix-login-bug"`

### Config Module (`src/config/`)

Two-tier configuration with project overriding global.

#### Resolution Order

For each setting, the system checks:
1. Project config (`.queuestack`)
2. Global config (`~/.config/queuestack/config`)
3. Default value

```rust
pub struct Config {
    global: GlobalConfig,
    project: ProjectConfig,
    project_root: PathBuf,
}

impl Config {
    pub fn id_pattern(&self) -> &str {
        self.project.id_pattern
            .as_deref()
            .unwrap_or(&self.global.id_pattern)
    }
}
```

#### Configuration Options

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `user_name` | `Option<String>` | None | Author for new items |
| `use_git_user` | `bool` | `true` | Fall back to git config |
| `editor` | `Option<String>` | `$EDITOR` | Editor command |
| `interactive` | `bool` | `true` | TUI by default |
| `id_pattern` | `String` | `%y%m%d-%T%RRR` | ID format |
| `stack_dir` | `String` | `queuestack` | Item directory |
| `archive_dir` | `String` | `.archive` | Archive subdirectory |
| `template_dir` | `String` | `.templates` | Template subdirectory |

### Storage Module (`src/storage/`)

File system operations for items.

#### `mod.rs` — Core Operations

```rust
// Walking items
pub fn walk_items(config: &Config) -> impl Iterator<Item = PathBuf>
pub fn walk_archived(config: &Config) -> impl Iterator<Item = PathBuf>
pub fn walk_templates(config: &Config) -> impl Iterator<Item = PathBuf>
pub fn walk_all(config: &Config) -> impl Iterator<Item = PathBuf>

// Category derivation
pub fn derive_category(config: &Config, path: &Path) -> Option<String>
pub fn item_category(config: &Config, item: &Item) -> Option<String>

// CRUD operations, returning the new path and warnings
pub fn create_item(config: &Config, item: &Item, category: Option<&str>) -> Result<PathBuf>
pub fn update_item(config: &Config, path: &Path, item: &Item, category: Option<&str>) -> Result<...>
pub fn archive_item(config: &Config, path: &Path, item: &Item) -> Result<...>
pub fn unarchive_item(config: &Config, path: &Path, item: &Item) -> Result<...>

// Template operations
pub fn find_template(config: &Config, reference: &str) -> Result<Item>

// Internal helper (shared by update/archive/unarchive)
fn move_and_save(config: &Config, item: &Item, from: &Path, to: &Path) -> Result<Vec<String>>
```

The private `Location` enum (`Stack`, `Archive`, `Templates`) knows the directories items live in. Changing the category keeps an item in its location. Moving an item takes its attachments along and never replaces an existing file.

Uses `walkdir` crate for recursive directory traversal with depth limits.

#### Template Lookup

`find_template()` searches for templates using this priority order:

1. **ID match** — Partial, case-insensitive (e.g., `260109` matches `260109-0A2B3C4`)
2. **Title match** — Case-insensitive substring (e.g., `bug report` matches `Bug Report Template`)
3. **Slug match** — Extracted from filename, case-insensitive (e.g., `bug-report` matches `260109-0A2B3C4-bug-report.md`)

#### `ItemRef` — Flexible Item Identification

Commands that operate on a single item accept either `--id` or `--file`:

```rust
pub enum ItemRef {
    Id(String),
    File(PathBuf),
}

impl ItemRef {
    pub fn from_options(id: Option<String>, file: Option<PathBuf>) -> Result<Self>;
    pub fn resolve(&self, config: &Config) -> Result<LoadedItem>;
    pub fn resolve_for_change(&self, config: &Config) -> Result<LoadedItem>;  // Refuses remote items
}
```

This enables:
- Shell tab completion for file paths
- Piping from `qs list` output
- Working without knowing item IDs

#### Attachment Handling

Attachments are stored in a sibling directory named `{item-stem}.attachments/`.
Attachment files use the naming convention: `{counter}-{name}.{ext}` (e.g., `1-screenshot.png`).

```rust
/// Returns the attachment directory path for an item file.
pub fn attachment_dir_for_item(item_path: &Path) -> PathBuf
```

Key functions:
- `attachment_dir_for_item()` — Get the `.attachments/` sibling directory path
- `add_attachments()` — Add URLs and files (creates attachment dir if needed) and save the item, also if one of them fails
- `copy_attachment()` — Copy file to attachment directory with standardized name
- `attachment_source()` — Full path or URL of an attachment, to add it to another item
- `delete_attachment()` — Delete the file of a removed attachment
- `move_attachments()` — Move attachment directory with item

#### `git.rs` — Git Integration

Git-aware file operations that fall back to standard filesystem calls:

```rust
pub fn move_file(from: &Path, to: &Path) -> Result<()>  // Uses git mv if available
pub fn remove_file(path: &Path) -> Result<()>           // Uses git rm if available
pub fn user_name() -> Option<String>                    // git config user.name
```

#### `remote.rs` — Remote Items

Finds items that exist only on the upstream of the current branch, without touching the working tree:

```rust
pub fn load(config: &Config) -> Result<Option<RemoteItems>>            // Never uses the network
pub fn fetch(config: &Config, timeout: Duration) -> Result<()>         // Never asks for credentials
pub fn mirror_config(config: &Config, path: &Path) -> Option<Config>   // The mirror a file is in
```

- **Mirror** — The upstream's stack is written to `<git dir>/queuestack/remote/<commit>/<stack>/`, once per commit and write-protected. `<stack>` is the path of the stack in the repo with `/` as `%2F`, as a repo can contain several projects. `mirror_config()` returns a config with the mirror as stack, so that `derive_category()` works for remote items. The Mac app parses these paths. Mirrors of other commits are deleted after 10 minutes without use. Attachments in Git LFS are pointer files.
- **Selection** — Only items changed on the upstream since the merge base count. If their ID exists locally or existed at the merge base, they're not remote items. Items closed on the upstream but open locally are listed separately.
- **Fetch** — Runs in its own process group. It's ended after the timeout or when `qs` ends, including child processes like `ssh`.

### ID Module (`src/id/`)

Generates unique, sortable identifiers.

#### Pattern Tokens

| Token | Description | Example |
|-------|-------------|---------|
| `%y` | Year (2 digits) | `26` |
| `%m` | Month (01-12) | `01` |
| `%d` | Day (01-31) | `09` |
| `%j` | Day of year | `009` |
| `%T` | Time (4 chars) | `0A2B` |
| `%R` | Random char | `X` |
| `%%` | Literal `%` | `%` |

Default pattern `%y%m%d-%T%RRR` produces: `260109-0A2B3C4`

#### `base32.rs` — Encoding

Uses Crockford's Base32 alphabet (0-9, A-Z excluding I, L, O, U) for human-readable, unambiguous characters.

### TUI Module (`src/tui/`)

Interactive terminal UI using `ratatui` and `crossterm`.

#### Architecture

```
tui/
├── mod.rs          # TuiApp trait, run() function
├── terminal.rs     # Terminal setup/teardown (TerminalGuard)
├── event.rs        # Input event handling
├── screens/
│   ├── select.rs       # Item selection screen
│   ├── item_actions.rs # Interactive list with filter overlay & action menu
│   ├── fetch_schedule.rs # When an open list fetches
│   ├── confirm.rs      # Yes/no confirmation dialog
│   └── wizard.rs       # Two-panel new item wizard
└── widgets/
    ├── text_input.rs    # Single-line text input
    ├── select_list.rs   # Single-select list
    ├── multi_select.rs  # Multi-select list
    ├── popup.rs         # Frame of the overlays
    ├── action_menu.rs   # Action menu overlay
    └── filter_overlay.rs # Filter input overlay
```

#### Item Actions Screen (`item_actions.rs`)

Full-featured interactive list for `qs list` with:

- **Filter overlay** (`f` key) — Filter by search text, labels, category
- **Action menu** (`Enter` key) — Quick actions: view, edit, close/reopen, delete. Remote items can only be viewed
- **Refresh** (`r` key) — Reloads the items and fetches. `FetchSchedule` also does this when the list opens and every minute, with one `BackgroundFetch` at a time. Only a fetch the user asked for shows an error
- Uses `matches_filter()` from `item/search.rs` like the CLI

#### New Item Wizard (`wizard.rs`)

Two-panel wizard for creating new items and editing existing ones:

- **Meta panel** — Title input, category selection, labels multi-select
- **Attachments panel** — File/URL attachment input

Key features:
- `Tab`/`Shift+Tab` navigation between fields
- `Ctrl+S` saves and opens editor for content
- `Ctrl+Alt+S` saves without opening editor
- Dynamic category/label creation inline

#### TuiApp Trait

All screens implement this trait. `run()` handles `Ctrl+C`, which cancels any screen:

```rust
pub trait TuiApp {
    type Output;
    fn handle_event(&mut self, event: &TuiEvent) -> Option<AppResult<Self::Output>>;
    fn render(&mut self, frame: &mut Frame);
}

pub fn run<A: TuiApp>(app: A) -> Result<Option<A::Output>>
```

#### TerminalGuard

RAII guard for terminal setup/teardown:

```rust
pub struct TerminalGuard { ... }

impl TerminalGuard {
    pub fn new() -> Result<Self> {
        // Enter raw mode and alternate screen, restore the terminal if that fails
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        // Restore terminal state
    }
}
```

### UI Module (`src/ui.rs`)

Shared UI utilities:

- **InteractiveArgs** — Resolves `--interactive` / `--no-interactive` flags with `is_enabled(config)` method
- **Selection dialogs** — `select_from_list()`, `select_item()` (formats items with columns for TUI)
- **Item table** — `ItemColumns` with `header()` and `row()` for all lists of items
- **Output formatting** — `print_lines()`, `print_success()`, `print_warnings()`, `truncate()`

### Commands Module (`src/commands/`)

Each command is a separate file with an `execute()` function:

```rust
// src/commands/list.rs
fn execute_items(options: &ListOptions, config: &Config) -> Result<()> {
    let is_interactive = options.interactive.should_run(config);
    let remote = load_remote(config, options.source, is_interactive)?;
    let criteria = options.criteria();
    let mut items = collect_items(config, options.source, options.status, &criteria, remote.as_ref());
    sort_items(&mut items, options.sort);

    if !is_interactive {
        return print_paths(&items, options.source, config);
    }
    // Interactive: TUI selection
}
```

#### Command Structure

| Command | File | Key Functions |
|---------|------|---------------|
| `init` | `init.rs` | Creates `.queuestack` and queuestack directory |
| `new` | `new.rs` | Creates item/template, `--as-template`, `--from-template`, wizard |
| `list` | `list.rs` | Lists items/templates (`--templates`), labels, categories, attachments, meta |
| — | `edit.rs` | Edits an item in the wizard, started from the action menu of `list` |
| `search` | `search.rs` | Query matching with full-text option |
| `update` | `update.rs` | Updates metadata, renames file |
| `close` | `close.rs` | Archives item (and `reopen`) |
| `attachments` | `attach.rs` | Add/remove attachments |
| `setup` | `setup.rs` | One-time config and completions |
| `completions` | `completions.rs` | Generate shell completion scripts |

### Constants (`src/constants.rs`)

Centralized magic values:

```rust
// File system
pub const ITEM_FILE_EXTENSION: &str = "md";
pub const DEFAULT_STACK_DIR: &str = "queuestack";
pub const DEFAULT_ARCHIVE_DIR: &str = ".archive";
pub const MAX_SLUG_LENGTH: usize = 50;
pub const FRONTMATTER_DELIMITER: &str = "---";
pub const ATTACHMENTS_DIR_SUFFIX: &str = ".attachments";

// UI
pub const UI_TITLE_TRUNCATE_LEN: usize = 40;
pub const UI_LABELS_TRUNCATE_LEN: usize = 20;
pub const UI_COL_ID_WIDTH: usize = 15;
pub const UI_COL_STATUS_WIDTH: usize = 6;

// Shell completions
pub const ZSH_COMPLETIONS_DIR: &str = ".zfunc";
// ...
```

### Editor Integration (`src/editor.rs`)

Launches user's editor with fallback chain:

1. `editor` config setting
2. `$VISUAL` environment variable
3. `$EDITOR` environment variable
4. `vi` (fallback)

Supports editor commands with arguments (e.g., `"code --wait"`).

## Data Flow Examples

### Creating an Item

```
User: qs new "Fix bug" --label urgent

1. main.rs parses CLI args via clap
2. commands::new::execute() called
3. Config::load() merges global + project config
4. Config::user_name_or_prompt() resolves author
5. id::generate() creates unique ID
6. Item constructed with Frontmatter
7. storage::create_item() writes to disk
8. editor::open() launches editor (if interactive)
9. Print success message with path
```

### Interactive Selection

```
User: qs list

1. Config::load()
2. InteractiveArgs::should_run() checks flags + TTY
3. load_remote() loads the remote items as of the last fetch
4. storage::walk_items() finds all .md files
5. Item::load() parses each file
6. Combine with the remote items, filter and sort
7. tui::run(ItemActionScreen) launches TUI
8. BackgroundFetch fetches, then the items are loaded again. This repeats every minute
9. User navigates with arrow keys, opens the action menu with Enter
10. The selected action runs: view, edit, close/reopen or delete
```

### Archiving an Item

```
User: qs close --id 260109

1. ItemRef::resolve_for_change() locates item (partial match), refuses remote items
2. Item::load() parses file
3. item.set_status(Status::Closed)
4. storage::archive_item():
   a. locate() extracts category from path
   b. item.save() updates frontmatter
   c. git::move_file() moves item to .archive/{category}/
   d. move_attachments() relocates attachment files
5. Print success message
```

### Reopening an Item

```
User: qs reopen --id 260109

1. ItemRef::resolve_for_change() locates item in archive, refuses remote items
2. Item::load() parses file
3. item.set_status(Status::Open)
4. storage::unarchive_item():
   a. locate() extracts category from archive path
   b. item.save() updates frontmatter
   c. git::move_file() moves item back to {category}/
   d. move_attachments() relocates attachment files
5. Print success message
```

### Creating from Template

```
User: qs new "Login Bug" --from-template "Bug Report"

1. main.rs parses CLI args via clap
2. commands::new::execute() called
3. storage::find_template() loads template by:
   a. ID match (partial, case-insensitive)
   b. Title match (case-insensitive substring)
   c. Slug match (from filename)
4. Inherit metadata:
   a. Labels merged (template + CLI, no duplicates)
   b. Category inherited if not specified on CLI
5. id::generate() creates unique ID for new item
6. storage::create_item() writes new item
7. copy_template_attachments():
   a. File attachments: copied to new item's directory
   b. URL attachments: added directly to frontmatter
8. editor::open() launches editor (if interactive)
9. Print success message with path
```

## File System Layout

```
project/
├── .queuestack             # Project config (TOML)
└── queuestack/             # queuestack directory
    ├── .archive/           # Closed items (preserves category structure)
    │   ├── bugs/           # Archived items from bugs category
    │   │   └── 260108-...-old-bug.md
    │   └── 260108-...-old-task.md  # Archived uncategorized item
    ├── .templates/         # Templates (preserves category structure)
    │   ├── bugs/           # Templates in bugs category
    │   │   └── 260107-...-bug-report.md
    │   └── 260107-...-feature-request.md
    ├── bugs/               # Category subdirectory
    │   ├── 260109-...-fix-login.md
    │   └── 260109-...-fix-login.attachments/
    │       ├── 1-screenshot.png
    │       └── 2-notes.md
    └── 260110-...-add-feature.md
```

**Category**: Derived from folder path, NOT stored in item metadata. Moving an item to a different folder changes its category. Archive and templates preserve category folder structure.

**Templates**: Items with `status: template` stored in `.templates/` directory. Used as patterns for creating new items.

**Attachments**: File attachments are stored in a sibling directory named `{item-stem}.attachments/`. This prevents markdown attachments from being picked up as items.

## Testing Strategy

Tests are in `tests/` using a shared test harness:

```rust
// tests/common/mod.rs
pub struct TestEnv {
    pub home_dir: TempDir,
    pub project_dir: TempDir,
    // ...
}

pub fn qs_cmd(env: &TestEnv) -> Command { ... }         // Runs the binary
pub fn qs_stdout(env: &TestEnv, args: &[&str]) -> String { ... }
```

Test categories:
- **Unit tests** — In-module `#[cfg(test)]` blocks
- **Integration tests** — Full CLI invocations in `tests/*.rs`
- **Edge cases** — Unicode, special characters, partial IDs

## Error Handling

Uses `anyhow` for application errors with context:

```rust
use anyhow::{Context, Result};

fn load_item(path: &Path) -> Result<Item> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read: {}", path.display()))?;
    // ...
}
```

Colored output via `owo-colors`:
- Success: green checkmark
- Warnings: yellow
- Errors: red with context chain

## Performance Considerations

1. **Lazy iteration** — `walk_items()` returns iterator, not collected Vec
2. **Minimal parsing** — ID lookup only reads files whose name contains the ID, unless there are none
3. **No indexing** — Items are scanned on demand (designed for small-to-medium projects)

## Extension Points

### Adding a New Command

1. Create `src/commands/foo.rs`
2. Add to `src/commands/mod.rs` exports
3. Add variant to `Commands` enum in `main.rs`
4. Implement `execute()` function
5. Add integration tests in `tests/foo.rs`

### Adding a Config Option

1. Add field to `GlobalConfig` and `ProjectConfig`
2. Add resolution method to `Config`
3. Update `REQUIRED_FIELDS` or `OPTIONAL_FIELDS` and `save()` in `global.rs`, and `save_with_comments()` in `project.rs`
4. Update test harness builders
5. Document in README

### Adding a TUI Screen

1. Create struct implementing `TuiApp`
2. Implement `handle_event()` for input handling
3. Implement `render()` for display
4. Use `tui::run()` to execute
