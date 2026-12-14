use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    struct TestHook {
        name: String,
        priority: i32,
    }

    impl TestHook {
        fn new(name: &str, priority: i32) -> Self {
            Self { name: name.to_string(), priority }
        }
    }

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl HookHandler for TestHook {
        fn name(&self) -> &str {
            &self.name
        }

        fn priority(&self) -> i32 {
            self.priority
        }
    }

    #[test]
    fn hook_result_is_cancel() {
        let ok: HookResult<String> = HookResult::Continue("hi".into());
        assert!(!ok.is_cancel());

        let cancel: HookResult<String> = HookResult::Cancel("blocked".into());
        assert!(cancel.is_cancel());
    }

    #[test]
    fn hook_result_clone_preserves_variant_payloads() {
        let continued = HookResult::Continue(vec!["first".to_string(), "第二项".to_string()]);
        let cancelled: HookResult<Vec<String>> = HookResult::Cancel("策略拒绝".to_string());
        let continued_clone = continued.clone();
        let cancelled_clone = cancelled.clone();

        assert_eq!(expect_continue(continued), vec!["first".to_string(), "第二项".to_string()]);
        assert_eq!(
            expect_continue(continued_clone),
            vec!["first".to_string(), "第二项".to_string()]
        );
        assert!(cancelled.is_cancel());

        match cancelled_clone {
            HookResult::Cancel(reason) => assert_eq!(reason, "策略拒绝"),
            HookResult::Continue(_) => panic!("expected cloned result to remain cancelled"),
        }
    }

    #[test]
    fn default_priority_is_zero() {
        struct MinimalHook;

        #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
        #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
        impl HookHandler for MinimalHook {
            fn name(&self) -> &str {
                "minimal"
            }
        }

        assert_eq!(MinimalHook.priority(), 0);
    }

    fn expect_continue<T>(result: HookResult<T>) -> T {
        match result {
            HookResult::Continue(value) => value,
            HookResult::Cancel(reason) => panic!("unexpected cancel: {reason}"),
        }
    }

    fn channel_message(content: &str) -> ChannelMessage {
        ChannelMessage {
            instance_id: "default".to_string(),
            id: "msg-1".to_string(),
            sender: "sender".to_string(),
            reply_target: "reply".to_string(),
            content: content.to_string(),
            channel: "cli".to_string(),
            timestamp: 7,
            thread_ts: None,
        }
    }

    #[tokio::test]
    async fn default_void_hooks_are_noops() {
        let hook = TestHook::new("test", 0);
        let messages = vec![ChatMessage::user("hello")];
        let response = ChatResponse {
            text: Some("ok".to_string()),
            tool_calls: Vec::new(),
            usage: None,
            reasoning_content: None,
        };
        let result = ToolResult { success: true, output: "done".to_string(), error: None };

        hook.on_gateway_start("localhost", 3000).await;
        hook.on_gateway_stop().await;
        hook.on_session_start("session", "telegram").await;
        hook.on_session_end("session", "telegram").await;
        hook.on_llm_input(&messages, "model").await;
        hook.on_llm_output(&response).await;
        hook.on_after_tool_call("shell", &result, std::time::Duration::from_millis(3)).await;
        hook.on_message_sent("cli", "user", "hello").await;

        assert_eq!(hook.name(), "test");
    }

    #[tokio::test]
    async fn default_modifying_hooks_pass_through_all_inputs() {
        let hook = TestHook::new("test", 0);

        assert_eq!(
            expect_continue(hook.before_model_resolve("openai".into(), "gpt".into()).await),
            ("openai".to_string(), "gpt".to_string())
        );
        assert_eq!(expect_continue(hook.before_prompt_build("prompt".into()).await), "prompt");

        let (messages, model) =
            expect_continue(hook.before_llm_call(vec![ChatMessage::user("hi")], "m".into()).await);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, "hi");
        assert_eq!(model, "m");

        let (name, args) = expect_continue(
            hook.before_tool_call("shell".into(), serde_json::json!({"cmd": "ls"})).await,
        );
        assert_eq!(name, "shell");
        assert_eq!(args["cmd"], "ls");

        let received = expect_continue(hook.on_message_received(channel_message("body")).await);
        assert_eq!(received.content, "body");

        assert_eq!(
            expect_continue(
                hook.on_message_sending("cli".into(), "user".into(), "hello".into()).await
            ),
            ("cli".to_string(), "user".to_string(), "hello".to_string())
        );
    }

    #[tokio::test]
    async fn default_modifying_hooks_preserve_structured_payloads() {
        let hook = TestHook::new("test", 0);
        let messages = vec![
            ChatMessage { role: "system".to_string(), content: String::new() },
            ChatMessage { role: "user".to_string(), content: "你好\0world".to_string() },
        ];
        let args = serde_json::json!({
            "array": [null, true, 42],
            "nested": {"text": "值"}
        });
        let message = ChannelMessage {
            instance_id: "default".to_string(),
            id: "message-id".to_string(),
            sender: "sender-id".to_string(),
            reply_target: "reply-id".to_string(),
            content: String::new(),
            channel: "channel-id".to_string(),
            timestamp: u64::MAX,
            thread_ts: Some("thread-id".to_string()),
        };

        let (passed_messages, model) =
            expect_continue(hook.before_llm_call(messages, "模型/版本".to_string()).await);
        assert_eq!(passed_messages.len(), 2);
        assert_eq!(passed_messages[0].role, "system");
        assert_eq!(passed_messages[0].content, "");
        assert_eq!(passed_messages[1].role, "user");
        assert_eq!(passed_messages[1].content, "你好\0world");
        assert_eq!(model, "模型/版本");

        let (tool_name, passed_args) =
            expect_continue(hook.before_tool_call("工具".to_string(), args.clone()).await);
        assert_eq!(tool_name, "工具");
        assert_eq!(passed_args, args);

        let passed_message = expect_continue(hook.on_message_received(message).await);
        assert_eq!(passed_message.id, "message-id");
        assert_eq!(passed_message.sender, "sender-id");
        assert_eq!(passed_message.reply_target, "reply-id");
        assert_eq!(passed_message.content, "");
        assert_eq!(passed_message.channel, "channel-id");
        assert_eq!(passed_message.timestamp, u64::MAX);
        assert_eq!(passed_message.thread_ts.as_deref(), Some("thread-id"));
    }

    #[cfg(target_arch = "wasm32")]
    #[test]
    fn wasm_hook_handler_bounds_accept_non_send_non_sync_types() {
        use std::{cell::RefCell, rc::Rc};

        fn assert_hook_handler_bounds<T: HookHandlerBounds>() {}

        assert_hook_handler_bounds::<Rc<RefCell<()>>>();
    }
}
