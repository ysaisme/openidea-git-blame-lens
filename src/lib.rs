mod config;
mod format;
mod json;
mod time;

use std::collections::HashMap;

use openidea_plugin::{
    ActionableDecoration, BlameLine, CommitInfo, Context, Error, Event, EventKind, Invocation,
    LogLevel, NotificationLevel, Plugin, Project, TextEditor, host, register_plugin,
};

use crate::config::{Config, DisplayMode};
use crate::format::{build_decoration, is_uncommitted, line_end_position};
use crate::json::{parse_caret_moved, parse_json_string, parse_json_string_array};
use crate::time::now_unix_secs;

const SET_ID: &str = "inline-blame";
const LOG_FETCH_LIMIT: u32 = 200;

struct CachedBlame {
    doc_version: u64,
    lines: Vec<BlameLine>,
    commits: HashMap<String, CommitInfo>,
}

#[derive(Default)]
pub struct InlineBlame {
    cache: HashMap<String, CachedBlame>,
    last_decorated_path: Option<String>,
    last_caret_line: Option<(String, u32)>,
}

impl InlineBlame {
    fn clear_all(&mut self) {
        let _ = host::clear_decorations(SET_ID);
        self.last_decorated_path = None;
    }

    fn clear_previous_file_if_needed(&mut self, current_path: &str, mode: DisplayMode) {
        if mode == DisplayMode::CurrentLine
            && let Some(prev) = &self.last_decorated_path
            && prev != current_path
        {
            let _ = host::clear_decorations(SET_ID);
            self.last_decorated_path = None;
        }
    }

    fn ensure_blame_cached(
        &mut self,
        project: &Project,
        path: &str,
        doc_version: u64,
        force_refresh: bool,
    ) -> Result<(), Error> {
        let needs_fetch = force_refresh
            || match self.cache.get(path) {
                Some(entry) => entry.doc_version != doc_version,
                None => true,
            };

        if needs_fetch {
            let lines = project.vcs_blame(path)?;
            let commits = project
                .vcs_log(Some(path), LOG_FETCH_LIMIT)
                .unwrap_or_default()
                .into_iter()
                .map(|c| (c.id.clone(), c))
                .collect();
            self.cache.insert(
                path.to_string(),
                CachedBlame {
                    doc_version,
                    lines,
                    commits,
                },
            );
        }

        Ok(())
    }

    fn render_editor(
        &mut self,
        project: &Project,
        editor: &TextEditor,
        override_line: Option<u32>,
        force_refresh: bool,
        now_secs: i64,
    ) {
        let config = Config::load();
        if !config.enabled {
            self.clear_all();
            return;
        }

        let path = editor.path();
        self.clear_previous_file_if_needed(&path, config.display_mode);

        let doc = match editor.document() {
            Ok(doc) => doc,
            Err(_) => return,
        };

        if let Err(err) = self.ensure_blame_cached(project, &path, doc.version, force_refresh) {
            if !matches!(err, Error::NotFound(_)) {
                host::log(LogLevel::Debug, &format!("inline-blame skipped {path}: {err}"));
            }
            let _ = host::set_actionable_decorations(&path, SET_ID, &[]);
            return;
        }

        let is_zh = config.is_zh();
        let target_line = if config.display_mode == DisplayMode::CurrentLine {
            let line = override_line
                .or_else(|| {
                    editor
                        .selections()
                        .ok()
                        .and_then(|sels| sels.first().map(|r| r.end.line))
                })
                .or_else(|| {
                    self.last_caret_line
                        .as_ref()
                        .filter(|(p, _)| p == &path)
                        .map(|(_, l)| *l)
                })
                .unwrap_or(0);
            self.last_caret_line = Some((path.clone(), line));
            Some(line)
        } else {
            None
        };

        let Some(cached) = self.cache.get(&path) else {
            return;
        };

        let decorations: Vec<ActionableDecoration> = match config.display_mode {
            DisplayMode::CurrentLine => {
                let line = target_line.unwrap_or(0);
                cached
                    .lines
                    .iter()
                    .find(|b| b.line == line)
                    .and_then(|b| {
                        let at = line_end_position(&doc.text, b.line)?;
                        let info = cached.commits.get(&b.commit);
                        build_decoration(b, info, at, &config, now_secs, is_zh)
                    })
                    .into_iter()
                    .collect()
            }
            DisplayMode::AllLines => {
                let text_lines: Vec<&str> = doc
                    .text
                    .split('\n')
                    .map(|l| l.strip_suffix('\r').unwrap_or(l))
                    .collect();

                cached
                    .lines
                    .iter()
                    .take(config.max_lines_in_all_mode)
                    .filter_map(|b| {
                        let line_text = text_lines.get(b.line as usize)?;
                        let at = openidea_plugin::Position::new(
                            b.line,
                            line_text.encode_utf16().count() as u32,
                        );
                        let info = cached.commits.get(&b.commit);
                        build_decoration(b, info, at, &config, now_secs, is_zh)
                    })
                    .collect()
            }
        };

        if let Err(e) = host::set_actionable_decorations(&path, SET_ID, &decorations) {
            host::log(
                LogLevel::Warn,
                &format!("inline-blame failed to set decorations on {path}: {e}"),
            );
        } else {
            self.last_decorated_path = Some(path);
        }
    }

