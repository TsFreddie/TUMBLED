use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCommit {
    pub hash: String,
    pub short: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitStatusEntry {
    pub status: String,
    pub path: String,
    pub original_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitFileChange {
    pub status: String,
    pub path: String,
    pub original_path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitHead {
    pub branch: String,
    pub short: String,
    pub subject: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphPath {
    pub codepoint: u32,
    pub suffix: Option<String>,
}

/// Find the work-tree root that contains start.
pub fn discover(start: &Path) -> Result<PathBuf, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(start)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .map_err(|err| format!("无法执行 git：{err}"))?;
    if !output.status.success() {
        return Err(git_error("rev-parse", &output.stderr));
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if text.is_empty() {
        return Err("git 没有返回仓库根目录".to_owned());
    }
    Ok(PathBuf::from(text))
}

pub fn relative_path(repo: &Path, path: &Path) -> Result<String, String> {
    if let Ok(relative) = path.strip_prefix(repo) {
        return Ok(path_for_git(relative));
    }
    let canonical_repo = fs::canonicalize(repo)
        .map_err(|_| format!("{} 不在 git 仓库 {} 中", path.display(), repo.display()))?;
    let canonical_path = canonical_path(path)
        .map_err(|_| format!("{} 不在 git 仓库 {} 中", path.display(), repo.display()))?;
    let relative = canonical_path
        .strip_prefix(&canonical_repo)
        .map_err(|_| format!("{} 不在 git 仓库 {} 中", path.display(), repo.display()))?;
    Ok(path_for_git(relative))
}

fn canonical_path(path: &Path) -> std::io::Result<PathBuf> {
    if path.exists() {
        return fs::canonicalize(path);
    }
    let file_name = path
        .file_name()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "missing file name"))?;
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "missing parent"))?;
    Ok(fs::canonicalize(parent)?.join(file_name))
}

pub fn head(repo: &Path) -> Result<GitHead, String> {
    let branch = run_git_text(repo, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let branch = if branch.is_empty() {
        "（无提交）".to_owned()
    } else if branch == "HEAD" {
        "detached HEAD".to_owned()
    } else {
        branch
    };
    let log = run_git_text(
        repo,
        &["log", "-1", "--date=short", "--format=%h%x1f%s", "HEAD"],
    );
    match log {
        Ok(text) if !text.is_empty() => {
            let mut parts = text.splitn(2, '\x1f');
            Ok(GitHead {
                branch,
                short: parts.next().unwrap_or_default().to_owned(),
                subject: parts.next().unwrap_or_default().to_owned(),
            })
        }
        _ => Ok(GitHead {
            branch,
            short: String::new(),
            subject: "尚无提交".to_owned(),
        }),
    }
}

pub fn status(repo: &Path) -> Result<Vec<GitStatusEntry>, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["status", "--porcelain=v1", "-z", "--untracked-files=normal"])
        .output()
        .map_err(|err| format!("无法执行 git：{err}"))?;
    if !output.status.success() {
        return Err(git_error("status", &output.stderr));
    }
    Ok(parse_status_output(&output.stdout))
}

pub fn log(repo: &Path, path: Option<&str>, limit: usize) -> Result<Vec<GitCommit>, String> {
    let mut args = vec![
        "log".to_owned(),
        "--date=short".to_owned(),
        "--format=%H%x1f%h%x1f%an%x1f%ad%x1f%s%x1e".to_owned(),
        "-n".to_owned(),
        limit.max(1).to_string(),
    ];
    if let Some(path) = path {
        args.push("--".to_owned());
        args.push(path.to_owned());
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(&refs)
        .output()
        .map_err(|err| format!("无法执行 git：{err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // An empty repository has no history yet; that is a valid state for the
        // browser rather than an error.
        if stderr.contains("does not have any commits yet")
            || stderr.contains("your current branch")
            || stderr.contains("bad default revision")
        {
            return Ok(Vec::new());
        }
        return Err(git_error("log", &output.stderr));
    }
    Ok(parse_log_output(&String::from_utf8_lossy(&output.stdout)))
}

pub fn changed_files(repo: &Path, commit: &str) -> Result<Vec<GitFileChange>, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args([
            "diff-tree",
            "--root",
            "--no-commit-id",
            "--name-status",
            "-r",
            "-M",
            "-z",
            commit,
        ])
        .output()
        .map_err(|err| format!("无法执行 git：{err}"))?;
    if !output.status.success() {
        return Err(git_error("diff-tree", &output.stderr));
    }
    Ok(parse_name_status_output(&output.stdout))
}

/// Return the bytes of path at commit. Ok(None) means the path does not exist
/// in that commit (for example the commit deleted the file).
pub fn file_at(repo: &Path, commit: &str, path: &str) -> Result<Option<Vec<u8>>, String> {
    let spec = format!("{commit}:{path}");
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["cat-file", "blob", &spec])
        .output()
        .map_err(|err| format!("无法执行 git：{err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("does not exist")
            || stderr.contains("exists on disk, but not in")
            || stderr.contains("Not a valid object name")
            || stderr.contains("path not found")
        {
            return Ok(None);
        }
        return Err(git_error("cat-file", &output.stderr));
    }
    Ok(Some(output.stdout))
}

pub fn current_file(repo: &Path, path: &str) -> Result<Option<Vec<u8>>, String> {
    let full = safe_join(repo, path)?;
    match fs::read(&full) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("{}: {err}", full.display())),
    }
}

