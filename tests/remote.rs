//! # Remote Items Tests
//!
//! Tests for finding the items that exist only on the upstream, for fetching, and for the commands
//! that list these items or get one of them. The remote is a bare repo in a temp directory.
//!
//! Copyright (c) 2026 Dominic Rodemer. All rights reserved.
//! Licensed under the MIT License.

mod common;

use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};

use common::{
    commit_all, create_test_item, git, isolate_git, make_item_content, qs_cmd, qs_stdout,
    setup_test_env, setup_test_env_non_interactive, write_test_item, RemoteEnv, TestEnv,
};
use predicates::prelude::*;
use queuestack::{
    commands::{
        list::{collect_items, load_remote, sort_items},
        SortBy, Source, StatusFilter,
    },
    item::FilterCriteria,
    storage::{
        self,
        remote::{self, BackgroundFetch, Origin, RemoteItems},
    },
    Config, Item,
};

const TIMEOUT: Duration = Duration::from_secs(20);

/// Creates an open item in a stack directory
fn add_item(stack: &Path, id: &str, title: &str) -> PathBuf {
    add_item_with_status(stack, id, title, "open", None)
}

fn add_item_with_status(
    root: &Path,
    id: &str,
    title: &str,
    status: &str,
    category: Option<&str>,
) -> PathBuf {
    let content = make_item_content(id, title, status, &["label"], category, None);
    write_test_item(root, id, title, category, &content)
}

fn load() -> Option<RemoteItems> {
    remote::load(&Config::load().unwrap()).unwrap()
}

fn ids(items: &[Item]) -> Vec<&str> {
    let mut ids: Vec<_> = items.iter().map(Item::id).collect();
    ids.sort_unstable();
    ids
}

/// Returns the IDs of the remote items: open, closed, templates and closed on the remote
fn loaded_ids() -> [Vec<String>; 4] {
    load().map_or_else(Default::default, |remote| {
        [
            &remote.open,
            &remote.closed,
            &remote.templates,
            &remote.closed_on_remote,
        ]
        .map(|items| ids(items).into_iter().map(String::from).collect())
    })
}

fn assert_no_remote_items() {
    assert_eq!(loaded_ids(), <[Vec<String>; 4]>::default());
}

fn mirrors_dir(repo: &Path) -> PathBuf {
    repo.join(".git/queuestack/remote")
}