    fn render_active(&mut self, ctx: &Invocation, override_line: Option<u32>, force_refresh: bool) {
        let Some(project) = ctx.project() else {
            return;
        };
        let Some(editor) = ctx.editor() else {
            if !Config::load().enabled {
                self.clear_all();
            }
            return;
        };
        self.render_editor(&project, &editor, override_line, force_refresh, now_unix_secs());
    }

    fn copy_commit(&mut self, ctx: &Invocation, arg: Option<&str>) -> Result<(), Error> {
        let is_zh = Config::load().is_zh();
        let commit_id = if let Some(sha) = arg.map(str::trim).filter(|s| !s.is_empty()) {
            sha.to_string()
        } else {
            let project = ctx.project().ok_or("No open project")?;
            let editor = ctx.editor().ok_or("No active editor")?;
            let path = editor.path();
            let doc = editor.document()?;
            let line = editor
                .selections()
                .ok()
                .and_then(|sels| sels.first().map(|r| r.end.line))
                .or_else(|| {
                    self.last_caret_line
                        .as_ref()
                        .filter(|(p, _)| p == &path)
                        .map(|(_, l)| *l)
                })
                .unwrap_or(0);

            self.ensure_blame_cached(&project, &path, doc.version, false)?;
            let blame = self
                .cache
                .get(&path)
                .and_then(|c| c.lines.iter().find(|b| b.line == line))
                .cloned();

            match blame {
                Some(b) if !is_uncommitted(&b) => b.commit,
                _ => {
                    let msg = if is_zh {
                        "当前行尚未提交，没有可复制的 Commit ID"
                    } else {
                        "Current line is uncommitted — no commit ID to copy"
                    };
                    host::notify(NotificationLevel::Info, "Git Blame Lens", msg);
                    return Ok(());
                }
            }
        };

        host::copy_to_clipboard(&commit_id)?;
        let display: String = commit_id.chars().take(12).collect();
        let msg = if is_zh {
            format!("已复制 Commit ID：{display}")
        } else {
            format!("Copied commit ID: {display}")
        };
        host::notify(NotificationLevel::Info, "Git Blame Lens", &msg);
        Ok(())
    }
}

