#[cfg(not(target_arch = "wasm32"))]
#[test]
fn display_uses_loaded_checkout_and_never_substitutes_another_selected_worktree() {
    let mut app = crate::app::App::new().0;
    app.navigation_tabs.project_path = Some("/project".into());
    app.workspace_state.project_is_git_repo = true;
    assert_eq!(super::displayed_repo_path(&app).as_deref(), Some("/project"));
    app.git.selected_git_worktree_directory = Some("/other".into());
    assert_eq!(super::displayed_repo_path(&app), None);
    app.git.git_diff_file_metas_repo_path = Some("/other".into());
    assert_eq!(super::displayed_repo_path(&app).as_deref(), Some("/other"));
    app.git.selected_git_worktree_directory = None;
    app.workspace_state.project_is_git_repo = false;
    assert_eq!(super::displayed_repo_path(&app), None);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repository_snapshot_preview_renders_chinese_in_both_themes() {
    use super::repository_ops::*;
    use iced::advanced::renderer::Headless;
    use iced::advanced::{Layout, layout, mouse, renderer, widget::Tree};
    use iced::{Font, Pixels, Rectangle, Size, Theme};
    use vw_api_git::{
        GitHistoryCommitDto as HistoryCommit, GitHistoryFileDto as HistoryFile,
    };
    let project = tempfile::tempdir().expect("temporary repository");
    let _repo = git2::Repository::init(project.path()).expect("init repository");
    let remote_path = project.path().to_str().expect("utf8 path");
    for (theme, name, width) in [
        (Theme::Light, "preview-light", 760),
        (Theme::Dark, "preview-dark", 760),
    ] {
        let mut app = crate::app::App::new().0;
        let path = remote_path.to_owned();
        app.navigation_tabs.project_path = Some(path.clone());
        app.appearance.app_theme = theme.clone();
        app.git.show_git_diff_highlight = true;
        app.git.merge_view = width == 520;
        app.git.git_repository.history = !name.starts_with("working-");
        app.git.git_repository.repo_path = Some(path);
        app.git.git_repository.snapshot = RepositorySnapshot {
            branch: Some("feature/中文历史".into()),
            remote: Some("origin".into()),
            remote_branch: Some("feature/中文历史".into()),
            upstream: true,
            ahead_behind: Some((2, 1)),
            commits: vec![HistoryCommit {
                sha: "a".repeat(40),
                summary: "fix(desktop): 支持中文显示、很长的提交说明以及网关历史文件差异查看"
                    .into(),
                author: "测试作者".into(),
                time: 1_700_000_000,
            }],
            has_more: false,
        };
        app.git.selected_branch = Some("feature/中文历史".into());
        app.git.git_repository.selected = Some("a".repeat(40));
        app.git.git_repository.detail = Some(HistoryDetail {
            message: "修复：中文显示与提交历史\n\n支持作者、文件和历史差异。".into(),
            files: vec![
                HistoryFile {
                    path: "crates/中文模块.rs".into(),
                    old_path: None,
                    status: vw_api_git::GitFileStatus::Modified,
                    old_content: Some("fn main() {\n    // 旧内容\n}\n".into()),
                    new_content: Some("fn main() {\n    // 新的中文内容\n}\n".into()),
                    notice: None,
                    insertions: 1,
                    deletions: 1,
                },
                HistoryFile {
                    path: "crates/很长的新增文件路径/新增.rs".into(),
                    old_path: None,
                    status: vw_api_git::GitFileStatus::Added,
                    old_content: Some(String::new()),
                    new_content: Some("新文件".into()),
                    notice: None,
                    insertions: 1,
                    deletions: 0,
                },
                HistoryFile {
                    path: "删除文件.txt".into(),
                    old_path: None,
                    status: vw_api_git::GitFileStatus::Deleted,
                    old_content: Some("已删除".into()),
                    new_content: Some(String::new()),
                    notice: None,
                    insertions: 0,
                    deletions: 1,
                },
            ],
        });
        app.git.git_repository.selected_file = Some(0);
        app.git.git_repository.remote_busy = true;
        app.git.git_repository.remote_action = Some(RemoteAction::Fetch);
        app.git.git_repository.remote_animation_frame = 8;
        if !app.git.git_repository.history {
            let file = app.git.git_repository.detail.as_ref().unwrap().files[0].clone();
            let old = file.old_content.unwrap();
            let new = file.new_content.unwrap();
            app.git.show_git_diff_summary = false;
            app.git.git_diff_file_metas = vec![super::DiffFileMeta {
                path: file.path.clone(),
                status: desktop_git_ui::git_panel::utils::FileStatus::Modified,
                submodule_needs_commit: false,
                old_oid: None,
                old_size: old.len() as u64,
                new_size: new.len() as u64,
                new_exists: true,
                insertions: 1,
                deletions: 1,
            }];
            app.git.git_diff_contents.insert(file.path.clone(), (old, new));
            app.git.git_diff_file_metas_repo_path = app.navigation_tabs.project_path.clone();
            app.set_single_expanded_file(file.path);
        }
        if name.starts_with("preview-") {
            let task = crate::app::message::git::update(
                &mut app,
                crate::app::message::GitMessage::PreviewHistoryFile(0),
            );
            use iced_runtime::futures::futures::StreamExt;
            let mut stream = iced_runtime::task::into_stream(task).unwrap();
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(crate::app::Message::Preview(message)) = action
                {
                    let _ = crate::app::message::preview::update(&mut app, *message);
                }
            }
            assert!(!app.git.show_git_copy_modal);
            assert!(app.navigation_tabs.preview_tabs[0].read_only);
        } else if app.git.git_repository.history {
            app.git.git_repository.file_menu = Some(1);
        }
        let mut element = if name.starts_with("preview-") {
            crate::app::components::preview_panel::view(&app)
        } else {
            unreachable!("this host contract only renders snapshot previews")
        };
        let mut renderer =
            <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
                .await
                .unwrap();
        let bounds = Size::new(width as f32, 650.0);
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, bounds),
        );
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &renderer::Style { text_color: theme.palette().text },
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &Rectangle::with_size(bounds),
        );
        if app.git.git_repository.history && !name.starts_with("preview-") {
            let mut overlay = element
                .as_widget_mut()
                .overlay(
                    &mut tree,
                    Layout::new(&node),
                    &renderer,
                    &Rectangle::with_size(bounds),
                    iced::Vector::ZERO,
                )
                .expect("history file menu must expose its dropdown overlay");
            let menu_node = overlay.as_overlay_mut().layout(&renderer, bounds);
            overlay.as_overlay().draw(
                &mut renderer,
                &theme,
                &renderer::Style { text_color: theme.palette().text },
                Layout::new(&menu_node),
                mouse::Cursor::Unavailable,
            );
        }
        let pixels = renderer.screenshot(Size::new(width, 650), 1.0, theme.palette().background);
        assert!(pixels.chunks_exact(4).any(|pixel| pixel[3] > 0));
        image::save_buffer(
            format!("/tmp/shiju-git-history-{name}-{width}.png"),
            &pixels,
            width,
            650,
            image::ColorType::Rgba8,
        )
        .unwrap();
        let added = pixels
            .chunks_exact(4)
            .filter(|pixel| {
                pixel[1] > pixel[0].saturating_add(8) && pixel[1] > pixel[2].saturating_add(8)
            })
            .count();
        let deleted = pixels
            .chunks_exact(4)
            .filter(|pixel| {
                pixel[0] > pixel[1].saturating_add(8) && pixel[0] > pixel[2].saturating_add(8)
            })
            .count();
        if name.starts_with("preview-") {
            continue;
        }
        assert!(added > 500, "added rows must remain visible: {name} {width}, pixels={added}");
        assert!(
            deleted > 500,
            "deleted rows must remain visible: {name} {width}, pixels={deleted}"
        );
    }
}