fn mirror_names(repo: &Path) -> Vec<String> {
    fs::read_dir(mirrors_dir(repo))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

// =============================================================================
// Selection
// =============================================================================

#[test]
fn test_new_items() {
    let remote = RemoteEnv::new(|stack| {
        add_item(stack, "260101-AAA", "Known");
    });
    let stack = remote.teammate().join("queuestack");
    let open = add_item_with_status(&stack, "260102-BBB", "Open", "open", Some("bugs"));
    let attachments = open.with_extension("attachments");
    fs::create_dir(&attachments).unwrap();
    fs::write(attachments.join("1-notes.md"), "attached").unwrap();
    let archive = stack.join(".archive");
    add_item_with_status(&archive, "260103-CCC", "Closed", "closed", Some("bugs"));
    let templates = stack.join(".templates");
    add_item_with_status(&templates, "260104-DDD", "Template", "template", None);
    remote.push();
    remote.plain_fetch();

    let items = load().unwrap();
    assert_eq!(ids(&items.open), ["260102-BBB"]);
    assert_eq!(ids(&items.closed), ["260103-CCC"]);
    assert_eq!(ids(&items.templates), ["260104-DDD"]);
    assert!(items.closed_on_remote.is_empty());

    let config = Config::load().unwrap();
    let category = |item| storage::item_category(&config, item);
    assert_eq!(category(&items.open[0]).as_deref(), Some("bugs"));
    assert_eq!(category(&items.closed[0]).as_deref(), Some("bugs"));
    assert_eq!(category(&items.templates[0]), None);

    let path = items.open[0].path.as_ref().unwrap();
    assert!(path.is_absolute());
    // The Mac app relies on `<mirrors>/<commit>/<name>/`
    let commit = git(remote.env.project_path(), &["rev-parse", "@{upstream}"]);
    let mirrors = mirrors_dir(remote.env.project_path());
    let relative_path = path.strip_prefix(mirrors.canonicalize().unwrap()).unwrap();
    assert_eq!(
        relative_path,
        Path::new(commit.trim()).join("queuestack/bugs/260102-BBB-open.md")
    );
    let attachment = storage::attachment_dir_for_item(path).join("1-notes.md");
    assert_eq!(fs::read_to_string(attachment).unwrap(), "attached");
}

#[test]
fn test_known_items_changed_on_remote() {
    let remote = RemoteEnv::new(|stack| {
        add_item(stack, "260101-AAA", "Closed");
        add_item(stack, "260102-BBB", "Renamed");
        add_item(stack, "260103-CCC", "Recategorized");
        add_item(stack, "260104-DDD", "Edited");
        add_item(stack, "260105-EEE", "Deleted");
    });
    remote.teammate_qs(&["close", "--id", "260101-AAA"]);
    remote.teammate_qs(&["update", "--id", "260102-BBB", "--title", "New Title"]);
    remote.teammate_qs(&["update", "--id", "260103-CCC", "--category", "bugs"]);
    remote.teammate_qs(&["update", "--id", "260104-DDD", "--label", "new"]);
    fs::remove_file(remote.teammate().join("queuestack/260105-EEE-deleted.md")).unwrap();
    remote.push();
    remote.plain_fetch();

    let [open, closed, templates, closed_on_remote] = loaded_ids();
    assert!(open.is_empty() && closed.is_empty() && templates.is_empty());
    assert_eq!(closed_on_remote, ["260101-AAA"]);
}

#[test]
fn test_items_deleted_locally() {
    let remote = RemoteEnv::new(|stack| {
        add_item(stack, "260101-AAA", "Unchanged");
        add_item(stack, "260102-BBB", "Edited");
        add_item(stack, "260103-CCC", "Renamed");
        // The filename doesn't contain the ID
        let path = add_item(stack, "260104-DDD", "Closed");
        fs::rename(path, stack.join("custom.md")).unwrap();
    });
    fs::remove_dir_all(remote.env.stack_path()).unwrap();
    remote.teammate_qs(&["update", "--id", "260102-BBB", "--label", "new"]);
    remote.teammate_qs(&["update", "--id", "260103-CCC", "--title", "New Title"]);
    remote.teammate_qs(&["close", "--id", "260104-DDD"]);
    add_item(&remote.teammate().join("queuestack"), "260105-EEE", "New");
    remote.push();
    remote.plain_fetch();

    let expected = [vec!["260105-EEE".to_string()], vec![], vec![], vec![]];
    assert_eq!(loaded_ids(), expected);

    // The same if the deletion is committed
    commit_all(remote.env.project_path());
    assert_eq!(loaded_ids(), expected);
}

#[test]
fn test_malformed_item_deleted_locally_and_repaired_on_remote() {
    let remote = RemoteEnv::new(|stack| {
        let path = add_item(stack, "260101-02F7K9M", "Task");
        fs::write(path, "<<<<<<< HEAD\n").unwrap();
    });
    fs::remove_dir_all(remote.env.stack_path()).unwrap();
    add_item(
        &remote.teammate().join("queuestack"),
        "260101-02F7K9M",
        "Task",
    );
    remote.push();
    remote.plain_fetch();

    assert_no_remote_items();
}

#[test]
fn test_item_reopened_locally_is_not_closed_on_remote() {
    let remote = RemoteEnv::new(|stack| {
        let archive = stack.join(".archive");
        add_item_with_status(&archive, "260101-AAA", "Task", "closed", None);
    });
    remote.teammate_qs(&["update", "--id", "260101-AAA", "--label", "new"]);
    remote.push();
    remote.plain_fetch();
    queuestack::commands::execute_reopen(Some("260101-AAA".to_string()), None).unwrap();

    assert_no_remote_items();
}

#[test]
fn test_local_changes_are_not_listed() {
    let remote = RemoteEnv::new(|_| {});
    add_item(&remote.teammate().join("queuestack"), "260101-AAA", "New");
    // Exists on both sides
    add_item(&remote.teammate().join("queuestack"), "260102-BBB", "Both");
    remote.push();
    remote.plain_fetch();

    create_test_item(&remote.env, "260103-CCC", "Committed", "open", &[], None);
    commit_all(remote.env.project_path());
    create_test_item(&remote.env, "260102-BBB", "Both", "open", &[], None);
    create_test_item(&remote.env, "260104-DDD", "Uncommitted", "open", &[], None);

    assert_eq!(
        loaded_ids(),
        [vec!["260101-AAA".to_string()], vec![], vec![], vec![]]
    );
}

#[test]
fn test_upstream_without_changes() {
    let remote = RemoteEnv::new(|stack| {
        add_item(stack, "260101-AAA", "Known");
    });
    assert!(load().is_none());

    // Changes outside of the stack don't matter
    fs::write(remote.teammate().join("other.txt"), "changed").unwrap();
    remote.push();
    remote.plain_fetch();
    assert!(load().is_none());
}

#[test]
fn test_nothing_to_compare_with() {
    let remote = RemoteEnv::new(|_| {});
    let project = remote.env.project_path();
    add_item(&remote.teammate().join("queuestack"), "260101-AAA", "New");
    remote.push();
    remote.plain_fetch();
    assert_eq!(loaded_ids()[0], ["260101-AAA"]);

    git(project, &["checkout", "--quiet", "--detach"]);
    assert!(load().is_none());
    remote::fetch(&Config::load().unwrap(), TIMEOUT).unwrap();

    git(project, &["checkout", "--quiet", "-b", "no-upstream"]);
    assert!(load().is_none());
    remote::fetch(&Config::load().unwrap(), TIMEOUT).unwrap();

    git(project, &["checkout", "--quiet", "--orphan", "unrelated"]);
    git(project, &["commit", "--quiet", "-m", "Unrelated"]);
    git(project, &["branch", "--quiet", "-u", "origin/main"]);
    assert!(load().is_none());
}

#[test]
fn test_project_without_git() {
    let env = setup_test_env();
    isolate_git(&env);
    let config = Config::load().unwrap();
    assert!(remote::load(&config).unwrap().is_none());
    remote::fetch(&config, TIMEOUT).unwrap();
}

// =============================================================================
// Project Locations
// =============================================================================

#[test]
fn test_projects_in_subdirectories() {
    let remote = RemoteEnv::new(|_| {});
    let projects = ["a", "nested/b"];
    for dir in projects {
        let path = remote.teammate().join(dir);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join(".queuestack"), "").unwrap();
    }
    remote.push();
    git(remote.env.project_path(), &["pull", "--quiet"]);

    for (dir, id) in projects.into_iter().zip(["260101-AAA", "260102-BBB"]) {
        let stack = remote.teammate().join(dir).join("queuestack");
        add_item_with_status(&stack, id, "New", "open", Some("bugs"));
    }
    remote.push();
    remote.plain_fetch();

    for (dir, id) in projects.into_iter().zip(["260101-AAA", "260102-BBB"]) {
        env::set_current_dir(remote.env.project_path().join(dir)).unwrap();
        let items = load().unwrap();
        assert_eq!(ids(&items.open), [id]);
        assert_eq!(
            storage::item_category(&Config::load().unwrap(), &items.open[0]).as_deref(),
            Some("bugs")
        );
    }
    env::set_current_dir(remote.env.project_path()).unwrap();
    assert_no_remote_items();
}

