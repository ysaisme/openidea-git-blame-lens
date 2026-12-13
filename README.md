# Git Blame Lens

An [OpenIDEA](https://openidea.sh) plugin by **IYsaa** that displays Git blame annotations inline at the end of editor lines, with a rich Markdown hover card and one-click Commit ID copy.

在 [OpenIDEA](https://openidea.sh) 编辑器行尾直接显示 Git Blame 提交信息，支持悬停查看完整提交详情与一键复制 Commit ID。

## Features / 功能特性

- **Current Line & All Lines Modes / 双模式展示**: Shows inline blame on the active caret line by default to keep the editor clean, or switches to all lines with a single command or setting.
- **Rich Markdown Hover Card (Optional) / 悬停提交详情卡片（可关闭）**: Hover over any inline blame annotation to see the full commit subject, commit body, author & email, exact timestamp (`yyyy-MM-dd HH:mm:ss` + relative time), and full 40-character Commit ID — or disable the hover card in Settings while keeping inline text.
- **One-Click Copy / 一键复制 Commit ID**: Built-in hover card buttons to copy the full Commit ID or 7-character short hash, plus a `Git Blame Lens: Copy Commit ID` command.
- **Flexible Formatting & Timezone / 灵活的时间与格式配置**: Supports relative time, `yyyy-MM-dd`, `yyyy-MM-dd HH:mm:ss`, configurable UTC timezone offset, optional short hash, summary truncation, and customizable uncommitted labels.
- **Bilingual Support / 中英文支持**: Standard OpenIDEA localization (`locales/zh-CN.json`, `description.zh-CN.md`, `CHANGELOG.zh-CN.md`) plus an independent **Blame content language** setting (`Follow IDE` / `Chinese` / `English`).
- **Native & Sandboxed / 原生轻量安全**: Uses OpenIDEA's built-in `vcs.blame` and `vcs.log` plugin APIs directly—no external `git` process permission required.

## Commands & Shortcut / 命令与快捷键

| Command | Default Shortcut | Description |
| - | - | - |
| `Git Blame Lens: Toggle` | `Alt+Shift+B` | Enable or disable inline blame annotations |
| `Git Blame Lens: Switch Current Line / All Lines` | — | Switch between current-line and all-lines mode |
| `Git Blame Lens: Refresh` | — | Clear blame cache and refresh the active file |
| `Git Blame Lens: Copy Commit ID` | — | Copy the active line's full Commit ID to clipboard |

## Capabilities / 所需权限说明

All capabilities requested in `plugin.toml` are strictly scoped to read-only Git blame display and user-initiated clipboard copy (no `process:`, `net:`, or write capabilities):

- `project.read`: Locate open projects and attach end-of-line decorations to project files.
- `editor.read`: Read the active editor's path, UTF-16 line lengths, and caret position.
- `vcs.read`: Query OpenIDEA's built-in Git blame (`vcs.blame`) and commit history (`vcs.log`) for the active file.
- `events`: Subscribe to `editor-focused`, `file-opened`, `file-saved`, `file-closed`, `caret-moved`, `vcs-changed`, and `settings-changed` to keep blame up to date.
- `storage`: Persist toggle and display-mode overrides across plugin idle reloads.
- `clipboard`: Copy a Commit ID or short hash to the clipboard only when the user explicitly clicks a hover card copy button or runs `Git Blame Lens: Copy Commit ID`.

## Build from Source / 从源码构建

Requires Rust with the `wasm32-wasip2` target and `openidea-plugin`:

```sh
cargo test
openidea-plugin build
openidea-plugin link
```

## License

[MIT](LICENSE) © 2026 IYsaa
