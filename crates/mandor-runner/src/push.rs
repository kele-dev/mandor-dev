//! Sends the commits of the folder's branch to GitHub, and takes in what is newer there.
//!
//! Only the user starts this, after the window has shown which commits go where. Mandor never
//! sends by itself and never forces: what GitHub has and this folder has not stays. Git uses
//! its own login, which Mandor does not read.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mandor_core::{ErrorKind, MandorError, tr};
use serde::Serialize;

use crate::Runner;
use crate::commit::{in_between, no, said};
use crate::prepare::identity;
use crate::safe::ApplyLock;
use crate::worktree::{self, Git, Located, looks_secret, text};

/// Checks that a project runs before a push count too.
const PUSH_TIMEOUT: Duration = Duration::from_secs(4 * 60);
/// Commits whose words are shown; the others are counted.
const SHOWN: usize = 50;
/// Commits that are looked through for the marks on the cards.
const LOOKED: &str = "--max-count=5000";

/// Which of some commits GitHub has, as far as this computer knows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Sent {
    /// `owner/name` on GitHub. Empty when the folder has no such place.
    pub repo: String,
    pub sent: Vec<String>,
    /// On the branch, and not there yet.
    pub waiting: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OneCommit {
    pub id: String,
    pub subject: String,
}

/// What a push would send, for the question before it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PushPlan {
    pub repo: String,
    pub branch: String,
    /// The branch on GitHub.
    pub target: String,
    /// The newest commit that goes: exactly this one is sent, whatever comes after the question.
    pub head: String,
    /// The newest first, at most [`SHOWN`].
    pub commits: Vec<OneCommit>,
    pub count: usize,
    /// GitHub has commits of this branch that are not here. Nothing can be sent before they are.
    pub newer: bool,
    /// The branch is not on GitHub yet.
    pub first: bool,
    /// Files in these commits that look like secrets.
    pub secrets: Vec<String>,
}

/// Where the branch goes.
struct Place {
    git: Git,
    root: PathBuf,
    remote: String,
    /// What git sends to. It can hold a password, so it is never shown.
    url: String,
    repo: String,
    branch: String,
    target: String,
    has_upstream: bool,
}

impl Place {
    /// What this computer knows of the branch on GitHub.
    fn tracking(&self) -> String {
        format!("refs/remotes/{}/{}", self.remote, self.target)
    }

    async fn out(&self, args: &[&str]) -> Result<Option<String>, MandorError> {
        let out = self.git.run(&self.root, args).await?;
        Ok(out.ok.then(|| text(&out.stdout).trim().to_string()))
    }

    async fn ask(&self, args: &[&str], what: &str) -> Result<String, MandorError> {
        let out = self.git.must(&self.root, args, what).await?;
        Ok(text(&out).trim().to_string())
    }

    /// The commit that GitHub has on the branch right now, by asking it.
    async fn there(&self) -> Result<Option<String>, MandorError> {
        let name = format!("refs/heads/{}", self.target);
        let args = ["ls-remote", "--", &self.url, &name];
        let out = self.git.run(&self.root, &args).await?;
        if !out.ok {
            return Err(refused(&out.stderr));
        }
        let lines = text(&out.stdout);
        let mut found = lines.lines().filter_map(|l| l.split_once('\t'));
        Ok(found.find(|(_, n)| *n == name).map(|(id, _)| id.into()))
    }
}

