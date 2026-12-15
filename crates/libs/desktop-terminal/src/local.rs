pub fn subscription(term: &iced_term::Terminal) -> iced::Subscription<crate::message::TerminalMessage> {
    term.subscription()
        .with(term.widget_id().clone())
        .map(|(widget, event)| crate::message::TerminalMessage::PtyEvent(widget, event))
}

#[cfg(test)]
#[path = "local_subscription_tests.rs"]
mod subscription_tests;
