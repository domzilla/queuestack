//! # Remote Items
//!
//! Finds items that exist only on the upstream of the current branch, without touching the
//! working tree. The upstream's stack is mirrored to files inside of the git directory, so that
//! its items can be read like any other item.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    fs::{self, File},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, SystemTime},
};

use anyhow::{anyhow, Context, Result};

use super::{
    git, has_item_extension, id_from_filename, is_attachment_dir, load_items, read_id,
    walk_archived, walk_items, walk_templates,
};
use crate::{
    config::Config,
    constants::MIRROR_DIR,
    id,
    item::{parser, Item},
};

/// Length of a SHA-1 object name. Those of SHA-256 repos are longer.
const MIN_COMMIT_LEN: usize = 40;

/// Mirrors of other commits are deleted if they weren't used for this time, because another
/// process may still read them. The same goes for what an interrupted build left behind.
const MIRROR_LIFETIME: Duration = Duration::from_secs(10 * 60);

// Not a formatting argument
#[allow(clippy::literal_string_with_formatting_args)]
const UPSTREAM: &str = "@{upstream}";

/// Items of the upstream that differ from the local ones. Their files are write-protected.
#[derive(Debug)]
pub struct RemoteItems {
    /// Open items that don't exist locally
    pub open: Vec<Item>,
    /// Closed items that don't exist locally
    pub closed: Vec<Item>,
    /// Templates that don't exist locally
    pub templates: Vec<Item>,
    /// Items that are open locally, but were closed on the upstream since the branches diverged
    pub closed_on_remote: Vec<Item>,
}

/// How an item relates to the upstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Exists locally
    Local,
    /// Open locally, but closed on the upstream
    ClosedOnRemote,
    /// Read-only copy from the upstream
    Remote,
}

/// An item in a list that can have both local and remote items.
#[derive(Debug, Clone)]
pub struct ListedItem {
    /// The item
    pub item: Item,
    /// Where it comes from
    pub origin: Origin,
}

impl ListedItem {
    /// Combines local items with those that only exist on the upstream.
    ///
    /// `closed_on_remote` are the upstream's versions of local items.
    pub fn combine(
        local: Vec<Item>,
        remote_only: Vec<Item>,
        closed_on_remote: &[Item],
    ) -> Vec<Self> {
        let closed_ids: HashSet<&str> = closed_on_remote.iter().map(Item::id).collect();
        let local = local.into_iter().map(|item| {
            let origin = if closed_ids.contains(item.id()) {
                Origin::ClosedOnRemote
            } else {
                Origin::Local
            };
            Self { item, origin }
        });
        let remote_only = remote_only.into_iter().map(|item| Self {
            item,
            origin: Origin::Remote,
        });
        local.chain(remote_only).collect()
    }
}

impl AsRef<Item> for ListedItem {
    fn as_ref(&self) -> &Item {
        &self.item
    }
}

/// Loads the remote items as of the last fetch. Never uses the network.
///
/// Returns `None` if the upstream has no changes, or if there is nothing to compare with: no git,
/// no upstream, a detached HEAD, unrelated histories or a stack outside of the repo.
pub fn load(config: &Config) -> Result<Option<RemoteItems>> {
    let root = config.project_root();
    let Some(upstream) = query(root, &["rev-parse", "--verify", "--quiet", UPSTREAM]) else {
        return Ok(None);
    };
    let Some(base) = query(root, &["merge-base".as_ref(), "HEAD".as_ref(), &*upstream]) else {
        return Ok(None);
    };

    let Some(stack) = TrackedStack::find(config) else {
        return Ok(None);
    };

    let changes = stack.changes(&base, &upstream)?;
    if changes.iter().all(|change| change.is_deleted) {
        return Ok(None);
    }

    let mirror = mirror(config, &stack, &upstream)?;
    // Canonicalized, as the spelling can differ on file systems that ignore case
    let changed_paths: HashSet<PathBuf> = changes
        .iter()
        .filter(|change| !change.is_deleted)
        .filter_map(|change| mirror.stack_path().join(&change.path).canonicalize().ok())
        .collect();
    let is_changed = |path: &PathBuf| changed_paths.contains(path);

    let open_ids: HashSet<String> = walk_items(config).map(|path| read_id(&path)).collect();
    let other_ids: HashSet<String> = walk_archived(config)
        .chain(walk_templates(config))
        .map(|path| read_id(&path))
        .collect();
    let base_items = read_base_items(config, &stack, &changes)?;

    // An item that existed when the branches diverged was deleted locally
    let is_remote_only = |item: &Item| {
        let id = item.id();
        !open_ids.contains(id) && !other_ids.contains(id) && !base_items.contains_key(id)
    };
    // An item that already was closed when the branches diverged was reopened locally
    let is_closed_on_remote = |item: &Item| {
        open_ids.contains(item.id()) && base_items.get(item.id()) != Some(&BaseStatus::Closed)
    };

    let mut open = load_items(walk_items(&mirror).filter(is_changed));
    let mut templates = load_items(walk_templates(&mirror).filter(is_changed));
    let mut closed = load_items(walk_archived(&mirror).filter(is_changed));
    let mut closed_on_remote = closed.clone();
    open.retain(is_remote_only);
    templates.retain(is_remote_only);
    closed.retain(is_remote_only);
    closed_on_remote.retain(is_closed_on_remote);

    Ok(Some(RemoteItems {
        open,
        closed,
        templates,
        closed_on_remote,
    }))
}