impl Plugin for InlineBlame {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        for kind in [
            EventKind::EditorFocused,
            EventKind::FileOpened,
            EventKind::FileSaved,
            EventKind::FileClosed,
            EventKind::CaretMoved,
            EventKind::VcsChanged,
            EventKind::SettingsChanged,
        ] {
            if let Err(e) = host::subscribe(kind) {
                host::log(
                    LogLevel::Warn,
                    &format!("inline-blame failed to subscribe {:?}: {e}", kind),
                );
            }
        }
        Ok(())
    }

    fn deactivate(&mut self) {
        self.cache.clear();
        self.last_decorated_path = None;
        self.last_caret_line = None;
    }

    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        let is_zh = Config::load().is_zh();
        match id {
            "toggle" => {
                let next_enabled = !Config::load().enabled;
                Config::set_enabled_override(next_enabled);
                if next_enabled {
                    self.render_active(ctx, None, false);
                } else {
                    self.clear_all();
                }
                let msg = match (is_zh, next_enabled) {
                    (true, true) => "已开启行尾 Inline Blame",
                    (true, false) => "已关闭行尾 Inline Blame",
                    (false, true) => "Inline Blame enabled",
                    (false, false) => "Inline Blame disabled",
                };
                host::notify(NotificationLevel::Info, "Git Blame Lens", msg);
                Ok(None)
            }
            "toggle-mode" => {
                let cfg = Config::load();
                let next_mode = cfg.display_mode.toggled();
                Config::set_mode_override(next_mode);
                if !cfg.enabled {
                    Config::set_enabled_override(true);
                }
                self.clear_all();
                self.render_active(ctx, None, false);
                let msg = match (is_zh, next_mode) {
                    (true, DisplayMode::CurrentLine) => "已切换为：仅当前行模式",
                    (true, DisplayMode::AllLines) => "已切换为：全部行模式",
                    (false, DisplayMode::CurrentLine) => "Switched to Current Line mode",
                    (false, DisplayMode::AllLines) => "Switched to All Lines mode",
                };
                host::notify(NotificationLevel::Info, "Git Blame Lens", msg);
                Ok(None)
            }
            "refresh" => {
                if !Config::load().enabled {
                    Config::set_enabled_override(true);
                }
                if let Some(editor) = ctx.editor() {
                    self.cache.remove(&editor.path());
                }
                self.render_active(ctx, None, true);
                Ok(None)
            }
            "copy-commit" => {
                self.copy_commit(ctx, arg)?;
                Ok(None)
            }
            _ => Err(Error::NotFound(format!("unknown command: {id}"))),
        }
    }

    fn handle_events(&mut self, events: &[Event], ctx: &Invocation) {
        let mut need_render = false;
        let mut force_refresh = false;
        let mut latest_caret: Option<(String, u32, bool)> = None;

        for event in events {
            match event {
                Event::FileOpened(_) | Event::EditorFocused(Some(_)) => {
                    need_render = true;
                }
                Event::EditorFocused(None) => {
                    if Config::load().display_mode == DisplayMode::CurrentLine {
                        self.clear_all();
                    }
                }
                Event::FileSaved(path) => {
                    self.cache.remove(path);
                    need_render = true;
                    force_refresh = true;
                }
                Event::VcsChanged(_) => {
                    self.cache.clear();
                    need_render = true;
                    force_refresh = true;
                }
                Event::Other { kind, data } => match kind.as_str() {
                    "caret-moved" => {
                        if let Some(cm) = parse_caret_moved(data) {
                            latest_caret = Some((cm.path, cm.line, cm.settled));
                        }
                    }
                    "file-closed" => {
                        if let Some(path) = parse_json_string(data) {
                            self.cache.remove(&path);
                            if self.last_decorated_path.as_deref() == Some(path.as_str()) {
                                self.last_decorated_path = None;
                            }
                        }
                    }
                    "settings-changed" => {
                        if let Some(keys) = parse_json_string_array(data) {
                            Config::clear_overrides_for_changed_keys(&keys);
                        }
                        self.clear_all();
                        need_render = true;
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        if let Some((path, line, settled)) = latest_caret {
            self.last_caret_line = Some((path.clone(), line));
            if Config::load().display_mode == DisplayMode::CurrentLine {
                let has_cache = self.cache.contains_key(&path);
                if settled || has_cache {
                    if settled {
                        self.render_active(ctx, Some(line), force_refresh);
                        return;
                    }
                    if let (Some(project), Some(editor)) = (ctx.project(), ctx.editor())
                        && editor.path() == path
                        && let Ok(doc) = editor.document()
                        && self
                            .cache
                            .get(&path)
                            .is_some_and(|c| c.doc_version == doc.version)
                    {
                        self.render_editor(&project, &editor, Some(line), false, now_unix_secs());
                        return;
                    }
                }
            }
        }

        if need_render {
            let line_hint = ctx.editor().and_then(|e| {
                let path = e.path();
                self.last_caret_line
                    .as_ref()
                    .filter(|(p, _)| p == &path)
                    .map(|(_, l)| *l)
            });
            self.render_active(ctx, line_hint, force_refresh);
        }
    }
}

register_plugin!(InlineBlame);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;

    fn sample_commits() -> Vec<CommitInfo> {
        vec![
            CommitInfo {
                id: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678".into(),
                short_id: "a1b2c3d".into(),
                author: "Alice".into(),
                author_email: "alice@example.com".into(),
                date: 1_700_000_000,
                subject: "feat: initial implementation".into(),
                body: "Add end-of-line inline blame rendering.\nIncludes hover card details.".into(),
                parents: vec![],
            },
            CommitInfo {
                id: "deadbeef1234567890abcdef1234567890abcdef".into(),
                short_id: "deadbee".into(),
                author: "Bob".into(),
                author_email: "bob@example.com".into(),
                date: 1_700_086_400,
                subject: "fix: handle unicode characters properly in end of line calculation".into(),
                body: String::new(),
                parents: vec!["a1b2c3d4e5f60718293a4b5c6d7e8f9012345678".into()],
            },
        ]
    }

    fn sample_blame() -> Vec<BlameLine> {
        vec![
            BlameLine {
                line: 0,
                commit: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678".into(),
                author: "Alice".into(),
                date: 1_700_000_000,
                summary: "feat: initial implementation".into(),
            },
            BlameLine {
                line: 1,
                commit: "0".repeat(40),
                author: "Not Committed Yet".into(),
                date: 0,
                summary: String::new(),
            },
            BlameLine {
                line: 2,
                commit: "deadbeef1234567890abcdef1234567890abcdef".into(),
                author: "Bob".into(),
                date: 1_700_086_400,
                summary: "fix: handle unicode characters properly in end of line calculation".into(),
            },
        ]
    }

    fn setup_mock(locale: &str) -> MockHost {
        let mock = MockHost::install();
        mock.set_locale(locale);
        mock.set_declared_commands(&["toggle", "toggle-mode", "refresh", "copy-commit"]);
        mock
    }

    #[test]
    fn current_line_mode_shows_markdown_hover_and_copy_actions() {
        let mock = setup_mock("zh-CN");
        mock.set_setting("dateFormat", "\"date\"");
        mock.open_editor(
            "/project/main.rs",
            "rust",
            "let s = \"😀\";\nlet b = 2;\nlet c = 3;",
            &[(0, 0, 0, 0)],
        );
        mock.set_vcs_reads(sample_commits(), "/project/main.rs", sample_blame(), None);

        let mut plugin = InlineBlame::default();
        plugin.handle_events(
            &[Event::EditorFocused(Some("/project/main.rs".into()))],
            &mock.invocation(),
        );

        let decs = mock.actionable_decorations();
        let items = decs.get(&(SET_ID.into(), "/project/main.rs".into())).unwrap();
        assert_eq!(items.len(), 1);
        // `let s = "😀";` -> 11 BMP chars + 2 UTF-16 code units for 😀 = 13
        assert_eq!(items[0].range.start.line, 0);
        assert_eq!(items[0].range.start.character, 13);

        let after = items[0].after.as_deref().unwrap();
        // 1_700_000_000 UTC = 2023-11-14 22:13:20 UTC = 2023-11-15 06:13:20 UTC+8
        assert!(
            after.contains("Alice, 2023-11-15 • feat: initial implementation"),
            "got: {after}"
        );

        let md = items[0].markdown_hover.as_deref().unwrap();
        assert!(md.contains("feat: initial implementation"), "md: {md}");
        assert!(md.contains("Includes hover card details."), "md: {md}");
        assert!(md.contains("**作者**: Alice"), "md: {md}");
        assert!(md.contains("alice@example.com"), "md: {md}");
        assert!(md.contains("**时间**: 2023-11-15 06:13:20"), "md: {md}");
        assert!(md.contains("**Commit**: `a1b2c3d4e5f60718293a4b5c6d7e8f9012345678`"), "md: {md}");
        assert!(md.contains("\n\n---\n\n**作者**: Alice"), "should separate message and metadata: {md}");

        assert_eq!(items[0].actions.len(), 2);
        assert_eq!(items[0].actions[0].command, "copy-commit");
        assert_eq!(
            items[0].actions[0].argument.as_deref(),
            Some("a1b2c3d4e5f60718293a4b5c6d7e8f9012345678")
        );
        assert_eq!(items[0].actions[1].command, "copy-commit");
        assert_eq!(items[0].actions[1].argument.as_deref(), Some("a1b2c3d"));
    }

    #[test]
    fn copy_commit_command_copies_from_hover_arg_or_active_line() {
        let mock = setup_mock("zh-CN");
        mock.open_editor("/project/main.rs", "rust", "line0\nline1\nline2", &[(0, 0, 0, 0)]);
        mock.set_vcs_reads(sample_commits(), "/project/main.rs", sample_blame(), None);

        let mut plugin = InlineBlame::default();

        // Invoked from hover card action with explicit argument
        plugin
            .run_command("copy-commit", &mock.invocation(), Some("a1b2c3d"))
            .unwrap();
        assert_eq!(mock.clipboard().as_deref(), Some("a1b2c3d"));

        // Invoked from Find Action without argument -> uses active line's commit ID
        plugin
            .run_command("copy-commit", &mock.invocation(), None)
            .unwrap();
        assert_eq!(
            mock.clipboard().as_deref(),
            Some("a1b2c3d4e5f60718293a4b5c6d7e8f9012345678")
        );
    }

    #[test]
    fn caret_moved_updates_target_line_and_shows_uncommitted_without_actions() {
        let mock = setup_mock("zh-CN");
        mock.set_setting("dateFormat", "\"date\"");
        mock.set_setting("uncommittedText", "\"未提交\"");
        mock.open_editor("/project/main.rs", "rust", "line0\nline1\nline2", &[(0, 0, 0, 0)]);
        mock.set_vcs_reads(sample_commits(), "/project/main.rs", sample_blame(), None);

        let mut plugin = InlineBlame::default();
        plugin.handle_events(
            &[Event::Other {
                kind: "caret-moved".into(),
                data: r#"{"path":"/project/main.rs","line":1,"col":2,"settled":true}"#.into(),
            }],
            &mock.invocation(),
        );

        let decs = mock.actionable_decorations();
        let items = decs.get(&(SET_ID.into(), "/project/main.rs".into())).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].range.start.line, 1);
        assert_eq!(items[0].range.start.character, 5);
        assert_eq!(items[0].after.as_deref(), Some("   未提交"));
        assert!(items[0].actions.is_empty());
    }

    #[test]
    fn hide_uncommitted_skips_uncommitted_line() {
        let mock = setup_mock("en-US");
        mock.set_setting("showUncommitted", "false");
        mock.open_editor("/project/main.rs", "rust", "line0\nline1\nline2", &[(1, 0, 1, 0)]);
        mock.set_vcs_reads(sample_commits(), "/project/main.rs", sample_blame(), None);

        let mut plugin = InlineBlame::default();
        plugin.handle_events(
            &[Event::EditorFocused(Some("/project/main.rs".into()))],
            &mock.invocation(),
        );

        let decs = mock.actionable_decorations();
        let items = decs
            .get(&(SET_ID.into(), "/project/main.rs".into()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        assert!(items.is_empty());
    }

    #[test]
    fn toggle_and_toggle_mode_commands_work() {
        let mock = setup_mock("en-US");
        mock.set_setting("dateFormat", "\"date\"");
        mock.set_setting("showHash", "true");
        mock.set_setting("maxSummaryLength", "20");
        mock.open_editor("/project/main.rs", "rust", "line0\nline1\nline2", &[(0, 0, 0, 0)]);
        mock.set_vcs_reads(sample_commits(), "/project/main.rs", sample_blame(), None);

        let mut plugin = InlineBlame::default();
        plugin.handle_events(
            &[Event::FileOpened("/project/main.rs".into())],
            &mock.invocation(),
        );
        assert_eq!(
            mock.actionable_decorations()
                .get(&(SET_ID.into(), "/project/main.rs".into()))
                .unwrap()
                .len(),
            1
        );

        // Switch to all-lines mode -> all 3 lines annotated
        plugin.run_command("toggle-mode", &mock.invocation(), None).unwrap();
        let items = mock
            .actionable_decorations()
            .get(&(SET_ID.into(), "/project/main.rs".into()))
            .unwrap()
            .clone();
        assert_eq!(items.len(), 3);
        assert!(items[0].after.as_deref().unwrap().contains("a1b2c3d Alice"));
        assert!(items[2].after.as_deref().unwrap().contains("…"));

        // Toggle off -> decorations cleared
        plugin.run_command("toggle", &mock.invocation(), None).unwrap();
        assert!(mock.actionable_decorations().is_empty());

        // Toggle back on -> restores all-lines mode from storage
        plugin.run_command("toggle", &mock.invocation(), None).unwrap();
        assert_eq!(
            mock.actionable_decorations()
                .get(&(SET_ID.into(), "/project/main.rs".into()))
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn relative_and_datetime_formatting() {
        assert_eq!(time::format_datetime(0, 0), "1970-01-01 00:00:00");
        assert_eq!(time::format_datetime(0, 8 * 3600), "1970-01-01 08:00:00");
        assert_eq!(time::format_date(1_709_164_800, 0), "2024-02-29"); // leap day
        assert_eq!(time::format_relative(1000, 1030, true), "刚刚");
        assert_eq!(time::format_relative(1000, 1000 + 3 * 3600, true), "3 小时前");
        assert_eq!(time::format_relative(1000, 1000 + 5 * 86400, false), "5 days ago");
    }

    #[test]
    fn defaults_to_chinese_even_when_ide_locale_is_english() {
        let mock = setup_mock("en-US");
        mock.open_editor("/project/main.rs", "rust", "line0\nline1\nline2", &[(0, 0, 0, 0)]);
        mock.set_vcs_reads(sample_commits(), "/project/main.rs", sample_blame(), None);

        let mut plugin = InlineBlame::default();
        plugin.handle_events(
            &[Event::EditorFocused(Some("/project/main.rs".into()))],
            &mock.invocation(),
        );

        let decs = mock.actionable_decorations();
        let item = &decs.get(&(SET_ID.into(), "/project/main.rs".into())).unwrap()[0];
        let md = item.markdown_hover.as_deref().unwrap();
        assert!(md.contains("2023-11-15 06:13:20（"), "md: {md}");
        assert_eq!(item.actions[0].label, "复制 Commit ID");

        // Uncommitted line defaults to Chinese "未提交"
        plugin.handle_events(
            &[Event::Other {
                kind: "caret-moved".into(),
                data: r#"{"path":"/project/main.rs","line":1,"col":0,"settled":true}"#.into(),
            }],
            &mock.invocation(),
        );
        let decs1 = mock.actionable_decorations();
        let item1 = &decs1.get(&(SET_ID.into(), "/project/main.rs".into())).unwrap()[0];
        assert_eq!(item1.after.as_deref(), Some("   未提交"));

        // Explicit language = "en" switches to English
        mock.set_setting("language", "\"en\"");
        plugin.handle_events(
            &[Event::Other {
                kind: "settings-changed".into(),
                data: r#"["language"]"#.into(),
            }],
            &mock.invocation(),
        );
        let decs_en = mock.actionable_decorations();
        let item_en = &decs_en.get(&(SET_ID.into(), "/project/main.rs".into())).unwrap()[0];
        assert_eq!(item_en.after.as_deref(), Some("   Not Committed Yet"));
    }

    #[test]
    fn disable_hover_card_keeps_inline_text_without_hover_or_actions() {
        let mock = setup_mock("zh-CN");
        mock.set_setting("showHover", "false");
        mock.set_setting("dateFormat", "\"date\"");
        mock.open_editor(
            "/project/main.rs",
            "rust",
            "line0\nline1\nline2",
            &[(0, 0, 0, 0)],
        );
        mock.set_vcs_reads(sample_commits(), "/project/main.rs", sample_blame(), None);

        let mut plugin = InlineBlame::default();
        plugin.handle_events(
            &[Event::EditorFocused(Some("/project/main.rs".into()))],
            &mock.invocation(),
        );

        let decs = mock.actionable_decorations();
        let committed = &decs.get(&(SET_ID.into(), "/project/main.rs".into())).unwrap()[0];
        assert!(committed
            .after
            .as_deref()
            .unwrap()
            .contains("Alice, 2023-11-15"));
        assert!(committed.hover.is_none());
        assert!(committed.markdown_hover.is_none());
        assert!(committed.actions.is_empty());

        // Uncommitted line also suppresses hover card when showHover = false
        plugin.handle_events(
            &[Event::Other {
                kind: "caret-moved".into(),
                data: r#"{"path":"/project/main.rs","line":1,"col":0,"settled":true}"#.into(),
            }],
            &mock.invocation(),
        );
        let decs_uncommitted = mock.actionable_decorations();
        let uncommitted = &decs_uncommitted
            .get(&(SET_ID.into(), "/project/main.rs".into()))
            .unwrap()[0];
        assert_eq!(uncommitted.after.as_deref(), Some("   未提交"));
        assert!(uncommitted.hover.is_none());
        assert!(uncommitted.markdown_hover.is_none());
        assert!(uncommitted.actions.is_empty());

        // Turning showHover back on restores hover card and actions
        mock.set_setting("showHover", "true");
        plugin.handle_events(
            &[Event::Other {
                kind: "settings-changed".into(),
                data: r#"["showHover"]"#.into(),
            }],
            &mock.invocation(),
        );
        plugin.handle_events(
            &[Event::Other {
                kind: "caret-moved".into(),
                data: r#"{"path":"/project/main.rs","line":0,"col":0,"settled":true}"#.into(),
            }],
            &mock.invocation(),
        );
        let decs_on = mock.actionable_decorations();
        let restored = &decs_on
            .get(&(SET_ID.into(), "/project/main.rs".into()))
            .unwrap()[0];
        assert!(restored.hover.is_some());
        assert!(restored.markdown_hover.is_some());
        assert_eq!(restored.actions.len(), 2);
    }

    #[test]
    fn json_helpers_parse_escaped_paths_and_arrays() {
        let cm = parse_caret_moved(r#"{"settled":false,"col":4,"path":"/a/b\"c/file.rs","line":42}"#).unwrap();
        assert_eq!(cm.path, "/a/b\"c/file.rs");
        assert_eq!(cm.line, 42);
        assert_eq!(cm.col, 4);
        assert!(!cm.settled);

        assert_eq!(
            parse_json_string_array(r#"["enabled", "displayMode"]"#).unwrap(),
            vec!["enabled".to_string(), "displayMode".to_string()]
        );
    }
}