#[test]
fn test_linked_worktree() {
    let remote = RemoteEnv::new(|_| {});
    add_item(&remote.teammate().join("queuestack"), "260101-AAA", "New");
    remote.push();
    remote.plain_fetch();

    let dir = tempfile::tempdir().unwrap();
    let worktree = dir.path().join("worktree");
    git(
        remote.env.project_path(),
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "linked",
            worktree.to_str().unwrap(),
        ],
    );
    git(&worktree, &["branch", "--quiet", "-u", "origin/main"]);
    env::set_current_dir(&worktree).unwrap();

    assert_eq!(loaded_ids()[0], ["260101-AAA"]);
    assert_eq!(git(&worktree, &["status", "--porcelain"]), "");
    env::set_current_dir(remote.env.project_path()).unwrap();
}

#[test]
fn test_custom_stack_dir() {
    let remote = RemoteEnv::new(|_| {});
    // Brackets are a pattern for git
    for stack_dir in [".", "docs/issues[1]"] {
        remote
            .env
            .write_project_config(&format!("stack_dir = \"{stack_dir}\""));
        let id = format!("260101-{}", stack_dir.len());
        add_item(&remote.teammate().join(stack_dir), &id, "New");
        remote.push();
        remote.plain_fetch();

        assert_eq!(loaded_ids()[0], [id]);
    }
}

#[test]
fn test_project_in_directory_of_other_project() {
    let remote = RemoteEnv::new(|_| {});
    remote.env.write_project_config("stack_dir = \".\"");
    let nested = remote.env.project_path().join("a");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join(".queuestack"), "").unwrap();
    add_item(&remote.teammate(), "260101-AAA", "Root");
    let stack = remote.teammate().join("a/queuestack");
    add_item_with_status(&stack, "260102-BBB", "Nested", "open", Some("bugs"));
    remote.push();
    remote.plain_fetch();

    env::set_current_dir(&nested).unwrap();
    assert_eq!(loaded_ids()[0], ["260102-BBB"]);
    env::set_current_dir(remote.env.project_path()).unwrap();
    assert_eq!(loaded_ids()[0], ["260101-AAA"]);
}

#[test]
fn test_unusual_stack_dirs() {
    let remote = RemoteEnv::new(|stack| {
        add_item(stack, "260101-AAA", "Known");
    });
    let path = add_item_with_status(
        &remote.teammate().join("queuestack"),
        "260102-BBB",
        "New",
        "open",
        Some("bugs"),
    );
    fs::copy(path, remote.teammate().join("260103-CCC-new.md")).unwrap();
    remote.push();
    remote.plain_fetch();
    let project = remote.env.project_path().join("project");
    fs::create_dir(&project).unwrap();
    let load_with = |stack_dir: &str| {
        let config = format!("stack_dir = '{stack_dir}'");
        fs::write(project.join(".queuestack"), config).unwrap();
        env::set_current_dir(&project).unwrap();
        let config = Config::load().unwrap();
        env::set_current_dir(remote.env.project_path()).unwrap();
        (remote::load(&config).unwrap(), config)
    };

    let absolute = remote.env.stack_path();
    for stack_dir in [
        "../queuestack",
        "./../queuestack/",
        absolute.to_str().unwrap(),
    ] {
        let (items, config) = load_with(stack_dir);
        let items = items.unwrap();
        assert_eq!(ids(&items.open), ["260102-BBB"], "{stack_dir}");
        let category = storage::item_category(&config, &items.open[0]);
        assert_eq!(category.as_deref(), Some("bugs"), "{stack_dir}");
        let path = items.open[0].path.as_ref().unwrap();
        assert!(path.to_str().unwrap().contains(".git/queuestack/remote"));
    }

    // Nothing was changed in the project itself, and there is no upstream for other directories
    assert!(load_with("").0.is_none());
    assert!(load_with(remote.teammate().to_str().unwrap()).0.is_none());
}

