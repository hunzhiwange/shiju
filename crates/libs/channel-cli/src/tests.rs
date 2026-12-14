use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    struct FailingReader;

    #[cfg(not(target_arch = "wasm32"))]
    impl tokio::io::AsyncRead for FailingReader {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            _buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Err(std::io::Error::other("read failed")))
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    impl tokio::io::AsyncBufRead for FailingReader {
        fn poll_fill_buf(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<&[u8]>> {
            std::task::Poll::Ready(Err(std::io::Error::other("read failed")))
        }

        fn consume(self: std::pin::Pin<&mut Self>, _amt: usize) {}
    }

    #[test]
    fn cli_channel_name() {
        assert_eq!(CliChannel::new().name(), "cli");
    }

    #[tokio::test]
    async fn cli_channel_send_does_not_panic() {
        let ch = CliChannel::new();

        let result = ch
            .send(&SendMessage {
                content: "hello".into(),
                recipient: "user".into(),
                subject: None,
                thread_ts: None,
            })
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn cli_channel_send_empty_message() {
        let ch = CliChannel::new();

        let result = ch
            .send(&SendMessage {
                content: String::new(),
                recipient: String::new(),
                subject: None,
                thread_ts: None,
            })
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn cli_channel_health_check() {
        let ch = CliChannel::new();

        assert!(ch.health_check().await);
    }

    #[test]
    fn channel_message_struct() {
        let msg = ChannelMessage {
            instance_id: "default".to_string(),
            id: "test-id".into(),
            sender: "user".into(),
            reply_target: "user".into(),
            content: "hello".into(),
            channel: "cli".into(),
            timestamp: 1_234_567_890,
            thread_ts: None,
        };

        assert_eq!(msg.id, "test-id");
        assert_eq!(msg.sender, "user");
        assert_eq!(msg.reply_target, "user");
        assert_eq!(msg.content, "hello");
        assert_eq!(msg.channel, "cli");
        assert_eq!(msg.timestamp, 1_234_567_890);
    }

    #[test]
    fn channel_message_clone() {
        let msg = ChannelMessage {
            instance_id: "default".to_string(),
            id: "id".into(),
            sender: "s".into(),
            reply_target: "s".into(),
            content: "c".into(),
            channel: "ch".into(),
            timestamp: 0,
            thread_ts: None,
        };

        let cloned = msg.clone();

        assert_eq!(cloned.id, msg.id);
        assert_eq!(cloned.content, msg.content);
    }

    #[test]
    fn cli_channel_is_zero_sized_and_constructible() {
        let channel = CliChannel::new();

        assert_eq!(std::mem::size_of_val(&channel), 0);
        assert_eq!(channel.name(), "cli");
    }

    #[test]
    fn unix_timestamp_secs_returns_elapsed_seconds() {
        let now = std::time::UNIX_EPOCH + std::time::Duration::from_secs(42);

        assert_eq!(unix_timestamp_secs(now), 42);
    }

    #[test]
    fn unix_timestamp_secs_returns_zero_before_epoch() {
        let now = std::time::UNIX_EPOCH - std::time::Duration::from_secs(1);

        assert_eq!(unix_timestamp_secs(now), 0);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn listen_from_reader_trims_skips_empty_and_stops_at_eof() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let reader = tokio::io::BufReader::new(std::io::Cursor::new(b"\n  hello  \n\t \n"));

        listen_from_reader(Box::new(reader), tx).await.unwrap();

        let msg = rx.recv().await.unwrap();

        assert!(!msg.id.is_empty());
        assert_eq!(msg.sender, "user");
        assert_eq!(msg.reply_target, "user");
        assert_eq!(msg.content, "hello");
        assert_eq!(msg.channel, "cli");
        assert!(msg.timestamp > 0);
        assert_eq!(msg.thread_ts, None);
        assert!(rx.recv().await.is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn listen_from_reader_stops_on_quit_command() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let reader = tokio::io::BufReader::new(std::io::Cursor::new(b"/quit\nhello\n"));

        listen_from_reader(Box::new(reader), tx).await.unwrap();

        assert!(rx.recv().await.is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn listen_from_reader_stops_on_exit_command() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let reader = tokio::io::BufReader::new(std::io::Cursor::new(b"/exit\nhello\n"));

        listen_from_reader(Box::new(reader), tx).await.unwrap();

        assert!(rx.recv().await.is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn listen_from_reader_stops_when_receiver_is_closed() {
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let reader = tokio::io::BufReader::new(std::io::Cursor::new(b"hello\nignored\n"));
        drop(rx);

        listen_from_reader(Box::new(reader), tx).await.unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn listen_from_reader_stops_on_read_error() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);

        listen_from_reader(Box::new(FailingReader), tx).await.unwrap();

        assert!(rx.recv().await.is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn cli_channel_listen_reads_stdin_until_quit_command() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let reader =
            tokio::io::BufReader::new(std::io::Cursor::new(b"  hello  \n/quit\nignored\n"));

        listen_from_reader(Box::new(reader), tx).await.unwrap();

        let msg = rx.recv().await.unwrap();

        assert_eq!(msg.content, "hello");
        assert!(rx.recv().await.is_none());
    }
}
