在编辑器行尾直接显示当前行（或全文件）的 Git Blame 提交信息。

- **行尾即时展示**：默认仅在当前光标所在行显示，支持一键切换全文件模式
- **悬停提交详情**：鼠标悬停显示提交标题、正文、作者邮箱、精确时间（`yyyy-MM-dd HH:mm:ss`）与完整 Commit ID
- **一键复制**：悬停卡片内置「复制 Commit ID / 复制短 Hash」按钮，支持快捷键 `Alt+Shift+B` 快速开关
- **原生轻量**：直接调用 OpenIDEA 内置 VCS 能力，无需外部 Git 进程

---

Shows Git blame annotations inline at the end of the current line (or all lines) in the editor.

- **Inline at Line End**: Displays blame on the active caret line by default, with one-click switching to all lines
- **Rich Hover Card**: Hover over the inline blame to view commit subject, body, author & email, exact timestamp (`yyyy-MM-dd HH:mm:ss`), and full Commit ID
- **One-Click Copy**: Copy full Commit ID or short hash directly from the hover card, or toggle anytime with `Alt+Shift+B`
- **Native & Lightweight**: Powered by OpenIDEA's built-in VCS API with no external `git` process required