#[test]
fn test_stack_dir_spelled_differently() {
    let remote = RemoteEnv::new(|stack| {
        add_item(stack, "260101-AAA", "Known");
    });
    if !remote.env.project_path().join("QUEUESTACK").exists() {
        // The file system doesn't ignore case
        return;
    }
    add_item(&remote.teammate().join("queuestack"), "260102-BBB", "New");
    remote.push();
    remote.plain_fetch();
    remote
        .env
        .write_project_config("stack_dir = \"QueueStack\"");

    assert_eq!(loaded_ids()[0], ["260102-BBB"]);
}

// =============================================================================
// Mirror
// =============================================================================

#[test]
fn test_mirror_is_write_protected() {
    let remote = RemoteEnv::new(|_| {});
    let target = remote.env.create_test_file("target.txt", "local file");
    let stack = remote.teammate().join("queuestack");
    let item = add_item(&stack, "260101-AAA", "New");
    let attachments = item.with_extension("attachments");
    fs::create_dir(&attachments).unwrap();
    fs::write(attachments.join("1-notes.txt"), "attached").unwrap();
    std::os::unix::fs::symlink(&target, attachments.join("2-link.txt")).unwrap();
    remote.push();
    remote.plain_fetch();

    let items = load().unwrap();
    let path = items.open[0].path.as_ref().unwrap();
    let is_readonly = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o222 == 0;
    assert!(is_readonly(path));
    let attachments = storage::attachment_dir_for_item(path);
    assert!(is_readonly(&attachments.join("1-notes.txt")));
    // The file a symlink points to isn't part of the mirror
    assert!(!is_readonly(&target));
}

#[test]
fn test_mirror_is_replaced_after_new_commit() {
    let remote = RemoteEnv::new(|_| {});
    let project = remote.env.project_path();
    let stack = remote.teammate().join("queuestack");
    let upstream = || {
        git(project, &["rev-parse", "origin/main"])
            .trim()
            .to_string()
    };

    add_item(&stack, "260101-AAA", "First");
    remote.push();
    remote.plain_fetch();
    assert_eq!(loaded_ids()[0], ["260101-AAA"]);
    assert_eq!(mirror_names(project), [upstream()]);

    // Not built again for the same commit
    let marker = mirrors_dir(project).join(upstream()).join("marker");
    fs::write(&marker, "").unwrap();
    load().unwrap();
    assert!(marker.exists());

    let old_mirror = mirrors_dir(project).join(upstream());
    let interrupted_build = mirrors_dir(project).join("tmp-0");
    fs::create_dir(&interrupted_build).unwrap();
    add_item(&stack, "260102-BBB", "Second");
    remote.push();
    remote.plain_fetch();
    assert_eq!(loaded_ids()[0], ["260101-AAA", "260102-BBB"]);
    // Another process may still use them
    assert!(old_mirror.exists() && interrupted_build.exists());

    for dir in fs::read_dir(mirrors_dir(project)).unwrap() {
        let hour_ago = SystemTime::now() - Duration::from_secs(60 * 60);
        let dir = fs::File::open(dir.unwrap().path()).unwrap();
        dir.set_modified(hour_ago).unwrap();
    }
    load().unwrap();
    assert_eq!(mirror_names(project), [upstream()]);
}

#[test]
fn test_mirror_of_paths_that_differ_in_case() {
    let remote = RemoteEnv::new(|_| {});
    let teammate = remote.teammate();
    // Added to the index only, as the file system may not support it
    for (dir, id) in [
        ("Bugs", "260101-AAA"),
        ("bugs", "260101-AAA"),
        ("bugs", "260102-BBB"),
    ] {
        let file = teammate.join("item");
        fs::write(&file, make_item_content(id, "New", "open", &[], None, None)).unwrap();
        let blob = git(&teammate, &["hash-object", "-w", "item"]);
        let entry = format!("100644,{},queuestack/{dir}/{id}.md", blob.trim());
        git(&teammate, &["update-index", "--add", "--cacheinfo", &entry]);
    }
    git(&teammate, &["commit", "--quiet", "-m", "Add items"]);
    git(&teammate, &["push", "--quiet", "origin", "main"]);
    remote.plain_fetch();

    let mut open = loaded_ids()[0].clone();
    open.dedup();
    assert_eq!(open, ["260101-AAA", "260102-BBB"]);
}

#[test]
fn test_mirror_never_downloads_missing_objects() {
    let remote = RemoteEnv::new(|_| {});
    let project = remote.env.project_path();
    let bare_repo = remote.bare_repo();
    git(&bare_repo, &["config", "uploadpack.allowFilter", "true"]);
    let url = format!("file://{}", bare_repo.display());
    git(project, &["remote", "set-url", "origin", &url]);
    git(project, &["config", "remote.origin.promisor", "true"]);
    git(
        project,
        &["config", "remote.origin.partialclonefilter", "blob:none"],
    );
    add_item(&remote.teammate().join("queuestack"), "260101-AAA", "New");
    remote.push();
    remote.plain_fetch();

    assert!(remote::load(&Config::load().unwrap()).is_err());
}

