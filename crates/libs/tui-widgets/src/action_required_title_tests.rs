    use super::*;

    #[test]
    fn action_required_title_keeps_security_surface_visible() {
        assert_eq!(
            build_action_required_title_text(
                ACTION_REQUIRED_PREVIEW_PREFIX,
                [ActionRequiredTitleItem::Spinner, ActionRequiredTitleItem::Approval],
                &[],
                |item| (item == ActionRequiredTitleItem::Approval).then(|| "approval".to_string()),
            ),
            "[ ! ] Action Required | approval"
        );
    }