impl Runner {
    /// Which of these commits GitHub has. Asks nobody: it goes by what git last heard.
    pub async fn sent(&self, cwd: &Path, ids: &[String]) -> Sent {
        let Ok(Some(place)) = self.github(cwd).await else {
            return Sent::default();
        };
        let tracking = place.tracking();
        let known = place.out(&["rev-parse", "-q", "--verify", &tracking]).await;
        let known = known.ok().flatten().is_some();
        let list = async |args: &[&str]| -> Vec<String> {
            let mut all = vec!["rev-list", LOOKED];
            all.extend(args);
            let out = place.out(&all).await.ok().flatten().unwrap_or_default();
            out.lines().map(str::to_string).collect()
        };
        let there = if known {
            list(&[&tracking]).await
        } else {
            vec![]
        };
        let remotes = format!("--remotes={}", place.remote);
        let here = if known {
            list(&["HEAD", "--not", &tracking]).await
        } else {
            list(&["HEAD", "--not", &remotes]).await
        };
        let of = |list: &[String]| {
            (ids.iter())
                .filter(|id| id.len() >= 4 && list.iter().any(|c| c.starts_with(id.as_str())))
                .cloned()
                .collect()
        };
        Sent {
            sent: of(&there),
            waiting: of(&here),
            repo: place.repo,
        }
    }

    /// What [`Runner::push_commits`] would send. Asks GitHub what it has, and changes nothing.
    pub async fn push_plan(&self, cwd: &Path) -> Result<PushPlan, MandorError> {
        let place = self.github(cwd).await?.ok_or_else(nowhere)?;
        let there = place.there().await?;
        let head = place
            .ask(&["rev-parse", "HEAD"], "read the last commit")
            .await?;
        // The commits that GitHub has: those of the branch, or, for a new branch, of any other.
        let remotes = format!("--remotes={}", place.remote);
        let mut newer = false;
        let known = match &there {
            Some(id) => {
                let args = ["merge-base", "--is-ancestor", id, &head];
                newer = !place.git.run(&place.root, &args).await?.ok;
                if newer { place.tracking() } else { id.clone() }
            }
            None => remotes,
        };
        let range = [head.as_str(), "--not", &known];
        let log = async |args: &[&str]| {
            let mut all = vec!["log", "-z"];
            all.extend(args);
            all.extend(range);
            place.out(&all).await
        };
        let shown = format!("--max-count={SHOWN}");
        let words = log(&["--format=%h %s", &shown]).await?.unwrap_or_default();
        let commits: Vec<OneCommit> = (words.split('\0'))
            .filter_map(|l| l.trim().split_once(' '))
            .map(|(id, subject)| OneCommit {
                id: id.into(),
                subject: subject.into(),
            })
            .collect();
        let mut count = vec!["rev-list", "--count"];
        count.extend(range);
        let count = place.out(&count).await?.and_then(|n| n.parse().ok());
        // Also what a later commit took out again: it stays readable on GitHub.
        let names = log(&["--format=", "--name-only"]).await?;
        let names = names.unwrap_or_default();
        let mut secrets: Vec<String> = (names.split('\0'))
            .map(str::trim)
            .filter(|p| !p.is_empty() && looks_secret(p))
            .map(str::to_string)
            .collect();
        secrets.sort();
        secrets.dedup();
        Ok(PushPlan {
            count: count.unwrap_or(commits.len()),
            commits,
            newer,
            first: there.is_none(),
            secrets,
            head,
            repo: place.repo,
            branch: place.branch,
            target: place.target,
        })
    }

    /// Sends the branch up to the commit `head`, which the user has seen. `target` is the
    /// branch on GitHub from the same question: when it is another one by now, nothing goes.
    pub async fn push_commits(
        &self,
        cwd: &Path,
        head: &str,
        target: &str,
        repo: &str,
    ) -> Result<(), MandorError> {
        let place = self.github(cwd).await?.ok_or_else(nowhere)?;
        let full = head.len() >= 40 && head.bytes().all(|b| b.is_ascii_hexdigit());
        let on = ["merge-base", "--is-ancestor", head, "HEAD"];
        if !full
            || place.target != target
            || place.repo != repo
            || !place.git.run(&place.root, &on).await?.ok
        {
            return Err(no(tr(
                "The branch changed after the question. Look at it again, then send.",
                "Branch-nya berubah setelah ditanyakan. Lihat lagi, lalu kirim.",
            )));
        }
        let refspec = format!("{head}:refs/heads/{target}");
        // Only these commits: no tags, no submodules, and no `+`, so nothing is overwritten.
        let args = [
            "push",
            "--no-follow-tags",
            "--recurse-submodules=check",
            "--",
            &place.remote,
            &refspec,
        ];
        let args = args.map(OsString::from).into();
        let out = place
            .git
            .run_with_hooks(&place.root, args, &[], PUSH_TIMEOUT)
            .await?;
        if !out.ok {
            return Err(refused(&out.stderr));
        }
        if !place.has_upstream {
            // So that `git pull` and `git status` know where it went. Without it the push is
            // still done.
            let to = format!("--set-upstream-to={}/{target}", place.remote);
            let _ = place.git.run(&place.root, &["branch", &to]).await;
        }
        Ok(())
    }