#[test]
fn test_mirror_built_concurrently() {
    let remote = RemoteEnv::new(|_| {});
    let stack = remote.teammate().join("queuestack");
    for index in 0..50 {
        add_item(&stack, &format!("260101-{index:03}"), "New");
    }
    remote.push();
    remote.plain_fetch();

    let config = Config::load().unwrap();
    thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| remote::load(&config).unwrap().unwrap().open.len()))
            .collect();
        for thread in threads {
            assert_eq!(thread.join().unwrap(), 50);
        }
    });
    assert_eq!(mirror_names(remote.env.project_path()).len(), 1);
}

#[test]
fn test_repo_is_unchanged() {
    let remote = RemoteEnv::new(|stack| {
        add_item(stack, "260101-AAA", "Known");
    });
    let project = remote.env.project_path();
    add_item(&remote.teammate().join("queuestack"), "260102-BBB", "New");
    remote.push();
    create_test_item(&remote.env, "260103-CCC", "Staged", "open", &[], None);
    git(project, &["add", "--all"]);
    create_test_item(&remote.env, "260104-DDD", "Untracked", "open", &[], None);

    // Git updates the index when it shows the status
    let status = git(project, &["status", "--porcelain"]);
    let index = fs::read(project.join(".git/index")).unwrap();
    let head = git(project, &["rev-parse", "HEAD"]);

    remote::fetch(&Config::load().unwrap(), TIMEOUT).unwrap();
    assert_eq!(loaded_ids()[0], ["260102-BBB"]);

    assert_eq!(fs::read(project.join(".git/index")).unwrap(), index);
    assert_eq!(git(project, &["status", "--porcelain"]), status);
    assert_eq!(git(project, &["rev-parse", "HEAD"]), head);
    assert!(!project.join(".git/FETCH_HEAD").exists());
}

// =============================================================================
// Fetch
// =============================================================================

#[test]
fn test_fetch() {
    let remote = RemoteEnv::new(|_| {});
    add_item(&remote.teammate().join("queuestack"), "260101-AAA", "New");
    remote.push();
    assert!(load().is_none());

    remote::fetch(&Config::load().unwrap(), TIMEOUT).unwrap();
    assert_eq!(loaded_ids()[0], ["260101-AAA"]);
}

#[test]
fn test_fetch_from_missing_remote() {
    let remote = RemoteEnv::new(|_| {});
    let missing = remote.teammate().join("missing.git");
    git(
        remote.env.project_path(),
        &["remote", "set-url", "origin", missing.to_str().unwrap()],
    );

    let error = remote::fetch(&Config::load().unwrap(), TIMEOUT).unwrap_err();
    assert!(error.to_string().contains("missing.git"), "{error}");
}

#[test]
fn test_parallel_fetches() {
    let remote = RemoteEnv::new(|_| {});
    let config = Config::load().unwrap();
    for index in 0..5 {
        let id = format!("260101-{index:03}");
        add_item(&remote.teammate().join("queuestack"), &id, "New");
        remote.push();

        thread::scope(|scope| {
            let threads: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| remote::fetch(&config, TIMEOUT)))
                .collect();
            for thread in threads {
                thread.join().unwrap().unwrap();
            }
        });
        assert_eq!(loaded_ids()[0].len(), index + 1);
    }
}

#[test]
fn test_background_fetch() {
    let remote = RemoteEnv::new(|_| {});
    add_item(&remote.teammate().join("queuestack"), "260101-AAA", "New");
    remote.push();

    let fetch = BackgroundFetch::start(&Config::load().unwrap(), TIMEOUT).unwrap();
    let deadline = Instant::now() + TIMEOUT;
    let result = loop {
        if let Some(result) = fetch.result() {
            break result;
        }
        assert!(Instant::now() < deadline, "the fetch is still running");
        thread::sleep(Duration::from_millis(10));
    };
    result.unwrap();
    assert_eq!(loaded_ids()[0], ["260101-AAA"]);

    git(
        remote.env.project_path(),
        &["branch", "--quiet", "--unset-upstream"],
    );
    assert!(BackgroundFetch::start(&Config::load().unwrap(), TIMEOUT).is_none());
}

/// Lets the project use a script instead of `ssh`
fn set_ssh_script(remote: &RemoteEnv, script: &str) {
    let path = remote.env.home_dir.path().join("fake-ssh");
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();

    let project = remote.env.project_path();
    let url = format!("ssh://example.invalid{}", remote.bare_repo().display());
    git(project, &["remote", "set-url", "origin", &url]);
    git(project, &["config", "ssh.variant", "simple"]);
    git(
        project,
        &["config", "core.sshCommand", path.to_str().unwrap()],
    );
}

#[test]
fn test_fetch_never_asks() {
    let remote = RemoteEnv::new(|_| {});
    // What ssh does if it needs a password
    set_ssh_script(
        &remote,
        r#"[ "$SSH_ASKPASS_REQUIRE" = force ] || exit 1
"$SSH_ASKPASS" "Password:" || echo "Permission denied" >&2
exit 255"#,
    );

    let error = remote::fetch(&Config::load().unwrap(), TIMEOUT).unwrap_err();
    assert!(error.to_string().contains("Permission denied"), "{error}");
}

