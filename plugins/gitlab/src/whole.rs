//! A merge request read whole (ESC-49): its description, its commits, its files and its discussions as threads with
//! their lines, from what GitLab's REST API v4 answers; and where a comment on lines goes, on the merge request's last
//! version (`versions`), its three commits and the line's place in the file's diff.
//!
//! Pure functions of GitLab's answers, so that their tests need no server; the calls are in `merges`.

use escouade_plugin_kit::errors::{HttpError, Refused};
use escouade_plugin_kit::forge::*;
use escouade_plugin_kit::tr;
use serde_json::{json, Value};

use crate::NAME;

/// The description of a merge request (`GET merge_requests/:iid`): its text, the commits of its tip and of its base
/// (`diff_refs`), when it last changed, its labels and its files as GitLab counts them (`changes_count`, « 1000+ » when
/// it stops counting: then not said).
pub fn description_of(m: &Value) -> PrDescription {
    let refs = &m["diff_refs"];
    PrDescription {
        body: m["description"].as_str().unwrap_or("").to_string(),
        head_sha: refs["head_sha"]
            .as_str()
            .or(m["sha"].as_str())
            .unwrap_or("")
            .to_string(),
        base_sha: refs["base_sha"].as_str().unwrap_or("").to_string(),
        updated: instant(&m["updated_at"]).unwrap_or(0),
        labels: m["labels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str().or(l["name"].as_str()))
            .map(str::to_string)
            .collect(),
        changed_files: m["changes_count"]
            .as_str()
            .and_then(|c| c.parse().ok())
            .or(m["changes_count"].as_u64())
            .unwrap_or(0),
        ..Default::default()
    }
}

/// A commit of `GET merge_requests/:iid/commits`: its author's name as git keeps it, its page on GitLab.
pub fn commit_of(c: &Value) -> PrCommit {
    PrCommit {
        sha: c["id"].as_str().unwrap_or("").to_string(),
        message: c["message"]
            .as_str()
            .or(c["title"].as_str())
            .unwrap_or("")
            .to_string(),
        author: c["author_name"].as_str().unwrap_or("?").to_string(),
        created: instant(&c["authored_date"])
            .or_else(|| instant(&c["created_at"]))
            .or_else(|| instant(&c["committed_date"]))
            .unwrap_or(0),
        url: c["web_url"]
            .as_str()
            .filter(|u| !u.is_empty())
            .map(str::to_string),
    }
}

/// The lines a diff of GitLab adds and removes (its hunks, without the files' headers).
fn counted(diff: &str) -> (u64, u64) {
    diff.lines()
        .fold((0, 0), |(a, d), l| match l.as_bytes().first() {
            Some(b'+') if !l.starts_with("+++ ") => (a + 1, d),
            Some(b'-') if !l.starts_with("--- ") => (a, d + 1),
            _ => (a, d),
        })
}

/// A file of `GET merge_requests/:iid/diffs` (or of the former `changes`): added, removed, renamed or modified, with
/// the lines its diff counts (none when GitLab left its diff out, too large). Its lines are git's, read by the core.
pub fn file_of(d: &Value) -> Option<PrFile> {
    let path = d["new_path"]
        .as_str()
        .or(d["old_path"].as_str())
        .filter(|p| !p.is_empty())?
        .to_string();
    let before = d["old_path"].as_str().unwrap_or("").to_string();
    let status = if d["deleted_file"] == true {
        FileStatus::Removed
    } else if d["new_file"] == true {
        FileStatus::Added
    } else if d["renamed_file"] == true || (!before.is_empty() && before != path) {
        FileStatus::Renamed
    } else {
        FileStatus::Modified
    };
    let (additions, deletions) = counted(d["diff"].as_str().unwrap_or(""));
    Some(PrFile {
        previous_path: (status == FileStatus::Renamed && !before.is_empty()).then_some(before),
        path,
        status,
        additions,
        deletions,
    })
}

fn line_of(v: &Value) -> Option<u32> {
    v.as_u64()
        .filter(|l| *l > 0)
        .and_then(|l| u32::try_from(l).ok())
}

/// Resolved: one of its notes can be, and all those that can are.
fn resolved(notes: &[&Value]) -> bool {
    let resolvable: Vec<_> = notes.iter().filter(|n| n["resolvable"] == true).collect();
    !resolvable.is_empty() && resolvable.iter().all(|n| n["resolved"] == true)
}

/// The threads people wrote, from `GET merge_requests/:iid/discussions`: on lines of a file (`position`: its new line,
/// or its old one for a line removed, a range by its `line_range`), or of the conversation, with their answers, open
/// or resolved. GitLab's own notes (`system`: a push, a label, an approval) are left out, and a discussion that holds
/// nothing else with them.
pub fn threads_of(list: &[Value]) -> Vec<ReviewThread> {
    list.iter()
        .filter_map(|d| {
            let id = d["id"].as_str()?;
            let notes: Vec<&Value> = d["notes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|n| n["system"] != true)
                .collect();
            let first = notes.first()?;
            let comments = notes
                .iter()
                .map(|n| {
                    let created = instant(&n["created_at"]).unwrap_or(0);
                    ThreadComment {
                        id: format!("{id}:{}", n["id"].as_u64().unwrap_or(0)),
                        author: n["author"]["username"].as_str().unwrap_or("?").to_string(),
                        body: n["body"].as_str().unwrap_or("").to_string(),
                        created,
                        updated: instant(&n["updated_at"])
                            .filter(|u| *u != created)
                            .unwrap_or(0),
                    }
                })
                .collect();
            let pos = &first["position"];
            let path = pos["new_path"]
                .as_str()
                .or(pos["old_path"].as_str())
                .filter(|p| !p.is_empty())
                .map(str::to_string);
            let new = line_of(&pos["new_line"]);
            let old = line_of(&pos["old_line"]);
            // A line removed has its old line alone: the base's side.
            let (side, line, key) = match (new, old) {
                (None, Some(o)) => (DiffSide::Left, Some(o), "old_line"),
                (n, _) => (DiffSide::Right, n, "new_line"),
            };
            let start = &pos["line_range"]["start"];
            let start_line = line_of(&start[key])
                .or_else(|| line_of(&start["new_line"]).or(line_of(&start["old_line"])))
                .filter(|s| line.is_some_and(|l| *s < l));
            Some(ReviewThread {
                id: id.to_string(),
                line: path.as_ref().and(line),
                start_line: path.as_ref().and(start_line),
                original_line: None,
                path,
                side,
                state: if resolved(&notes) {
                    ThreadState::Resolved
                } else {
                    ThreadState::Open
                },
                comments,
                excerpt: None,
            })
        })
        .collect()
}

/// Two ids of one commit, one of them perhaps abridged.
pub fn same_commit(a: &str, b: &str) -> bool {
    let n = a.len().min(b.len());
    n > 0 && a[..n].eq_ignore_ascii_case(&b[..n])
}

/// A comment on lines that has no place in the merge request as it is now: a 422, as GitHub says a line it cannot
/// resolve, so that the window says it and reads the diff again. Nothing is posted.
pub fn not_placed(why: String) -> anyhow::Error {
    HttpError {
        status: 422,
        message: tr!(
            "{NAME} : la ligne ne se place pas : {why}.",
            "{NAME}: the line can’t be placed: {why}."
        ),
    }
    .into()
}

/// A review's call that failed, with what went before it: GitLab's error kept (its status says what it is), its words
/// told what is already on the merge request.
pub fn after(went: &[String], e: anyhow::Error) -> anyhow::Error {
    let before = match went.is_empty() {
        true => tr!("Rien n'est parti.", "Nothing went."),
        false => {
            let list = went.join(", ");
            tr!(
                "Déjà parti sur la MR : {list}.",
                "Already on the merge request: {list}."
            )
        }
    };
    match e.downcast_ref::<HttpError>() {
        Some(h) => HttpError {
            status: h.status,
            message: format!("{} {before}", h.message),
        }
        .into(),
        None => match e.downcast_ref::<Refused>() {
            Some(r) => Refused(format!("{} {before}", r.0)).into(),
            None => anyhow::anyhow!("{e:#} {before}"),
        },
    }
}

/// What a line of a diff is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Added,
    Removed,
    Same,
}

/// The first line of a hunk's side (`-12,4` → 12).
fn hunk_start(part: &str) -> u32 {
    part[1..]
        .split(',')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// Where `line` of `side` is in a file's diff (GitLab's, its hunks alone): its old and new positions as GitLab counts
/// them (both always, the other one being where the line falls on that side, as its `line_code` says them) and what it
/// is. A line outside the hunks is unchanged, its other side shifted by the hunks before it.
pub fn place_in(diff: &str, side: DiffSide, line: u32) -> (u32, u32, Kind) {
    let (mut old, mut new) = (0u32, 0u32);
    let mut shift: i64 = 0;
    let mut in_hunk = false;
    let right = side == DiffSide::Right;
    for l in diff.lines() {
        if let Some(head) = l.strip_prefix("@@ ") {
            let mut parts = head.split(' ');
            let (a, c) = match (parts.next(), parts.next()) {
                (Some(a), Some(c)) if a.starts_with('-') && c.starts_with('+') => {
                    (hunk_start(a), hunk_start(c))
                }
                _ => continue,
            };
            // A hunk after the line: the line was outside the hunks.
            if (right && line < c) || (!right && line < a) {
                break;
            }
            // A side that starts at 0 (a file added or removed) stays at 0 until its first line, as GitLab counts it.
            (old, new) = (a, c);
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            continue;
        }
        match l.as_bytes().first() {
            Some(b'+') => {
                if right && new == line {
                    return (old, new, Kind::Added);
                }
                new += 1;
            }
            Some(b'-') => {
                if !right && old == line {
                    return (old, new, Kind::Removed);
                }
                old += 1;
            }
            Some(b'\\') => {}
            _ => {
                if (right && new == line) || (!right && old == line) {
                    return (old, new, Kind::Same);
                }
                old += 1;
                new += 1;
            }
        }
        shift = i64::from(new) - i64::from(old);
    }
    let other = |l: u32, by: i64| u32::try_from((i64::from(l) + by).max(1)).unwrap_or(1);
    match right {
        true => (other(line, -shift), line, Kind::Same),
        false => (line, other(line, shift), Kind::Same),
    }
}

/// GitLab's `line_code` of a line: the SHA-1 of its file's path, its old and its new positions.
pub fn line_code(path: &str, old: u32, new: u32) -> String {
    format!("{}_{old}_{new}", sha1_hex(path.as_bytes()))
}

/// SHA-1, for `line_code` alone (no secret is hashed here).
pub fn sha1_hex(data: &[u8]) -> String {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

/// A comment on lines as `Spot::position` takes it, from a `LineComment` or a review's `ReviewLine`.
pub struct LineSpot<'a> {
    pub path: &'a str,
    pub line: u32,
    pub start_line: Option<u32>,
    pub side: DiffSide,
}

/// Where comments on lines go: the merge request's last version (its number, counted from 1 as GitLab shows them), its
/// three commits and its files' diffs.
pub struct Spot {
    pub number: usize,
    pub base_sha: String,
    pub start_sha: String,
    pub head_sha: String,
    pub diffs: Vec<Value>,
}

impl Spot {
    /// The last version of `versions` (`GET merge_requests/:iid/versions`, the newest first), and the one whose tip is
    /// `commit` (the tip the user read; empty: now): read on a version that is no longer the last, the line cannot be
    /// placed, said with both numbers.
    pub fn last_of(versions: &[Value], commit: &str) -> anyhow::Result<(u64, usize)> {
        let mut ids: Vec<(u64, &Value)> = versions
            .iter()
            .filter_map(|v| v["id"].as_u64().map(|id| (id, v)))
            .collect();
        ids.sort_by_key(|(id, _)| *id);
        let Some((last, last_v)) = ids.last() else {
            return Err(not_placed(tr!(
                "la MR n'a pas de version",
                "the merge request has no version"
            )));
        };
        let count = ids.len();
        if !commit.is_empty()
            && !last_v["head_commit_sha"]
                .as_str()
                .is_some_and(|c| same_commit(c, commit))
        {
            let read = ids.iter().position(|(_, v)| {
                v["head_commit_sha"]
                    .as_str()
                    .is_some_and(|c| same_commit(c, commit))
            });
            let was = read
                .map(|n| (n + 1).to_string())
                .unwrap_or_else(|| "?".into());
            return Err(not_placed(tr!(
                "la MR a changé depuis ta lecture (version {count}, tu as lu la {was}). Relis-la",
                "the merge request changed since you read it (version {count}, you read {was}). Read it again"
            )));
        }
        Ok((*last, count))
    }

    /// The diff of `path` in the version: the file it is now (or was, for the base's side).
    fn diff_of(&self, path: &str, side: DiffSide) -> anyhow::Result<&Value> {
        let by = |key: &str| self.diffs.iter().find(|d| d[key].as_str() == Some(path));
        let found = match side {
            DiffSide::Right => by("new_path"),
            DiffSide::Left => by("old_path").or_else(|| by("new_path")),
        };
        found.ok_or_else(|| {
            let n = self.number;
            not_placed(tr!(
                "{path} n'est pas dans les changements de la version {n}",
                "{path} isn’t among the changes of version {n}"
            ))
        })
    }

    /// The `position` of a discussion on lines (`position_type: text`): the version's three commits, the file's paths,
    /// its line on its side (both lines for one left unchanged, as GitLab asks), and its `line_range` when it holds
    /// several.
    pub fn position(&self, l: &LineSpot<'_>) -> anyhow::Result<Value> {
        let d = self.diff_of(l.path, l.side)?;
        let new_path = d["new_path"].as_str().unwrap_or(l.path);
        let old_path = d["old_path"].as_str().unwrap_or(new_path);
        let diff = d["diff"].as_str().unwrap_or("");
        let (old, new, kind) = place_in(diff, l.side, l.line);
        let mut position = json!({
            "position_type": "text",
            "base_sha": self.base_sha,
            "start_sha": self.start_sha,
            "head_sha": self.head_sha,
            "old_path": old_path,
            "new_path": new_path,
        });
        if kind != Kind::Removed {
            position["new_line"] = new.into();
        }
        if kind != Kind::Added {
            position["old_line"] = old.into();
        }
        if let Some(first) = l.start_line.filter(|s| *s < l.line) {
            let end = |(o, n, k): (u32, u32, Kind)| {
                let mut at = json!({
                    "line_code": line_code(new_path, o, n),
                    "type": if k == Kind::Added { "new" } else { "old" },
                });
                if k != Kind::Added {
                    at["old_line"] = o.into();
                }
                if k != Kind::Removed {
                    at["new_line"] = n.into();
                }
                at
            };
            position["line_range"] = json!({
                "start": end(place_in(diff, l.side, first)),
                "end": end((old, new, kind)),
            });
        }
        Ok(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_is_sha1() {
        assert_eq!(sha1_hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            sha1_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    /// Lines 1–2 the same, 3 removed, 3–4 added, then 4 the same (old) as 5 (new); a second hunk further down.
    const DIFF: &str = "@@ -1,4 +1,5 @@\n a\n b\n-c\n+C\n+D\n d\n@@ -20,2 +21,3 @@\n t\n+u\n v\n\\ No newline at end of file\n";

    #[test]
    fn a_line_is_placed_on_its_side_with_the_other_sides_position() {
        use DiffSide::*;
        assert_eq!(place_in(DIFF, Right, 2), (2, 2, Kind::Same));
        assert_eq!(place_in(DIFF, Right, 3), (4, 3, Kind::Added));
        assert_eq!(place_in(DIFF, Right, 5), (4, 5, Kind::Same));
        assert_eq!(place_in(DIFF, Left, 3), (3, 3, Kind::Removed));
        assert_eq!(place_in(DIFF, Left, 4), (4, 5, Kind::Same));
        // Between the hunks, shifted by the first; in the second, its own.
        assert_eq!(place_in(DIFF, Right, 10), (9, 10, Kind::Same));
        assert_eq!(place_in(DIFF, Left, 9), (9, 10, Kind::Same));
        assert_eq!(place_in(DIFF, Right, 22), (21, 22, Kind::Added));
        assert_eq!(place_in(DIFF, Right, 23), (21, 23, Kind::Same));
        // After the last hunk: shifted by both.
        assert_eq!(place_in(DIFF, Right, 40), (38, 40, Kind::Same));
        // A new file: its lines are added.
        assert_eq!(
            place_in("@@ -0,0 +1,2 @@\n+x\n+y\n", Right, 2),
            (0, 2, Kind::Added)
        );
    }

    #[test]
    fn a_diff_counts_its_lines() {
        assert_eq!(counted(DIFF), (3, 1));
    }
}
