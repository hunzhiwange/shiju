use clap::Parser;

#[test]
fn acp_command_has_no_command_specific_flags() {
    let parsed = super::cli::Cli::try_parse_from(["vibewindow", "acp"]).expect("ACP command");
    assert!(matches!(parsed.command, super::cli::Commands::Acp));
    assert!(super::cli::Cli::try_parse_from(["vibewindow", "acp", "--listen"]).is_err());
}

#[test]
fn collab_31_only_explicit_requests_bypass_local_initialization() {
    for args in [vec![], vec!["-m", "@reviewer"]] {
        let cli =
            super::cli::Cli::try_parse_from(["shiju", "agent"].into_iter().chain(args)).unwrap();
        assert!(super::collaboration_args(&cli.command).is_none());
    }
    let cli = super::cli::Cli::try_parse_from([
        "shiju",
        "agent",
        "--collaborate",
        "--with-agent",
        "a",
        "--jsonl",
        "-m",
        "review",
    ])
    .unwrap();
    let (message, keys, jsonl) = super::collaboration_args(&cli.command).unwrap();
    assert_eq!(message, "review");
    assert_eq!(keys, ["a"]);
    assert!(jsonl);
}