#[test]
fn test_fetch_does_not_wait_for_daemon() {
    let remote = RemoteEnv::new(|_| {});
    let pid_file = remote.env.home_dir.path().join("pid");
    // Like a shared ssh connection, which stays open and may keep stderr
    let daemon = format!(
        "sleep 60 </dev/null >/dev/null &\necho $! > '{}'",
        pid_file.display()
    );
    let stop_daemon = || {
        let pid = fs::read_to_string(&pid_file).unwrap();
        let status = std::process::Command::new("kill")
            .arg(pid.trim())
            .status()
            .unwrap();
        assert!(status.success(), "the daemon isn't running");
    };
    add_item(&remote.teammate().join("queuestack"), "260101-AAA", "New");
    remote.push();

    set_ssh_script(&remote, &format!("{daemon}\neval \"$2\""));
    remote::fetch(&Config::load().unwrap(), TIMEOUT).unwrap();
    assert_eq!(loaded_ids()[0], ["260101-AAA"]);
    stop_daemon();

    set_ssh_script(
        &remote,
        &format!("{daemon}\necho 'Permission denied' >&2\nexit 255"),
    );
    let error = remote::fetch(&Config::load().unwrap(), TIMEOUT).unwrap_err();
    stop_daemon();
    assert!(error.to_string().contains("Permission denied"), "{error}");
}

#[test]
fn test_hanging_fetch_is_ended() {
    let remote = RemoteEnv::new(|_| {});
    let pid_file = remote.env.home_dir.path().join("pid");
    set_ssh_script(
        &remote,
        &format!("echo $$ > '{}'\nexec sleep 60", pid_file.display()),
    );

    // A slow machine may need longer to get to ssh
    let config = Config::load().unwrap();
    let pid = [2, 10, 30].into_iter().find_map(|seconds| {
        let start = Instant::now();
        let error = remote::fetch(&config, Duration::from_secs(seconds)).unwrap_err();
        assert!(error.to_string().contains("timed out"), "{error}");
        assert!(start.elapsed() < Duration::from_secs(seconds + 18));
        let pid = fs::read_to_string(&pid_file).ok()?;
        (!pid.is_empty()).then_some(pid)
    });
    let pid = pid.expect("ssh was never started");
    let is_running = || {
        std::process::Command::new("ps")
            .args(["-p", pid.trim()])
            .output()
            .unwrap()
            .status
            .success()
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while is_running() {
        assert!(Instant::now() < deadline, "ssh is still running");
        thread::sleep(Duration::from_millis(50));
    }
}

// =============================================================================
// Commands
// =============================================================================

/// Creates a project with items of every kind on the remote, which are fetched, but not pulled
fn setup_remote_items() -> RemoteEnv {
    let remote = RemoteEnv::new(|stack| {
        add_item(stack, "260101-AAA", "Known Task");
        add_item(stack, "260102-BBB", "Finished Task");
    });
    let stack = remote.teammate().join("queuestack");
    let path = add_item_with_status(&stack, "260103-CCC", "Open Task", "open", Some("bugs"));
    let content = fs::read_to_string(&path).unwrap();
    let content = content
        .replace("Test User", "Alice")
        .replace("  - label", "  - urgent")
        .replace("2026-01-09", "2026-01-10")
        .replace("Test item body", "Details");
    fs::write(&path, content).unwrap();
    remote.teammate_qs(&[
        "attachments",
        "add",
        "--id",
        "260103-CCC",
        "other.txt",
        "https://example.com",
    ]);
    add_item(&stack, "260104-DDD", "Another Task");
    let archive = stack.join(".archive");
    add_item_with_status(&archive, "260105-EEE", "Old Task", "closed", Some("bugs"));
    let templates = stack.join(".templates");
    add_item_with_status(&templates, "260106-FFF", "Bug Report", "template", None);
    add_item_with_status(
        &templates,
        "260107-GGG",
        "Idea",
        "template",
        Some("features"),
    );
    remote.teammate_qs(&["close", "--id", "260102-BBB"]);
    remote.push();
    remote.plain_fetch();
    remote
}

/// Runs a command that prints paths and returns the IDs in the filenames
fn listed_ids(env: &TestEnv, args: &[&str]) -> Vec<String> {
    let output = qs_stdout(env, &[args, &["--no-interactive"]].concat());
    output
        .lines()
        .map(|line| {
            let name = Path::new(line).file_name().unwrap().to_str().unwrap();
            name.chars().take("260101-AAA".len()).collect()
        })
        .collect()
}

/// Returns the path of a remote item, as printed for scripts
fn listed_path(env: &TestEnv, args: &[&str]) -> String {
    let output = qs_stdout(env, &[args, &["--no-interactive"]].concat());
    let mut lines = output.lines();
    let path = lines.next().unwrap().to_string();
    assert_eq!(lines.next(), None);
    path
}

#[test]
fn test_list_remote() {
    let remote = setup_remote_items();
    let list = |args: &[&str]| listed_ids(&remote.env, &[&["list", "--remote"], args].concat());

    assert_eq!(list(&[]), ["260103-CCC", "260104-DDD"]);
    assert_eq!(list(&["--closed"]), ["260102-BBB", "260105-EEE"]);
    assert_eq!(list(&["--templates"]), ["260106-FFF", "260107-GGG"]);
}

#[test]
fn test_list_remote_with_filters() {
    let remote = setup_remote_items();
    let list = |args: &[&str]| listed_ids(&remote.env, &[&["list", "--remote"], args].concat());

    assert_eq!(list(&["--label", "urgent"]), ["260103-CCC"]);
    assert_eq!(list(&["--author", "alice"]), ["260103-CCC"]);
    assert_eq!(list(&["--category", "bugs"]), ["260103-CCC"]);
    assert_eq!(list(&["--category", "uncategorized"]), ["260104-DDD"]);
    assert_eq!(list(&["--closed", "--category", "bugs"]), ["260105-EEE"]);
    assert_eq!(
        list(&["--templates", "--category", "features"]),
        ["260107-GGG"]
    );
    assert_eq!(list(&["--sort", "title"]), ["260104-DDD", "260103-CCC"]);
    assert_eq!(list(&["--sort", "date"]), ["260103-CCC", "260104-DDD"]);
}

#[test]
fn test_search_remote() {
    let remote = setup_remote_items();
    let search = |args: &[&str]| listed_ids(&remote.env, &[&["search", "--remote"], args].concat());

    assert_eq!(search(&["task"]), ["260103-CCC", "260104-DDD"]);
    assert_eq!(search(&["open"]), ["260103-CCC"]);
    assert_eq!(search(&["task", "--closed"]), ["260102-BBB", "260105-EEE"]);
    assert_eq!(search(&["details", "--full-text"]), ["260103-CCC"]);
    for query in ["details", "known"] {
        qs_cmd(&remote.env)
            .args(["search", query, "--remote", "--no-interactive"])
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicate::str::contains("No items found"));
    }
}

