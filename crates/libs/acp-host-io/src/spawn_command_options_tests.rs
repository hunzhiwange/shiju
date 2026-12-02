//! 验证启动命令构造会将显式环境覆盖传递给子进程。

use super::*;
use std::collections::HashMap;

// 该用例固定显式环境变量覆盖的键和值均保持不变。
#[test]
fn build_spawn_command_applies_env_overrides() {
    let mut env = HashMap::new();
    env.insert("VW_ACP_TEST_ENV".to_string(), "ok".to_string());

    let command =
        build_spawn_command(std::env::current_exe().unwrap(), &[] as &[&str], None, &env).unwrap();
    let found = command
        .as_std()
        .get_envs()
        .any(|(key, value)| key == "VW_ACP_TEST_ENV" && value == Some(std::ffi::OsStr::new("ok")));

    assert!(found);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_platform_spawn_uses_child_path_and_preserves_arguments() {
    use std::os::unix::fs::PermissionsExt;

    let cwd = tempfile::Builder::new().prefix("ACP 工作区 ").tempdir().unwrap();
    let shim = cwd.path().join("sh");
    std::fs::write(&shim, "#!/bin/sh\nprintf '%s\\0' \"$PWD\" \"$TEST_VALUE\" \"$@\"\n").unwrap();
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o700)).unwrap();

    let env = HashMap::from([
        ("PATH".into(), cwd.path().to_str().unwrap().into()),
        ("TEST_VALUE".into(), "环境 空格".into()),
    ]);
    let args = ["", "参数 空格", "$(literal);*"];
    let output =
        build_spawn_command("sh", &args, Some(cwd.path()), &env).unwrap().output().await.unwrap();
    assert!(output.status.success());
    let expected = [cwd.path().to_str().unwrap(), "环境 空格", args[0], args[1], args[2]];
    assert_eq!(output.stdout, format!("{}\0", expected.join("\0")).as_bytes());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_platform_spawn_reports_missing_program_with_explicit_path() {
    let cwd = tempfile::tempdir().unwrap();
    let env = HashMap::from([("PATH".into(), cwd.path().to_str().unwrap().into())]);
    let error = build_spawn_command("sh", &[] as &[&str], Some(cwd.path()), &env)
        .unwrap()
        .spawn()
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_platform_spawn_runs_npm_style_shim_with_child_node() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let cwd = tempfile::Builder::new().prefix("npm 软件包 ").tempdir().unwrap();
    let entry = cwd.path().join("入口 文件.js");
    let node = cwd.path().join("node");
    symlink(&entry, cwd.path().join("代理 shim")).unwrap();
    std::fs::write(&entry, "#!/usr/bin/env node\n").unwrap();
    // Stand in for Node so the test does not require installing an upstream runtime.
    std::fs::write(&node, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
    for path in [&entry, &node] {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let env = HashMap::from([("PATH".into(), cwd.path().to_str().unwrap().into())]);
    let run =
        || build_spawn_command("./代理 shim", &["中文 参数"], Some(cwd.path()), &env).unwrap();
    let output = run().output().await.unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, "./代理 shim\n中文 参数\n".as_bytes());

    std::fs::remove_file(node).unwrap();
    let missing_node = run().output().await.unwrap();
    assert_eq!(missing_node.status.code(), Some(127));
}

#[cfg(windows)]
fn windows_echo_args(payload: &[&str]) -> Vec<String> {
    let (_, module) = module_path!().split_once("::").unwrap();
    let mut args = vec![
        "--ignored".into(),
        "--exact".into(),
        format!("{module}::windows_argv_echo_fixture"),
        "--nocapture".into(),
        "--".into(),
    ];
    args.extend(payload.iter().map(|arg| (*arg).into()));
    args
}

#[cfg(windows)]
#[test]
#[ignore = "spawned by the Windows argv tests"]
fn windows_argv_echo_fixture() {
    let args = std::env::args().collect::<Vec<_>>();
    let Some(delimiter) = args.iter().position(|arg| arg == "--") else {
        return;
    };
    let record = serde_json::json!({
        "argv": &args[delimiter + 1..],
        "first": args[1],
        "cwd": std::env::current_dir().unwrap().canonicalize().unwrap(),
        "executable": std::env::current_exe().unwrap().canonicalize().unwrap(),
    });
    println!("ACP_ARGV={record}");
    eprintln!("ACP_STDERR=中文诊断");
}

#[cfg(windows)]
async fn windows_echo(mut command: Command) -> serde_json::Value {
    let output = command.output().await.unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(stderr.contains("ACP_STDERR=中文诊断"), "{stderr}");
    let record =
        stdout.lines().find_map(|line| line.split_once("ACP_ARGV=").map(|(_, record)| record));
    serde_json::from_str(record.expect("argv fixture output")).unwrap()
}

#[cfg(windows)]
#[tokio::test]
async fn windows_acp_command_native_path_override_and_argv() {
    let root = tempfile::Builder::new().prefix("ACP 中文 ").tempdir().unwrap();
    let aliases = root.path().join("Microsoft/WindowsApps");
    let bin = root.path().join("代理 bin");
    let cwd = root.path().join("工作区");
    for directory in [&aliases, &bin, &cwd] {
        std::fs::create_dir_all(directory).unwrap();
    }
    std::fs::write(aliases.join("fixture.exe"), b"alias").unwrap();
    std::fs::write(bin.join("fixture.com"), b"").unwrap();
    std::fs::write(cwd.join("fixture.exe"), b"cwd must not win").unwrap();
    let executable = bin.join("fixture.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &executable).unwrap();
    let env = HashMap::from([
        (
            "pAtH".into(),
            std::env::join_paths([Path::new(""), Path::new("relative"), &aliases, &bin])
                .unwrap()
                .into_string()
                .unwrap(),
        ),
        ("pAtHeXt".into(), ".PS1;.COM;.EXE".into()),
        ("ACP_EXPAND".into(), "unexpected expansion".into()),
    ]);
    let payload =
        ["参数 空格", "%ACP_EXPAND%", "\"引号\"", "", "尾部 \\", "*", "& echo unexpected"];
    let args = windows_echo_args(&payload);
    let record =
        windows_echo(build_spawn_command("fixture", &args, Some(&cwd), &env).unwrap()).await;
    assert_eq!(record["argv"], serde_json::json!(payload));
    assert_eq!(record["cwd"], serde_json::json!(cwd.canonicalize().unwrap()));
    assert_eq!(record["executable"], serde_json::json!(executable.canonicalize().unwrap()));

    let relative = build_spawn_command(r"..\代理 bin\fixture", &args, Some(&cwd), &env).unwrap();
    assert_eq!(relative.as_std().get_program(), executable.canonicalize().unwrap().as_os_str());
    for name in ["missing", "fixture.ps1", r"C:fixture.exe", r"\fixture.exe"] {
        assert!(build_spawn_command(name, &args, Some(&cwd), &env).is_err(), "{name}");
    }
}

#[cfg(windows)]
#[tokio::test]
async fn windows_acp_command_uses_npm_node_and_pins_explicit_entry() {
    let root = tempfile::Builder::new().prefix("npm 中文 ").tempdir().unwrap();
    let entry = root.path().join("node_modules/@fixture/package/入口 文件.js");
    std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
    std::fs::write(&entry, b"// Node is substituted by the argv fixture").unwrap();
    let node = root.path().join("node.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &node).unwrap();
    let shim = root.path().join("agent.cmd");
    // cmd-shim's no-flags Node template, with the normal CRLF line endings.
    let script = concat!(
        "@ECHO off\nGOTO start\n:find_dp0\nSET dp0=%~dp0\nEXIT /b\n:start\nSETLOCAL\nCALL :find_dp0\n\n",
        "IF EXIST \"%dp0%\\node.exe\" (\n  SET \"_prog=%dp0%\\node.exe\"\n) ELSE (\n  SET \"_prog=node\"\n)\n\n",
        "endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & ",
        "set PATHEXT=%PATHEXT:;.JS;=;% & \"%_prog%\"  \"%dp0%\\node_modules\\@fixture\\package\\入口 文件.js\" %*\n"
    );
    std::fs::write(&shim, script.replace('\n', "\r\n")).unwrap();
    let env = HashMap::from([("PATH".into(), root.path().to_str().unwrap().into())]);
    let payload = ["空 格", "%", "\"", "", "trail\\", "*"];
    let args = windows_echo_args(&payload);
    let record =
        windows_echo(build_spawn_command("agent", &args, Some(root.path()), &env).unwrap()).await;
    assert_eq!(record["argv"], serde_json::json!(payload));
    assert_eq!(record["first"], serde_json::json!(entry.canonicalize().unwrap()));
    assert_eq!(record["executable"], serde_json::json!(node.canonicalize().unwrap()));

    // An explicitly verified entry keeps its identity even when PATH supplies the same shim name.
    let command = build_spawn_command(&entry, &args, Some(root.path()), &env).unwrap();
    assert_eq!(command.as_std().get_args().next(), Some(entry.canonicalize().unwrap().as_os_str()));
    std::fs::write(&shim, script.replace("入口 文件.js", "不存在.js")).unwrap();
    assert!(build_spawn_command("agent", &args, Some(root.path()), &env).is_err());
}

#[cfg(windows)]
#[tokio::test]
async fn windows_acp_command_fixed_batch_uses_system_cmd_and_rejects_unsafe_args() {
    let root = tempfile::Builder::new().prefix("批处理 ").tempdir().unwrap();
    let fixture = root.path().join("argv fixture.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &fixture).unwrap();
    let shim = root.path().join("agent.cmd");
    std::fs::write(&shim, b"@\"%~dp0argv fixture.exe\" %*\r\n").unwrap();
    let fake_cmd = root.path().join("cmd.exe");
    std::fs::write(&fake_cmd, b"PATH and COMSPEC must not select this").unwrap();
    let env = HashMap::from([
        ("PATH".into(), root.path().to_str().unwrap().into()),
        ("COMSPEC".into(), fake_cmd.to_str().unwrap().into()),
    ]);
    let args = windows_echo_args(&["参数 空格", "safe"]);
    let command = build_spawn_command(&shim, &args, Some(root.path()), &env).unwrap();
    let record = windows_echo(command).await;
    assert_eq!(record["argv"], serde_json::json!(["参数 空格", "safe"]));
    assert_eq!(record["executable"], serde_json::json!(fixture.canonicalize().unwrap()));

    std::fs::write(&shim, b"@echo unexpected>unexpected.txt\r\n").unwrap();
    for arg in ["*", "?", "%PATH%", "a\"b", "", "trail\\", "a\nb", "a & echo unexpected"] {
        let args = windows_echo_args(&[arg]);
        let err = build_spawn_command(&shim, &args, Some(root.path()), &env).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{arg:?}");
    }
    assert!(!root.path().join("unexpected.txt").exists());
}
