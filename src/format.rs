use openidea_plugin::{ActionableDecoration, BlameLine, CardAction, CommitInfo, Position, Range};

use crate::config::Config;
use crate::time::{format_datetime, format_relative, format_timestamp};

/// Returns true if `blame` represents local uncommitted changes.
pub fn is_uncommitted(blame: &BlameLine) -> bool {
    blame.commit.is_empty() || blame.commit.bytes().all(|b| b == b'0')
}

/// Computes the UTF-16 end-of-line column for `line_idx` (0-based) in `document_text`.
pub fn line_end_position(document_text: &str, line_idx: u32) -> Option<Position> {
    let line = document_text.split('\n').nth(line_idx as usize)?;
    let line = line.strip_suffix('\r').unwrap_or(line);
    let col = line.encode_utf16().count() as u32;
    Some(Position::new(line_idx, col))
}

/// Truncates `text` to at most `max_chars` Unicode scalar values, appending `…` if truncated.
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if max_chars == 0 {
        return String::new();
    }
    let mut chars = trimmed.chars();
    let mut out = String::new();
    for _ in 0..max_chars {
        match chars.next() {
            Some(c) => out.push(c),
            None => return out,
        }
    }
    if chars.next().is_some() {
        out.pop();
        out.push('…');
    }
    out
}