/// Returns a config with the mirror as stack that a file is in, or `None` if it's not in a mirror.
///
/// This also finds mirrors of other repos and worktrees.
pub fn mirror_config(config: &Config, path: &Path) -> Option<Config> {
    // Not of the file itself: it can be a symlink to somewhere else
    let dir = path.parent()?.canonicalize().ok()?;

    // `<mirrors>/<commit>/<name>`
    dir.ancestors().find_map(|stack| {
        let commit_dir = stack.parent()?;
        let commit = commit_dir.file_name()?.to_str()?;
        // A category can be called `remote`
        let is_commit =
            commit.len() >= MIN_COMMIT_LEN && commit.chars().all(|c| c.is_ascii_hexdigit());
        if !is_commit || !commit_dir.parent()?.ends_with(MIRROR_DIR) {
            return None;
        }
        let name = stack.file_name()?.to_str()?.to_string();
        Some(config.with_stack(commit_dir.to_path_buf(), name))
    })
}

/// Fetches from the remote of the upstream, without ever asking for credentials.
///
/// Blocks until it's done or the timeout is reached. If the process ends before, so does the
/// fetch. Does nothing if there is no upstream.
pub fn fetch(config: &Config, timeout: Duration) -> Result<()> {
    upstream_remote(config).map_or(Ok(()), |remote| {
        git::fetch(config.project_root(), &remote, timeout)
    })
}

/// Checks if there is an upstream to fetch from. Never uses the network.
pub fn has_upstream(config: &Config) -> bool {
    upstream_remote(config).is_some()
}

/// Returns the name of the remote that the upstream of the current branch is on.
fn upstream_remote(config: &Config) -> Option<OsString> {
    let root = config.project_root();
    // Unlike `@{upstream}`, this also works if the upstream was never fetched
    let branch = query(root, &["symbolic-ref", "--quiet", "HEAD"])?;
    line(
        git::offline(root)
            .args(["for-each-ref", "--format=%(upstream:remotename)"])
            .arg(branch),
    )
}

/// A fetch on another thread. If the process ends before, so does the fetch.
#[derive(Debug)]
pub struct BackgroundFetch(pub(crate) Receiver<Result<()>>);

impl BackgroundFetch {
    /// Starts to fetch like [`fetch`]. Returns `None` if there is no upstream.
    pub fn start(config: &Config, timeout: Duration) -> Option<Self> {
        let remote = upstream_remote(config)?;
        let config = config.clone();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let result = git::fetch(config.project_root(), &remote, timeout);
            if result.is_ok() {
                // Builds the mirror, so that it's fast when the caller loads the items
                let _ = load(&config);
            }
            sender.send(result)
        });
        Some(Self(receiver))
    }

    /// Returns the result once, or `None` while it's still running.
    pub fn result(&self) -> Option<Result<()>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(anyhow!("git fetch was interrupted"))),
        }
    }
}

/// Runs a git command and returns the line it prints, or `None` if it fails or prints nothing.
fn query(dir: &Path, args: &[impl AsRef<OsStr>]) -> Option<OsString> {
    line(git::offline(dir).args(args))
}

fn line(command: &mut std::process::Command) -> Option<OsString> {
    let mut output = git::output(command, &[]).ok()?;
    if output.last() == Some(&b'\n') {
        output.pop();
    }
    (!output.is_empty()).then(|| OsString::from_vec(output))
}

// =============================================================================
// Changes on the Upstream
// =============================================================================