#[test]
fn test_remote_items_are_only_listed_with_flag() {
    let remote = setup_remote_items();
    let env = &remote.env;

    assert_eq!(listed_ids(env, &["list"]), ["260101-AAA", "260102-BBB"]);
    assert_eq!(
        listed_ids(env, &["search", "task"]),
        ["260101-AAA", "260102-BBB"]
    );
    for args in [["list", "--closed"], ["list", "--templates"]] {
        let output = qs_stdout(env, &[&args[..], &["--no-interactive"]].concat());
        assert!(!output.contains(".md"), "{output}");
    }
    let labels = qs_stdout(env, &["list", "--labels", "--no-interactive"]);
    assert_eq!(labels, "label\n");
}

#[test]
fn test_interactive_lists_include_remote_items() {
    let _remote = setup_remote_items();
    let config = Config::load().unwrap();
    let listed = |source, status| {
        let remote = load_remote(&config, source, true).unwrap();
        let criteria = FilterCriteria::default();
        let mut items = collect_items(&config, source, status, &criteria, remote.as_ref());
        sort_items(&mut items, SortBy::Id);
        items
            .iter()
            .map(|listed| (listed.item.id().to_string(), listed.origin))
            .collect::<Vec<_>>()
    };
    let expected = |items: &[(&str, Origin)]| {
        let items = items.iter();
        items
            .map(|&(id, origin)| (id.to_string(), origin))
            .collect::<Vec<_>>()
    };

    let remote_only = Source::Remote { fetch: false };
    assert_eq!(
        listed(Source::Local, StatusFilter::Open),
        expected(&[
            ("260101-AAA", Origin::Local),
            ("260102-BBB", Origin::ClosedOnRemote),
            ("260103-CCC", Origin::Remote),
            ("260104-DDD", Origin::Remote),
        ])
    );
    assert_eq!(
        listed(Source::Local, StatusFilter::Closed),
        expected(&[("260105-EEE", Origin::Remote)])
    );
    assert_eq!(
        listed(remote_only, StatusFilter::Open),
        expected(&[
            ("260103-CCC", Origin::Remote),
            ("260104-DDD", Origin::Remote)
        ])
    );
    assert_eq!(
        listed(remote_only, StatusFilter::Closed),
        expected(&[
            ("260102-BBB", Origin::Remote),
            ("260105-EEE", Origin::Remote)
        ])
    );
}

#[test]
fn test_remote_flags_that_do_not_fit() {
    let env = setup_test_env();
    for args in [
        &["list", "--fetch"][..],
        &["search", "task", "--fetch"],
        &["list", "--remote", "--labels"],
        &["list", "--remote", "--categories"],
        &["list", "--remote", "--meta", "--id", "26"],
        &["list", "--remote", "--attachments", "--id", "26"],
    ] {
        qs_cmd(&env).args(args).assert().code(2);
    }
}

#[test]
fn test_list_and_search_with_fetch() {
    for args in [&["list", "--remote"][..], &["search", "new", "--remote"]] {
        let remote = RemoteEnv::new(|_| {});
        add_item(&remote.teammate().join("queuestack"), "260101-AAA", "New");
        remote.push();

        qs_cmd(&remote.env)
            .args(args)
            .assert()
            .stdout(predicate::str::contains(".md").not());
        let with_fetch = [args, &["--fetch"]].concat();
        assert_eq!(listed_ids(&remote.env, &with_fetch), ["260101-AAA"]);
        assert_eq!(listed_ids(&remote.env, args), ["260101-AAA"]);
    }
}

