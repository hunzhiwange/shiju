use super::system_settings_search::{SystemSettingsSearchTarget, catalog};
use crate::app::App;
use crate::app::state::ModelConfigTab;

#[test]
fn catalog_extracts_unique_navigable_child_tabs_and_scoped_keywords() {
    let app = App::new().0;
    let entries = catalog(&app);
    let child_entries = entries
        .iter()
        .filter(|entry| !matches!(entry.target, SystemSettingsSearchTarget::TopLevel(_)))
        .collect::<Vec<_>>();

    for (index, entry) in child_entries.iter().enumerate() {
        assert!(entry.parent_label.is_some(), "child entry lacks parent path: {entry:?}");
        assert!(
            !child_entries[..index].iter().any(|other| other.target == entry.target),
            "duplicate child target: {:?}",
            entry.target
        );
    }

    macro_rules! assert_target_count {
        ($pattern:pat, $expected:expr) => {
            assert_eq!(
                child_entries.iter().filter(|entry| matches!(entry.target, $pattern)).count(),
                $expected
            );
        };
    }
    assert_target_count!(SystemSettingsSearchTarget::General(_), 4);
    assert_target_count!(SystemSettingsSearchTarget::Models(_), 4);
    assert_target_count!(SystemSettingsSearchTarget::Agents(_), 9);
    assert_target_count!(
        SystemSettingsSearchTarget::Channels(_),
        if cfg!(target_arch = "wasm32") { 7 } else { 8 }
    );
    assert_target_count!(SystemSettingsSearchTarget::Autonomy(_), 1);
    assert_target_count!(SystemSettingsSearchTarget::Security(_), 3);
    let permissions = entries.iter().find(|entry| entry.matches("执行权限")).unwrap();
    assert_eq!(
        permissions.target,
        SystemSettingsSearchTarget::Autonomy(crate::app::state::AutonomySettingsTab::Permissions)
    );
    assert_eq!(permissions.target.page(), super::system_settings::SystemTab::Security);
    assert_eq!(permissions.original_parent_label, Some("安全配置"));
    use crate::app::state::SecuritySettingsTab;
    for (query, tab) in [("审计日志", SecuritySettingsTab::Audit), ("重定向", SecuritySettingsTab::Bash)] {
        assert!(entries.iter().any(|entry|
            entry.target == SystemSettingsSearchTarget::Security(tab) && entry.matches(query)
        ));
    }
    assert_target_count!(SystemSettingsSearchTarget::Gateway(_), 2);
    assert_target_count!(SystemSettingsSearchTarget::Network(_), 5);
    assert_target_count!(SystemSettingsSearchTarget::AgentMcp(_), 4);

    let ocr_matches = child_entries
        .iter()
        .filter(|entry| entry.matches("OCR"))
        .map(|entry| entry.target)
        .collect::<Vec<_>>();
    assert_eq!(ocr_matches, vec![SystemSettingsSearchTarget::Models(ModelConfigTab::Multimodal)]);
    assert_eq!(
        child_entries
            .iter()
            .filter(|entry| entry.matches("allowedTools"))
            .map(|entry| entry.target)
            .collect::<Vec<_>>(),
        vec![SystemSettingsSearchTarget::AgentMcp(crate::app::state::McpSettingsTab::Servers)]
    );

    #[cfg(target_arch = "wasm32")]
    assert!(!child_entries.iter().any(|entry| {
        entry.target
            == SystemSettingsSearchTarget::Channels(crate::app::state::ChannelsSettingsTab::Email)
    }));
}
