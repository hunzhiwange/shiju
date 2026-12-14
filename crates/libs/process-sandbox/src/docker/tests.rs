use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    #[test]
    fn docker_sandbox_name() {
        let sandbox = DockerSandbox::default();
        assert_eq!(sandbox.name(), "docker");
    }

    #[test]
    fn docker_sandbox_default_image() {
        let sandbox = DockerSandbox::default();
        assert_eq!(sandbox.image, "alpine:latest");
    }

    #[test]
    fn docker_sandbox_description_and_availability_are_stable() {
        let sandbox = DockerSandbox::default();
        assert_eq!(sandbox.description(), "Docker container isolation (requires docker)");
        assert_eq!(sandbox.is_available(), DockerSandbox::is_installed());
    }

    #[test]
    fn docker_with_custom_image() {
        let result = DockerSandbox::with_image("ubuntu:latest".to_string());
        match result {
            Ok(sandbox) => assert_eq!(sandbox.image, "ubuntu:latest"),
            Err(_) => assert!(!DockerSandbox::is_installed()),
        }
    }

    #[test]
    fn docker_new_and_probe_follow_installation_probe() {
        let installed = DockerSandbox::is_installed();
        assert_eq!(DockerSandbox::new().is_ok(), installed);
        assert_eq!(DockerSandbox::probe().is_ok(), installed);
    }

    #[test]
    fn docker_wrap_command_includes_isolation_flags() {
        let sandbox = DockerSandbox::default();
        let mut cmd = Command::new("echo");
        cmd.arg("hello");
        sandbox.wrap_command(&mut cmd).unwrap();

        assert_eq!(
            cmd.get_program().to_string_lossy(),
            "docker",
            "wrapped command should use docker as program"
        );

        let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().to_string()).collect();

        assert!(args.contains(&"run".to_string()), "must include 'run' subcommand");
        assert!(args.contains(&"--rm".to_string()), "must include --rm for auto-cleanup");
        assert!(args.contains(&"--network".to_string()), "must include --network flag");
        assert!(args.contains(&"none".to_string()), "network must be set to 'none' for isolation");
        assert!(args.contains(&"--memory".to_string()), "must include --memory limit");
        assert!(args.contains(&"512m".to_string()), "memory limit must be 512m");
        assert!(args.contains(&"--cpus".to_string()), "must include --cpus limit");
        assert!(args.contains(&"1.0".to_string()), "CPU limit must be 1.0");
    }

    #[test]
    fn docker_wrap_command_preserves_original_command() {
        let sandbox = DockerSandbox::default();
        let mut cmd = Command::new("ls");
        cmd.arg("-la");
        sandbox.wrap_command(&mut cmd).unwrap();

        let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().to_string()).collect();

        assert!(args.contains(&"alpine:latest".to_string()), "must include the container image");
        assert!(args.contains(&"ls".to_string()), "original program must be passed as argument");
        assert!(args.contains(&"-la".to_string()), "original args must be preserved");
    }

    #[test]
    fn docker_wrap_command_uses_custom_image() {
        let sandbox = DockerSandbox { image: "ubuntu:22.04".to_string() };
        let mut cmd = Command::new("echo");
        sandbox.wrap_command(&mut cmd).unwrap();

        let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().to_string()).collect();

        assert!(args.contains(&"ubuntu:22.04".to_string()), "must use the custom image");
    }

    #[test]
    fn docker_wrap_command_preserves_multiple_arguments_in_order() {
        let sandbox = DockerSandbox { image: "busybox:latest".to_string() };
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "echo hello"]);
        sandbox.wrap_command(&mut cmd).unwrap();

        let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().to_string()).collect();
        let image_pos = args.iter().position(|arg| arg == "busybox:latest").unwrap();
        assert_eq!(&args[image_pos + 1..], ["sh", "-c", "echo hello"]);
    }

    #[test]
    fn docker_sandbox_debug_and_clone() {
        let sandbox = DockerSandbox::default();
        let cloned = sandbox.clone();
        assert_eq!(format!("{:?}", sandbox), format!("{:?}", cloned));
        assert_eq!(sandbox.image, cloned.image);
    }

    #[test]
    fn docker_wrap_command_preserves_program_with_path() {
        let sandbox = DockerSandbox::default();
        let mut cmd = Command::new("/usr/bin/env");
        cmd.arg("SHELL=/bin/bash");
        sandbox.wrap_command(&mut cmd).unwrap();

        let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().to_string()).collect();

        assert!(
            args.contains(&"/usr/bin/env".to_string()),
            "original program path must be preserved as argument"
        );
        assert!(
            args.contains(&"SHELL=/bin/bash".to_string()),
            "original arguments must be preserved"
        );
    }

    #[test]
    fn docker_wrap_command_with_no_args() {
        let sandbox = DockerSandbox::default();
        let mut cmd = Command::new("true");
        sandbox.wrap_command(&mut cmd).unwrap();

        let program = cmd.get_program().to_string_lossy().to_string();
        assert_eq!(program, "docker", "program should be docker");

        let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().to_string()).collect();
        assert!(args.contains(&"true".to_string()), "original program must appear as argument");
    }

    #[test]
    fn docker_wrap_command_fully_replaces_command() {
        let sandbox = DockerSandbox::default();
        let mut cmd = Command::new("original_prog");
        cmd.args(["arg1", "arg2", "arg3"]);
        sandbox.wrap_command(&mut cmd).unwrap();

        let program = cmd.get_program().to_string_lossy().to_string();
        assert_eq!(program, "docker", "program must be fully replaced to docker");

        let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().to_string()).collect();

        for flag in &["run", "--rm", "--memory", "512m", "--cpus", "1.0", "--network", "none"] {
            assert!(args.contains(&flag.to_string()), "must contain flag: {}", flag);
        }

        assert!(args.contains(&"alpine:latest".to_string()), "must contain default image");

        assert!(args.contains(&"original_prog".to_string()), "original program must be in args");
        assert!(args.contains(&"arg1".to_string()), "original arg1 must be in args");
        assert!(args.contains(&"arg2".to_string()), "original arg2 must be in args");
        assert!(args.contains(&"arg3".to_string()), "original arg3 must be in args");
    }

    #[test]
    fn docker_with_empty_image() {
        let result = DockerSandbox::with_image("".to_string());
        match result {
            Ok(sandbox) => assert_eq!(
                sandbox.image, "",
                "empty image string should be accepted when docker is installed"
            ),
            Err(_) => assert!(
                !DockerSandbox::is_installed(),
                "error should only occur when docker is not installed"
            ),
        }
    }

    #[test]
    fn docker_wrap_command_with_empty_image() {
        let sandbox = DockerSandbox { image: "".to_string() };
        let mut cmd = Command::new("ls");
        sandbox.wrap_command(&mut cmd).unwrap();

        let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().to_string()).collect();
        assert!(args.contains(&"".to_string()), "empty image should appear as empty arg");
    }

    #[test]
    fn docker_with_image_wrap_consistency() {
        let result = DockerSandbox::with_image("python:3.11-slim".to_string());
        match result {
            Ok(sandbox) => {
                let mut cmd = Command::new("python");
                cmd.arg("-c");
                cmd.arg("print('hello')");
                sandbox.wrap_command(&mut cmd).unwrap();

                let args: Vec<String> =
                    cmd.get_args().map(|s| s.to_string_lossy().to_string()).collect();
                assert!(args.contains(&"python:3.11-slim".to_string()), "must use custom image");
                assert!(args.contains(&"-c".to_string()), "must preserve -c flag");
                assert!(args.contains(&"print('hello')".to_string()), "must preserve script arg");
            }
            Err(_) => assert!(!DockerSandbox::is_installed()),
        }
    }

    #[test]
    fn docker_is_available_consistent_with_is_installed() {
        let sandbox = DockerSandbox::default();
        assert_eq!(sandbox.is_available(), DockerSandbox::is_installed());
    }
}