#[test]
fn test_list_and_search_with_failing_fetch() {
    let remote = setup_remote_items();
    let missing = remote.teammate().join("missing.git");
    git(
        remote.env.project_path(),
        &["remote", "set-url", "origin", missing.to_str().unwrap()],
    );

    for args in [&["list", "--remote"][..], &["search", "task", "--remote"]] {
        qs_cmd(&remote.env)
            .args(args)
            .arg("--fetch")
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicate::str::contains("missing.git"));
        assert_eq!(listed_ids(&remote.env, args), ["260103-CCC", "260104-DDD"]);
    }
}

#[test]
fn test_list_and_search_without_upstream() {
    let assert_empty = |env: &TestEnv| {
        assert_eq!(
            qs_stdout(env, &["list", "--remote", "--fetch"]),
            "No items found.\n"
        );
        qs_cmd(env)
            .args(["search", "task", "--remote", "--fetch"])
            .assert()
            .code(1)
            .stderr(predicate::str::contains("No items found"));
    };

    let env = setup_test_env_non_interactive();
    isolate_git(&env);
    assert_empty(&env);

    git(env.project_path(), &["init", "--quiet"]);
    assert_empty(&env);
}

#[test]
fn test_details_of_remote_item() {
    let remote = setup_remote_items();
    let env = &remote.env;
    let path = listed_path(env, &["list", "--remote", "--category", "bugs"]);

    let meta = qs_stdout(env, &["list", "--meta", "--file", &path]);
    assert!(meta.starts_with("id: 260103-CCC\n"), "{meta}");
    assert!(meta.contains("\ncategory: bugs\n"), "{meta}");
    assert_eq!(
        qs_stdout(env, &["list", "--attachments", "--file", &path]),
        "1-other.txt\nhttps://example.com\n"
    );

    let path = listed_path(env, &["search", "another", "--remote"]);
    let meta = qs_stdout(env, &["list", "--meta", "--file", &path]);
    assert!(!meta.contains("category"), "{meta}");
}

/// Returns the paths and contents of all files in a directory
fn read_tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<_> = walkdir::WalkDir::new(dir)
        .into_iter()
        .map(|entry| entry.unwrap().into_path())
        .map(|path| (path.clone(), fs::read(path).unwrap_or_default()))
        .collect();
    files.sort();
    files
}

#[test]
fn test_remote_items_cannot_be_changed() {
    let remote = setup_remote_items();
    let env = &remote.env;
    let project = env.project_path();
    let open = listed_path(env, &["list", "--remote", "--category", "bugs"]);
    let closed = listed_path(env, &["search", "old", "--remote", "--closed"]);
    let closed_on_remote = listed_path(env, &["search", "finished", "--remote", "--closed"]);

    // The same file, but not spelled like in the output
    let canonical_project = project.canonicalize().unwrap();
    let relative = Path::new(&open)
        .canonicalize()
        .unwrap()
        .strip_prefix(canonical_project)
        .unwrap()
        .to_path_buf();
    let relative = format!("queuestack/../{}", relative.display());

    let mirrors = read_tree(&mirrors_dir(project));
    let stack = read_tree(&env.stack_path());
    for args in [
        &["update", "--title", "Changed", "--file", &open][..],
        &["update", "--category", "other", "--file", &open],
        &["update", "--label", "new", "--file", &relative],
        &["update", "--label", "new", "--file", &closed_on_remote],
        &["close", "--file", &open],
        &["close", "--file", &relative],
        &["reopen", "--file", &closed],
        &["reopen", "--file", &closed_on_remote],
        &["attachments", "add", "--file", &open, "other.txt"],
        &["attachments", "remove", "--file", &open, "1"],
    ] {
        qs_cmd(env)
            .args(args)
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicate::str::contains("pulled"));
    }
    assert_eq!(read_tree(&mirrors_dir(project)), mirrors);
    assert_eq!(read_tree(&env.stack_path()), stack);

    // The local item with the same ID stays editable
    qs_cmd(env)
        .args(["close", "--id", "260102-BBB"])
        .assert()
        .success();
}

/// The mirror of a worktree isn't in the git directory of the main one
#[test]
fn test_remote_item_of_other_worktree_cannot_be_changed() {
    let remote = setup_remote_items();
    let dir = tempfile::tempdir().unwrap();
    let worktree = dir.path().join("worktree");
    let path = worktree.to_str().unwrap();
    let project = remote.env.project_path();
    git(
        project,
        &["worktree", "add", "--quiet", "-b", "linked", path],
    );
    git(&worktree, &["branch", "--quiet", "-u", "origin/main"]);

    let output = qs_cmd(&remote.env)
        .current_dir(&worktree)
        .args(["list", "--remote", "--category", "bugs"])
        .assert()
        .success();
    let path = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(Path::new(path.trim()).is_absolute());

    qs_cmd(&remote.env)
        .args(["close", "--file", path.trim()])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("pulled"));
    assert!(Path::new(path.trim()).exists());
}

/// The path looks similar to the one of a mirror
#[test]
fn test_category_called_remote() {
    let env = setup_test_env();
    let path = create_test_item(&env, "260101-AAA", "Task", "open", &[], Some("remote"));
    let path = path.to_str().unwrap();

    let meta = qs_stdout(&env, &["list", "--meta", "--file", path]);
    assert!(meta.contains("\ncategory: remote\n"), "{meta}");
    qs_cmd(&env)
        .args(["close", "--file", path])
        .assert()
        .success();
}