    /// Takes in the commits that GitHub has and this folder has not. When they clash, everything
    /// is as before and the error names the files.
    pub async fn take_newer(&self, cwd: &Path) -> Result<(), MandorError> {
        let place = self.github(cwd).await?.ok_or_else(nowhere)?;
        let data = self.data_dir().unwrap_or(Path::new(""));
        let _lock = ApplyLock::take(data).await?;
        if in_between(&place.git, &place.root).await? {
            return Err(no(tr(
                "Git is in the middle of a merge or a rebase here. Finish that first.",
                "Git di folder ini masih di tengah merge atau rebase. Selesaikan dulu.",
            )));
        }
        let from = format!("refs/heads/{0}:{1}", place.target, place.tracking());
        let args = ["fetch", "--no-tags", "--", &place.remote, &from];
        let got = place.git.run(&place.root, &args).await?;
        if !got.ok {
            return Err(refused(&got.stderr));
        }
        let who = identity(&place.git, &place.root).await.map_err(no)?;
        let tracking = place.tracking();
        let args = ["merge", "--ff", "--no-edit", "--no-stat", &tracking]
            .map(OsString::from)
            .into();
        let merged = place
            .git
            .run_with_hooks(&place.root, args, &who, PUSH_TIMEOUT)
            .await?;
        if merged.ok {
            return Ok(());
        }
        let clash = ["diff", "--name-only", "--diff-filter=U", "-z"];
        let files = place.out(&clash).await?.unwrap_or_default();
        let files: Vec<&str> = files.split('\0').filter(|f| !f.is_empty()).collect();
        if in_between(&place.git, &place.root).await? {
            place
                .ask(&["merge", "--abort"], "go back to before the merge")
                .await?;
        }
        if files.is_empty() {
            return Err(no(clean(&said(&format!(
                "{}\n{}",
                text(&merged.stdout),
                merged.stderr
            )))));
        }
        Err(no(tr!(
            "The commits on GitHub clash with yours in: {}. Nothing changed here. Merge them with git pull in a terminal, or ask an agent to.",
            "Commit di GitHub bentrok dengan punyamu di: {}. Tidak ada yang berubah di sini. Gabungkan dengan git pull di terminal, atau minta agen melakukannya.",
            files.join(", ")
        )))
    }