pub fn restore_file(repo: &Path, path: &str, bytes: &[u8]) -> Result<(), String> {
    let full = safe_join(repo, path)?;
    if let Ok(metadata) = fs::symlink_metadata(&full)
        && metadata.file_type().is_symlink()
    {
        return Err(format!("拒绝覆盖符号链接：{}", full.display()));
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
        let canonical_repo =
            fs::canonicalize(repo).map_err(|err| format!("{}: {err}", repo.display()))?;
        let canonical_parent =
            fs::canonicalize(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
        if !canonical_parent.starts_with(&canonical_repo) {
            return Err(format!("拒绝写入仓库外路径：{}", full.display()));
        }
    }
    fs::write(&full, bytes).map_err(|err| format!("{}: {err}", full.display()))
}

/// Parse glyphs/12345.txt and glyphs/12345-TC.txt paths. Returns None for files
/// outside a glyphs directory or names that are not codepoints.
pub fn parse_glyph_path(path: &str) -> Option<GlyphPath> {
    let path = Path::new(path);
    if path.parent()?.file_name()?.to_str()? != "glyphs" {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let mut parts = stem.splitn(2, '-');
    let codepoint = parts.next()?.parse::<u32>().ok()?;
    let suffix = parts
        .next()
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    Some(GlyphPath { codepoint, suffix })
}

fn run_git_text(repo: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|err| format!("无法执行 git：{err}"))?;
    if !output.status.success() {
        return Err(git_error(args.first().unwrap_or(&"git"), &output.stderr));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn git_error(command: &str, stderr: &[u8]) -> String {
    let message = String::from_utf8_lossy(stderr);
    let message = message.trim();
    if message.is_empty() {
        format!("git {command} 失败")
    } else {
        format!("git {command}：{message}")
    }
}

fn safe_join(repo: &Path, path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(path);
    if relative.is_absolute()
        || relative.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(format!("拒绝访问仓库外路径：{path}"));
    }
    Ok(repo.join(relative))
}

fn path_for_git(path: &Path) -> String {
    path.components()
        .filter_map(|part| match part {
            Component::Normal(value) => Some(value.to_string_lossy()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn parse_log_output(text: &str) -> Vec<GitCommit> {
    text.split('\x1e')
        .filter_map(|record| {
            let record = record.trim_matches(['\n', '\r']);
            if record.is_empty() {
                return None;
            }
            let mut fields = record.split('\x1f');
            let hash = fields.next()?.to_owned();
            let short = fields.next()?.to_owned();
            let author = fields.next()?.to_owned();
            let date = fields.next()?.to_owned();
            let subject = fields.next().unwrap_or_default().to_owned();
            Some(GitCommit {
                hash,
                short,
                author,
                date,
                subject,
            })
        })
        .collect()
}

fn parse_status_output(bytes: &[u8]) -> Vec<GitStatusEntry> {
    let mut entries = Vec::new();
    let parts: Vec<&[u8]> = bytes.split(|byte| *byte == 0).collect();
    let mut index = 0;
    while index < parts.len() {
        let part = parts[index];
        index += 1;
        if part.len() < 4 {
            continue;
        }
        let status = String::from_utf8_lossy(&part[..2]).into_owned();
        let path = String::from_utf8_lossy(&part[3..]).into_owned();
        let mut original_path = None;
        if (status.starts_with('R') || status.starts_with('C'))
            && let Some(original) = parts.get(index)
            && !original.is_empty()
        {
            original_path = Some(String::from_utf8_lossy(original).into_owned());
            index += 1;
        }
        entries.push(GitStatusEntry {
            status,
            path,
            original_path,
        });
    }
    entries
}

fn parse_name_status_output(bytes: &[u8]) -> Vec<GitFileChange> {
    let mut changes = Vec::new();
    let parts: Vec<&[u8]> = bytes.split(|byte| *byte == 0).collect();
    let mut index = 0;
    while index < parts.len() {
        let status_part = parts[index];
        index += 1;
        if status_part.is_empty() {
            continue;
        }
        let status = String::from_utf8_lossy(status_part).into_owned();
        if status.starts_with('R') || status.starts_with('C') {
            if index + 1 >= parts.len() {
                break;
            }
            let original = String::from_utf8_lossy(parts[index]).into_owned();
            let path = String::from_utf8_lossy(parts[index + 1]).into_owned();
            index += 2;
            changes.push(GitFileChange {
                status,
                path,
                original_path: Some(original),
            });
        } else {
            if index >= parts.len() {
                break;
            }
            let path = String::from_utf8_lossy(parts[index]).into_owned();
            index += 1;
            changes.push(GitFileChange {
                status,
                path,
                original_path: None,
            });
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_log_records() {
        let text = "aaa\x1fa\x1fAlice\x1f2026-01-02\x1ffirst\x1ebbb\x1fb\x1fBob\x1f2026-01-03\x1fsecond\n\x1e";
        let commits = parse_log_output(text);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].short, "a");
        assert_eq!(commits[1].subject, "second");
    }

    #[test]
    fn parses_porcelain_status_with_rename() {
        let input = b" M glyphs/1.txt\0R  glyphs/new.txt\0glyphs/old.txt\0?? glyphs/2.txt\0";
        let entries = parse_status_output(input);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].status, " M");
        assert_eq!(entries[1].original_path.as_deref(), Some("glyphs/old.txt"));
        assert_eq!(entries[2].status, "??");
    }

    #[test]
    fn parses_name_status_with_rename() {
        let input = b"M\0glyphs/1.txt\0R100\0glyphs/old.txt\0glyphs/new.txt\0";
        let changes = parse_name_status_output(input);
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[1].path, "glyphs/new.txt");
        assert_eq!(changes[1].original_path.as_deref(), Some("glyphs/old.txt"));
    }

    #[test]
    fn parses_glyph_paths() {
        assert_eq!(
            parse_glyph_path("fonts/TUMBLED_24/glyphs/19998-TC.txt"),
            Some(GlyphPath {
                codepoint: 19998,
                suffix: Some("TC".to_owned())
            })
        );
        assert_eq!(
            parse_glyph_path("fonts/TUMBLED_24/glyphs/19998.txt"),
            Some(GlyphPath {
                codepoint: 19998,
                suffix: None
            })
        );
        assert!(parse_glyph_path("fonts/TUMBLED_24/font.json").is_none());
    }

    #[test]
    fn reads_history_from_a_real_repository() {
        let dir = std::env::temp_dir().join(format!("tumbled-gui-git-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("glyphs")).unwrap();
        fs::write(dir.join("glyphs/1.txt"), "4 0 0\n#").unwrap();
        let git = |args: &[&str]| {
            let status = Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {:?} failed", args);
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "first"]);
        fs::write(dir.join("glyphs/1.txt"), "4 0 0\n##").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "second"]);

        let repo = discover(&dir).unwrap();
        let head = head(&repo).unwrap();
        assert!(!head.short.is_empty());
        assert_eq!(head.subject, "second");
        let history = log(&repo, Some("glyphs/1.txt"), 10).unwrap();
        assert_eq!(history.len(), 2);
        let first = file_at(&repo, &history[1].hash, "glyphs/1.txt")
            .unwrap()
            .unwrap();
        assert_eq!(std::str::from_utf8(&first).unwrap(), "4 0 0\n#");
        let changes = changed_files(&repo, &history[0].hash).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].path, "glyphs/1.txt");
        fs::write(dir.join("glyphs/1.txt"), "4 0 0\n###").unwrap();
        let statuses = status(&repo).unwrap();
        assert_eq!(statuses.len(), 1);
        assert!(statuses[0].status.contains('M'));
        let glyph = parse_glyph_path("glyphs/1.txt").unwrap();
        assert_eq!(glyph.codepoint, 1);
        restore_file(&repo, "glyphs/1.txt", &first).unwrap();
        assert_eq!(
            std::str::from_utf8(&fs::read(dir.join("glyphs/1.txt")).unwrap()).unwrap(),
            "4 0 0\n#"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_join_rejects_parent_paths() {
        assert!(safe_join(Path::new("/tmp/repo"), "../etc/passwd").is_err());
        assert!(safe_join(Path::new("/tmp/repo"), "glyphs/1.txt").is_ok());
    }
}