/// Escapes inline Markdown special characters in plain commit/author strings.
fn escape_md(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Builds an end-of-line `ActionableDecoration` with a compact Markdown hover card
/// and copy-commit buttons, or `None` if this line should not be annotated.
pub fn build_decoration(
    blame: &BlameLine,
    commit_info: Option<&CommitInfo>,
    at: Position,
    config: &Config,
    now_secs: i64,
    is_zh: bool,
) -> Option<ActionableDecoration> {
    if is_uncommitted(blame) {
        if !config.show_uncommitted {
            return None;
        }
        let label = format!("   {}", config.uncommitted_text);
        let (hover, markdown_hover) = if config.show_hover {
            if is_zh {
                (
                    Some("本地未提交更改".to_string()),
                    Some("**本地未提交更改**  \n该行包含尚未提交到 Git 仓库的本地修改。".to_string()),
                )
            } else {
                (
                    Some("Uncommitted local changes".to_string()),
                    Some(
                        "**Uncommitted local changes**  \nThis line has local edits not yet committed to Git."
                            .to_string(),
                    ),
                )
            }
        } else {
            (None, None)
        };
        return Some(ActionableDecoration {
            range: Range::new(at, at),
            style: "muted".into(),
            hover,
            after: Some(label),
            markdown_hover,
            colors: None,
            actions: Vec::new(),
        });
    }

    let tz_offset_secs = config.tz_offset_secs();

    let short_hash: String = commit_info
        .map(|c| c.short_id.trim())
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| blame.commit.chars().take(7).collect());

    let author_name = commit_info
        .map(|c| c.author.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let a = blame.author.trim();
            (!a.is_empty()).then_some(a)
        })
        .unwrap_or("Unknown");

    let author_email = commit_info
        .map(|c| c.author_email.trim())
        .filter(|s| !s.is_empty());

    let commit_ts = commit_info
        .map(|c| c.date)
        .filter(|&d| d > 0)
        .unwrap_or(blame.date);

    let date_str = format_timestamp(
        commit_ts,
        now_secs,
        config.date_format,
        tz_offset_secs,
        is_zh,
    );

    // Inline end-of-line label
    let mut head = String::new();
    if config.show_hash && !short_hash.is_empty() {
        head.push_str(&short_hash);
        head.push(' ');
    }
    head.push_str(author_name);
    if !date_str.is_empty() {
        head.push_str(", ");
        head.push_str(&date_str);
    }

    let subject = commit_info
        .map(|c| c.subject.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| blame.summary.lines().next().unwrap_or("").trim());

    let mut after = format!("   {head}");
    if config.show_summary && !subject.is_empty() {
        let truncated = truncate_chars(subject, config.max_summary_length);
        if !truncated.is_empty() {
            after.push_str(" • ");
            after.push_str(&truncated);
        }
    }

    if !config.show_hover {
        return Some(ActionableDecoration {
            range: Range::new(at, at),
            style: "muted".into(),
            hover: None,
            after: Some(after),
            markdown_hover: None,
            colors: None,
            actions: Vec::new(),
        });
    }

    // Exact yyyy-MM-dd HH:mm:ss + relative time for hover card
    let exact_time = if commit_ts > 0 {
        format_datetime(commit_ts, tz_offset_secs)
    } else {
        String::new()
    };
    let full_date = if !exact_time.is_empty() {
        let rel = format_relative(commit_ts, now_secs, is_zh);
        if is_zh {
            format!("{exact_time}（{rel}）")
        } else {
            format!("{exact_time} ({rel})")
        }
    } else {
        String::new()
    };

    // Plain-text hover fallback
    let mut plain_lines = Vec::new();
    if !subject.is_empty() {
        plain_lines.push(subject.to_string());
    }
    if !short_hash.is_empty() {
        plain_lines.push(format!("{author_name} ({short_hash})"));
    } else {
        plain_lines.push(author_name.to_string());
    }
    if !full_date.is_empty() {
        plain_lines.push(full_date.clone());
    }

    // Compact Markdown hover card: commit message block, divider, then tight metadata block
    let mut message_lines = Vec::new();
    if !subject.is_empty() {
        message_lines.push(format!("**{}**", escape_md(subject)));
    } else if !short_hash.is_empty() {
        message_lines.push(format!("**Commit `{short_hash}`**"));
    }

    if let Some(body) = commit_info
        .map(|c| c.body.trim())
        .filter(|b| !b.is_empty())
    {
        let body_clean = body
            .strip_prefix(subject)
            .map(str::trim)
            .filter(|rest| !rest.is_empty())
            .or_else(|| (body != subject).then_some(body));
        if let Some(extra) = body_clean {
            for line in extra.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    message_lines.push(escape_md(trimmed));
                }
            }
        }
    }

    let (lbl_author, lbl_date, lbl_commit) = if is_zh {
        ("作者", "时间", "Commit")
    } else {
        ("Author", "Date", "Commit")
    };

    let mut meta_lines = Vec::new();
    let author_display = if let Some(email) = author_email {
        format!("{} `<{}>`", escape_md(author_name), email)
    } else {
        escape_md(author_name)
    };
    meta_lines.push(format!("**{lbl_author}**: {author_display}"));

    if !full_date.is_empty() {
        meta_lines.push(format!("**{lbl_date}**: {full_date}"));
    }

    if !blame.commit.is_empty() {
        meta_lines.push(format!("**{lbl_commit}**: `{}`", blame.commit));
    }

    let md_hover = if message_lines.is_empty() {
        meta_lines.join("  \n")
    } else {
        format!(
            "{}\n\n---\n\n{}",
            message_lines.join("  \n"),
            meta_lines.join("  \n")
        )
    };

    let mut actions = Vec::new();
    if !blame.commit.is_empty() {
        actions.push(CardAction {
            icon: None,
            label: if is_zh {
                "复制 Commit ID".into()
            } else {
                "Copy Commit ID".into()
            },
            tooltip: Some(if is_zh {
                format!("复制完整 Commit ID：{}", blame.commit)
            } else {
                format!("Copy full commit ID: {}", blame.commit)
            }),
            command: "copy-commit".into(),
            argument: Some(blame.commit.clone()),
        });
        if !short_hash.is_empty() && short_hash != blame.commit {
            actions.push(CardAction {
                icon: None,
                label: if is_zh {
                    "复制短 Hash".into()
                } else {
                    "Copy Short Hash".into()
                },
                tooltip: Some(if is_zh {
                    format!("复制短 Hash：{short_hash}")
                } else {
                    format!("Copy short hash: {short_hash}")
                }),
                command: "copy-commit".into(),
                argument: Some(short_hash),
            });
        }
    }

    Some(ActionableDecoration {
        range: Range::new(at, at),
        style: "muted".into(),
        hover: Some(plain_lines.join("\n")),
        after: Some(after),
        markdown_hover: Some(md_hover),
        colors: None,
        actions,
    })
}