/// The stack as git sees it, regardless of how `stack_dir` is written.
struct TrackedStack {
    /// Top level of the repo
    repo: PathBuf,
    /// Path of the stack in the repo, empty if it's the top level
    path: PathBuf,
}

impl TrackedStack {
    /// Returns `None` if the stack isn't in the same repo as the project.
    fn find(config: &Config) -> Option<Self> {
        let repo = query(config.project_root(), &["rev-parse", "--show-toplevel"])?;
        let repo = PathBuf::from(repo).canonicalize().ok()?;

        // Git doesn't track empty directories, so the stack may only exist on the upstream
        let stack = config.stack_path();
        let existing = stack.ancestors().find(|path| path.exists())?;
        let missing = stack.strip_prefix(existing).ok()?;
        let path = existing.canonicalize().ok()?.join(missing);

        let path = path.strip_prefix(&repo).ok()?.components().collect();
        Some(Self { repo, path })
    }

    /// Returns a path git accepts for the top level as well
    fn pathspec(&self) -> PathBuf {
        Path::new(".").join(&self.path)
    }

    /// Returns a directory name that is unique in the repo: `docs%2Fissues` for `docs/issues`
    ///
    /// The Mac app relies on it being a single directory, see [`MIRROR_DIR`].
    fn mirror_name(&self) -> String {
        if self.path.as_os_str().is_empty() {
            return "%".to_string();
        }
        let path = self.path.to_string_lossy();
        path.replace('%', "%25").replace('/', "%2F")
    }

    fn changes(&self, base: &OsStr, upstream: &OsStr) -> Result<Vec<Change>> {
        let output = git::output(
            git::offline(&self.repo)
                .args(["diff-tree", "-r", "--raw", "-z", "--no-renames"])
                .args([base, upstream])
                .arg("--")
                .arg(self.pathspec()),
            &[],
        )?;

        // `:<old mode> <new mode> <old blob> <new blob> <status>\0<path>\0`
        let fields: Vec<&[u8]> = output.split(|&byte| byte == 0).collect();
        Ok(fields
            .chunks_exact(2)
            .filter_map(|change| {
                let info = String::from_utf8_lossy(change[0]);
                let mut info = info.split(' ').skip(2);
                let old_blob = info.next()?;
                let status = info.nth(1)?;
                let path = Path::new(OsStr::from_bytes(change[1]));
                Some(Change {
                    path: path.strip_prefix(&self.path).ok()?.to_path_buf(),
                    base_blob: (status != "A").then(|| old_blob.to_string()),
                    is_deleted: status == "D",
                })
            })
            .collect())
    }
}

/// A file in the stack that was changed on the upstream since the branches diverged.
///
/// Moving a file is a deletion and an addition.
struct Change {
    /// Path relative to the stack
    path: PathBuf,
    /// Object name of the content when the branches diverged, unless the file was added
    base_blob: Option<String>,
    is_deleted: bool,
}

impl Change {
    fn is_item(&self) -> bool {
        has_item_extension(&self.path) && !self.path.ancestors().any(is_attachment_dir)
    }
}

/// Status of an item when the branches diverged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BaseStatus {
    Closed,
    Other,
}

/// Returns the IDs of the changed items as they were when the branches diverged.
fn read_base_items(
    config: &Config,
    stack: &TrackedStack,
    changes: &[Change],
) -> Result<HashMap<String, BaseStatus>> {
    let (paths, blobs): (Vec<&Path>, Vec<&str>) = changes
        .iter()
        .filter(|change| change.is_item())
        .filter_map(|change| Some((change.path.as_path(), change.base_blob.as_deref()?)))
        .unzip();

    let contents = read_blobs(&stack.repo, &blobs)?;
    Ok(paths
        .into_iter()
        .zip(contents)
        .map(|(path, content)| {
            let id = parser::parse(&content).map_or_else(
                |_| id_from_filename(path),
                |(frontmatter, _)| frontmatter.id,
            );
            let is_closed = config
                .stack_path()
                .join(path)
                .starts_with(config.archive_path());
            let status = if is_closed {
                BaseStatus::Closed
            } else {
                BaseStatus::Other
            };
            (id, status)
        })
        .collect())
}