    /// The place on GitHub of the folder's branch; `None` when it has none.
    async fn github(&self, cwd: &Path) -> Result<Option<Place>, MandorError> {
        let data = self.data_dir().unwrap_or(Path::new(""));
        let Located { git, repo_root, .. } = worktree::locate(self.host(), data, cwd).await?;
        let get = async |args: &[&str]| -> Result<Option<String>, MandorError> {
            let out = git.run(&repo_root, args).await?;
            let words = text(&out.stdout).trim().to_string();
            Ok(Some(words).filter(|w| out.ok && !w.is_empty()))
        };
        let Some(branch) = get(&["symbolic-ref", "--short", "-q", "HEAD"]).await? else {
            return Ok(None);
        };
        let setting = async |name: &str| {
            let key = format!("branch.{branch}.{name}");
            get(&["config", &key]).await
        };
        let remotes = get(&["remote"]).await?.unwrap_or_default();
        let remotes: Vec<&str> = remotes.lines().collect();
        let chosen = setting("remote").await?;
        let upstream = setting("merge").await?;
        let upstream = upstream.and_then(|m| m.strip_prefix("refs/heads/").map(String::from));
        let remote = match chosen.as_deref() {
            Some(r) if remotes.contains(&r) => r,
            // "." is a branch that follows another one of this computer.
            _ if remotes.contains(&"origin") => "origin",
            _ => match remotes[..] {
                [one] => one,
                _ => return Ok(None),
            },
        }
        .to_string();
        let has_upstream = upstream.is_some() && chosen.as_deref() == Some(&remote);
        let urls = ["remote", "get-url", "--push", "--all", &remote];
        let urls = get(&urls).await?.unwrap_or_default();
        // A push to several places at once is not what the question could say.
        let mut urls = urls.lines();
        let (Some(url), None) = (urls.next(), urls.next()) else {
            return Ok(None);
        };
        Ok(repo_on_github(url).map(|repo| Place {
            url: url.into(),
            repo,
            target: upstream
                .filter(|_| has_upstream)
                .unwrap_or_else(|| branch.clone()),
            has_upstream,
            branch,
            remote,
            root: repo_root,
            git,
        }))
    }
}

/// `owner/name` of an address on github.com, without a login that stands in it.
fn repo_on_github(url: &str) -> Option<String> {
    // A folder stands in for GitHub in the tests below.
    if cfg!(test) && url.starts_with('/') {
        return Some("kawan/toko".into());
    }
    let (host, path) = match url.split_once("://") {
        Some((scheme, rest)) => {
            if !["https", "ssh"].contains(&scheme) {
                return None;
            }
            rest.split_once('/')?
        }
        // git@github.com:owner/name.git
        None => url.split_once(':')?,
    };
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.to_ascii_lowercase();
    if !["github.com", "www.github.com", "ssh.github.com"].contains(&host.as_str()) {
        return None;
    }
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let good = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    let (owner, name) = path.split_once('/')?;
    (good(owner) && good(name)).then(|| format!("{owner}/{name}"))
}

fn nowhere() -> MandorError {
    no(tr(
        "This branch has no place on GitHub yet.",
        "Branch ini belum punya tempat di GitHub.",
    ))
}

/// What git said when GitHub could not be reached or refused.
fn refused(words: &str) -> MandorError {
    let has = |all: &[&str]| all.iter().any(|w| words.contains(w));
    let why = if has(&[
        "could not read Username",
        "could not read Password",
        "Authentication failed",
        "Permission denied (publickey",
        "terminal prompts disabled",
    ]) {
        tr(
            "GitHub does not know the login of git on this computer. Sign in once, for example with git push in a terminal, then try again.",
            "GitHub belum mengenal login Git di komputer ini. Masuk sekali dulu, misalnya dengan git push di terminal, lalu coba lagi.",
        )
        .to_string()
    } else if has(&[
        "Could not resolve host",
        "Failed to connect",
        "Connection timed out",
    ]) {
        tr(
            "GitHub cannot be reached right now. Look at the connection, then try again.",
            "GitHub sedang tidak bisa dihubungi. Periksa koneksinya, lalu coba lagi.",
        )
        .to_string()
    } else if has(&["(fetch first)", "(non-fast-forward)"]) {
        tr(
            "GitHub got newer commits in the meantime. Nothing was sent.",
            "Sementara itu GitHub mendapat commit yang lebih baru. Belum ada yang terkirim.",
        )
        .to_string()
    } else {
        clean(&said(words))
    };
    MandorError::new(ErrorKind::Io, why)
}