/// Reads the contents of git objects in the given order.
fn read_blobs(dir: &Path, blobs: &[&str]) -> Result<Vec<String>> {
    let output = git::output(
        git::offline(dir).args(["cat-file", "--batch"]),
        blobs.join("\n").as_bytes(),
    )?;

    // `<blob> blob <size>\n<content>\n`
    let mut rest = output.as_slice();
    blobs
        .iter()
        .map(|blob| {
            let read = || {
                let header_len = rest.iter().position(|&byte| byte == b'\n')?;
                let header = std::str::from_utf8(&rest[..header_len]).ok()?;
                let size: usize = header.rsplit(' ').next()?.parse().ok()?;
                let content = rest.get(header_len + 1..)?.get(..size)?;
                Some((content, rest.get(header_len + size + 2..)?))
            };
            let (content, next) = read().with_context(|| format!("Failed to read blob {blob}"))?;
            rest = next;
            Ok(String::from_utf8_lossy(content).into_owned())
        })
        .collect()
}

// =============================================================================
// Mirror
// =============================================================================

/// Mirrors the stack of an upstream commit to `<mirrors>/<commit>/<name>`, unless that's already
/// done.
///
/// Returns a config with the mirror as stack. Unused mirrors of other commits are deleted.
fn mirror(config: &Config, stack: &TrackedStack, commit: &OsStr) -> Result<Config> {
    let mirrors_dir: PathBuf = query(
        &stack.repo,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            MIRROR_DIR,
        ],
    )
    .context("Failed to find the git directory")?
    .into();
    let commit_dir = mirrors_dir.join(commit);
    let mirror = config.with_stack(commit_dir.clone(), stack.mirror_name());
    let target = mirror.stack_path();

    // Marks the mirror as used, if there is one
    let _ = File::open(&commit_dir).and_then(|dir| dir.set_modified(SystemTime::now()));
    if !target.is_dir() {
        let temp_dir = new_temp_dir(&mirrors_dir);
        let result = check_out(stack, commit, &temp_dir).and_then(|tree| {
            fs::create_dir_all(&commit_dir)?;
            Ok(fs::rename(tree, &target)?)
        });
        let _ = fs::remove_dir_all(&temp_dir);
        // Another process can have been faster
        if !target.is_dir() {
            result.context("Failed to mirror the items of the upstream")?;
        }
    }

    remove_unused_mirrors(&mirrors_dir, commit);
    Ok(mirror)
}

fn new_temp_dir(mirrors_dir: &Path) -> PathBuf {
    mirrors_dir.join(format!("tmp-{:016x}", id::random()))
}

/// Writes the stack of a commit to a directory, using its own index instead of the user's.
///
/// Returns the path of the stack in that directory.
fn check_out(stack: &TrackedStack, commit: &OsStr, dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let git = || {
        let mut command = git::offline(&stack.repo);
        command.env("GIT_INDEX_FILE", dir.join("index"));
        command
    };

    git::output(git().arg("read-tree").arg(commit), &[])?;
    let files = git::output(
        git().args(["ls-files", "-z", "--"]).arg(stack.pathspec()),
        &[],
    )?;
    let tree = dir.join("tree");
    let mut prefix = OsString::from("--prefix=");
    prefix.push(tree.join(""));
    git::output(
        git()
            // Paths can be the same on file systems that ignore case, which fails without `--force`
            .args(["checkout-index", "--force", "-z", "--stdin"])
            .arg(prefix),
        &files,
    )?;

    write_protect(&tree)?;
    // Without the slash that joining an empty path adds, as such a path can't be renamed
    Ok(tree.join(&stack.path).components().collect())
}

/// Write-protects all files in a directory.
fn write_protect(dir: &Path) -> Result<()> {
    let entries = fs::read_dir(dir).with_context(|| format!("Failed to read {}", dir.display()))?;
    for entry in entries {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            write_protect(&entry.path())?;
        } else if file_type.is_file() {
            // Symlinks are skipped, as this would change the file they point to
            let mut permissions = entry.metadata()?.permissions();
            permissions.set_readonly(true);
            fs::set_permissions(entry.path(), permissions)?;
        }
    }
    Ok(())
}

/// Deletes the mirrors of other commits that weren't used lately.
///
/// Failing is not an error: another process may do the same, and the next call tries it again.
fn remove_unused_mirrors(mirrors_dir: &Path, commit: &OsStr) {
    for entry in fs::read_dir(mirrors_dir).into_iter().flatten().flatten() {
        let is_unused = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|used| used.elapsed().is_ok_and(|age| age > MIRROR_LIFETIME));
        if !is_unused || entry.file_name() == commit {
            continue;
        }

        // Renamed first, so that an interrupted deletion doesn't leave an incomplete mirror
        let temp_dir = new_temp_dir(mirrors_dir);
        if fs::rename(entry.path(), &temp_dir).is_ok() {
            let _ = fs::remove_dir_all(temp_dir);
        }
    }
}