/// An address in git's words can hold a login: `https://name:token@github.com`.
fn clean(words: &str) -> String {
    let mut out = String::new();
    let mut rest = words;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        out.push_str(before);
        let end = after
            .find(|c: char| c == '/' || c.is_whitespace() || c == '\'')
            .unwrap_or(after.len());
        let host = after[..end].rfind('@').map_or(0, |i| i + 1);
        out.push_str(&after[host..end]);
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use mandor_adapters::HostEnv;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        text(&out.stdout).trim().to_string()
    }

    /// A folder with one commit that "GitHub" has, and the clone of someone else.
    struct Two {
        all: tempfile::TempDir,
        runner: Runner,
    }

    impl Two {
        fn new() -> Self {
            let all = tempfile::tempdir().unwrap();
            let mut runner = Runner::new(HostEnv::from_process());
            runner.data_dir = Some(all.path().join("data"));
            let t = Self { all, runner };
            git(t.all.path(), &["init", "-q", "--bare", "-b", "main", "hub"]);
            git(t.all.path(), &["init", "-q", "-b", "main", "mine"]);
            t.commit("mine", "a.txt", "one\ntwo\nthree\n", "start");
            let hub = t.dir("hub").to_string_lossy().into_owned();
            git(&t.dir("mine"), &["remote", "add", "origin", &hub]);
            git(&t.dir("mine"), &["push", "-q", "-u", "origin", "main"]);
            git(t.all.path(), &["clone", "-q", "hub", "theirs"]);
            t
        }
        fn dir(&self, name: &str) -> PathBuf {
            self.all.path().join(name)
        }
        fn commit(&self, who: &str, file: &str, words: &str, subject: &str) -> String {
            let dir = self.dir(who);
            std::fs::write(dir.join(file), words).unwrap();
            git(&dir, &["add", "-A"]);
            git(&dir, &["commit", "-qm", subject]);
            git(&dir, &["rev-parse", "--short", "HEAD"])
        }
        fn hub(&self) -> String {
            git(&self.dir("hub"), &["log", "--format=%s", "main"])
        }
        async fn plan(&self) -> PushPlan {
            self.runner.push_plan(&self.dir("mine")).await.unwrap()
        }
        async fn send(&self, p: &PushPlan) -> Result<(), MandorError> {
            let mine = self.dir("mine");
            self.runner
                .push_commits(&mine, &p.head, &p.target, &p.repo)
                .await
        }
    }

    #[tokio::test]
    async fn only_the_commits_that_were_shown_are_sent() {
        let t = Two::new();
        assert_eq!(t.plan().await.count, 0);
        let one = t.commit("mine", "b.txt", "b\n", "Add b");
        let two = t.commit("mine", ".env", "KEY=1\n", "Add a key");
        let plan = t.plan().await;
        let ids: Vec<&str> = plan.commits.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, [&two, &one]);
        assert_eq!(plan.commits[1].subject, "Add b");
        assert_eq!((plan.count, plan.newer, plan.first), (2, false, false));
        assert_eq!((&*plan.repo, &*plan.branch), ("kawan/toko", "main"));
        assert_eq!(plan.secrets, [".env"]);
        // Asking sends nothing.
        assert_eq!(t.hub(), "start");
        let all = [one.clone(), two.clone()];
        let sent = t.runner.sent(&t.dir("mine"), &all).await;
        assert_eq!((sent.sent.len(), sent.waiting), (0, all.to_vec()));

        // One more commit and a tag after the question: neither goes along.
        t.commit("mine", "c.txt", "c\n", "Later");
        git(&t.dir("mine"), &["tag", "-am", "v", "v1"]);
        git(&t.dir("mine"), &["config", "push.followTags", "true"]);
        t.send(&plan).await.unwrap();
        assert_eq!(t.hub(), "Add a key\nAdd b\nstart");
        assert_eq!(git(&t.dir("hub"), &["tag"]), "");
        let sent = t.runner.sent(&t.dir("mine"), &all).await;
        assert_eq!((sent.sent, sent.waiting.len()), (all.to_vec(), 0));
    }

    #[tokio::test]
    async fn what_is_newer_on_github_is_never_overwritten() {
        let t = Two::new();
        t.commit("mine", "b.txt", "b\n", "Mine");
        let before = t.plan().await;
        t.commit("theirs", "a.txt", "ONE\ntwo\nthree\n", "Theirs");
        git(&t.dir("theirs"), &["push", "-q"]);
        assert!(t.plan().await.newer);
        // Sent on an older answer: refused, also with a force in the settings of git.
        let force = "+refs/heads/*:refs/heads/*";
        git(&t.dir("mine"), &["config", "remote.origin.push", force]);
        assert!(t.send(&before).await.is_err());
        assert_eq!(t.hub(), "Theirs\nstart");

        std::fs::write(t.dir("mine").join("note.txt"), "not saved\n").unwrap();
        t.runner.take_newer(&t.dir("mine")).await.unwrap();
        let words = std::fs::read_to_string(t.dir("mine").join("a.txt")).unwrap();
        assert!(words.starts_with("ONE"));
        assert_eq!(
            git(&t.dir("mine"), &["status", "--porcelain"]),
            "?? note.txt"
        );
        let plan = t.plan().await;
        assert!(!plan.newer);
        t.send(&plan).await.unwrap();
        assert!(t.hub().contains("Mine") && t.hub().contains("Theirs"));
    }

    #[tokio::test]
    async fn a_clash_leaves_everything_as_it_was() {
        let t = Two::new();
        t.commit("mine", "a.txt", "mine\ntwo\nthree\n", "Mine");
        t.commit("theirs", "a.txt", "theirs\ntwo\nthree\n", "Theirs");
        git(&t.dir("theirs"), &["push", "-q"]);
        let head = git(&t.dir("mine"), &["rev-parse", "HEAD"]);
        let why = t.runner.take_newer(&t.dir("mine")).await.unwrap_err();
        assert!(why.message.contains("a.txt"), "{}", why.message);
        assert_eq!(git(&t.dir("mine"), &["rev-parse", "HEAD"]), head);
        assert_eq!(git(&t.dir("mine"), &["status", "--porcelain"]), "");
    }

    #[tokio::test]
    async fn a_new_branch_goes_under_its_own_name() {
        let t = Two::new();
        git(&t.dir("mine"), &["checkout", "-q", "-b", "toko/baru"]);
        t.commit("mine", "b.txt", "b\n", "On a branch");
        let plan = t.plan().await;
        assert!(plan.first);
        assert_eq!((&*plan.target, plan.count), ("toko/baru", 1));
        t.send(&plan).await.unwrap();
        assert_eq!(t.hub(), "start");
        let up = git(&t.dir("mine"), &["rev-parse", "--abbrev-ref", "@{u}"]);
        assert_eq!(up, "origin/toko/baru");
        // The question was about another branch.
        git(&t.dir("mine"), &["checkout", "-q", "main"]);
        assert!(t.send(&plan).await.is_err());
        // Without a place there is no question.
        git(&t.dir("mine"), &["remote", "remove", "origin"]);
        assert!(t.runner.push_plan(&t.dir("mine")).await.is_err());
        assert_eq!(t.runner.sent(&t.dir("mine"), &[]).await, Sent::default());
    }

    #[test]
    fn only_addresses_of_github_count_and_a_login_in_one_is_not_shown() {
        for url in [
            "https://github.com/kele-dev/toko.git",
            "https://name:ghp_x@github.com/kele-dev/toko",
            "git@github.com:kele-dev/toko.git",
            "ssh://git@ssh.github.com:443/kele-dev/toko.git/",
        ] {
            assert_eq!(
                repo_on_github(url).as_deref(),
                Some("kele-dev/toko"),
                "{url}"
            );
        }
        for url in [
            "https://gitlab.com/a/b",
            "https://github.com.example/a/b",
            "https://github.com@example.com/a/b",
            "http://github.com/a/b",
            "https://github.com/a",
            "https://github.com/a/b/c",
            "C:\\repo\\a",
        ] {
            assert_eq!(repo_on_github(url), None, "{url}");
        }
        let words = "fatal: unable to access 'https://me:ghp_x@github.com/a/b/': no";
        let want = "fatal: unable to access 'https://github.com/a/b/': no";
        assert_eq!(clean(words), want);
        assert_eq!(
            clean("see https://github.com/a and me@b"),
            "see https://github.com/a and me@b"
        );
    }
}
