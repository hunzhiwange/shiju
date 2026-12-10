use super::{Archive, Channel, HostPlatform, MacosBundle, Recipe};
use vw_api_app_identity::AppId;

const MACOS_ARM64: &[HostPlatform] = &[HostPlatform::MacosArm64];
const MACOS_X64: &[HostPlatform] = &[HostPlatform::MacosX64];
const LINUX_ARM64: &[HostPlatform] = &[HostPlatform::LinuxArm64];
const LINUX_X64: &[HostPlatform] = &[HostPlatform::LinuxX64];
const LINUX: &[HostPlatform] = &[HostPlatform::LinuxArm64, HostPlatform::LinuxX64];

const fn archive(
    app: AppId,
    executable: &'static str,
    platforms: &'static [HostPlatform],
    releases: &'static [Archive],
) -> Recipe {
    Recipe { app, executable, platforms, channel: Channel::Archive(releases) }
}

const fn junie(platforms: &'static [HostPlatform], releases: &'static [Archive]) -> Recipe {
    Recipe {
        app: AppId::Junie,
        executable: "junie",
        platforms,
        channel: Channel::MacosBundle(MacosBundle {
            releases,
            path: "Applications/junie.app",
            signing_requirement: r#"anchor apple generic and certificate leaf[subject.OU] = "2ZEFAR8TH3" and identifier "com.intellij.ml.llm.matterhorn.ej.app.cli.standalone""#,
            launcher: JUNIE_LAUNCHER,
        }),
    }
}

pub(super) const RECIPES: &[Recipe] = &[
    archive(AppId::Goose, "goose", MACOS_ARM64, GOOSE),
    archive(AppId::Goose, "goose", MACOS_X64, GOOSE_X64),
    archive(AppId::Goose, "goose", LINUX, &[]),
    archive(AppId::VtCode, "vtcode", MACOS_ARM64, VTCODE),
    archive(AppId::VtCode, "vtcode", MACOS_X64, VTCODE_X64),
    archive(AppId::VtCode, "vtcode", LINUX, &[]),
    archive(AppId::Stakpak, "stakpak", MACOS_ARM64, STAKPAK),
    archive(AppId::Stakpak, "stakpak", MACOS_X64, STAKPAK_X64),
    archive(AppId::Stakpak, "stakpak", LINUX_ARM64, STAKPAK_LINUX_ARM64),
    archive(AppId::Stakpak, "stakpak", LINUX_X64, STAKPAK_LINUX_X64),
    archive(AppId::Poolside, "pool", MACOS_ARM64, POOLSIDE),
    archive(AppId::Poolside, "pool", MACOS_X64, POOLSIDE_X64),
    archive(AppId::Poolside, "pool", LINUX_ARM64, POOLSIDE_LINUX_ARM64),
    archive(AppId::Poolside, "pool", LINUX_X64, POOLSIDE_LINUX_X64),
    junie(MACOS_ARM64, JUNIE),
    junie(MACOS_X64, JUNIE_X64),
    archive(AppId::Junie, "junie", LINUX, &[]),
];

const GOOSE: &[Archive] = &[
    Archive {
        version: "1.62.0",
        url: "https://github.com/aaif-goose/goose/releases/download/v1.62.0/goose-aarch64-apple-darwin.tar.gz",
        sha256: digest("cf716ea1590822f5cd8481703d759d14867d7f78a91e23e2afe139b28b9ad79c"),
        executable_sha256: digest(
            "30e4f08bb3c04550e27c8e9d4a4f3e14b48a6f2702b71378ae0c6a169b9560f8",
        ),
        member: "goose",
    },
    Archive {
        version: "1.61.1",
        url: "https://github.com/aaif-goose/goose/releases/download/v1.61.1/goose-aarch64-apple-darwin.tar.gz",
        sha256: digest("e9e697504fbf0df389ebff883fd12cc675da654239b1d2d9825addcfa373f6c8"),
        executable_sha256: digest(
            "87dce2da28a0bfc5f3bba51c41469c57d2cecddc1f61da4b924ed7fceb281732",
        ),
        member: "goose",
    },
];

const GOOSE_X64: &[Archive] = &[
    Archive {
        version: "1.62.0",
        url: "https://github.com/aaif-goose/goose/releases/download/v1.62.0/goose-x86_64-apple-darwin.tar.gz",
        sha256: digest("b755054736683fd4a32cac14510a755d78080210845610c550e551483f85825b"),
        executable_sha256: digest(
            "8cc425435725d3f17bbca977d9e4196538351aba1dcd9a82d05109395ab37ce5",
        ),
        member: "goose",
    },
    Archive {
        version: "1.61.1",
        url: "https://github.com/aaif-goose/goose/releases/download/v1.61.1/goose-x86_64-apple-darwin.tar.gz",
        sha256: digest("9e8b22ed662464357f7af6c1cf88863eb4543fe9c68ed1a61194aa48105427c2"),
        executable_sha256: digest(
            "879ff276abf8810585c8cb6f283220fa0c729a214be62c8b8d9234169b90e659",
        ),
        member: "goose",
    },
];

const VTCODE: &[Archive] = &[
    Archive {
        version: "0.189.0",
        url: "https://github.com/vinhnx/VTCode/releases/download/0.189.0/vtcode-0.189.0-aarch64-apple-darwin.tar.gz",
        sha256: digest("282c8afe5946a2893fbba8f310b61b3eebd8f977177feb0c40728d0c5af501fc"),
        executable_sha256: digest(
            "68b7c11e2e10c8521a145eabafb42616a29ebe083defed91fac87e4df4f1ef0a",
        ),
        member: "vtcode",
    },
    Archive {
        version: "0.188.5",
        url: "https://github.com/vinhnx/VTCode/releases/download/0.188.5/vtcode-0.188.5-aarch64-apple-darwin.tar.gz",
        sha256: digest("5fe1634ca480556e2281c43f9a00509b210d31127df694c85b07398210158560"),
        executable_sha256: digest(
            "85b94247387401448b18bc795f8fe6d29d39d679b1ce3a125d0264e5bd62d729",
        ),
        member: "vtcode",
    },
];

const VTCODE_X64: &[Archive] = &[
    Archive {
        version: "0.189.0",
        url: "https://github.com/vinhnx/VTCode/releases/download/0.189.0/vtcode-0.189.0-x86_64-apple-darwin.tar.gz",
        sha256: digest("7062f6e38b1f020761ebe1bbeb32c0b3b1522d92072f357971772047b5341d80"),
        executable_sha256: digest(
            "7693bbef04bf5a7b392e7624ee50688d57343c3f16a8ccf16c1841f1f71b4379",
        ),
        member: "vtcode",
    },
    Archive {
        version: "0.188.5",
        url: "https://github.com/vinhnx/VTCode/releases/download/0.188.5/vtcode-0.188.5-x86_64-apple-darwin.tar.gz",
        sha256: digest("641965aeea4b0eb8ade61afcb0737e45c2059c4c97d49666a4a756d02ec93d58"),
        executable_sha256: digest(
            "2117add529e450820135ddeace086daac4297b2a1bc7e8f5cc04a9b9146c95ab",
        ),
        member: "vtcode",
    },
];

const STAKPAK: &[Archive] = &[
    Archive {
        version: "0.3.88",
        url: "https://github.com/stakpak/agent/releases/download/v0.3.88/stakpak-darwin-aarch64.tar.gz",
        sha256: digest("9c18808f7a3352a5ca2cbb9f123f2b2fafda03a5abef446c20065bb6ec629d1f"),
        executable_sha256: digest(
            "70c559eff250a5be0dcdb19f31f13dca86847ee57648dba78e531506bb482ebc",
        ),
        member: "stakpak",
    },
    Archive {
        version: "0.3.87",
        url: "https://github.com/stakpak/agent/releases/download/v0.3.87/stakpak-darwin-aarch64.tar.gz",
        sha256: digest("d1bfb4677dee380c27dfb29f1eb04a3d7c5a18db6bd9459e87705aed740f7a7f"),
        executable_sha256: digest(
            "139b45972dc34a245f15c8979b92646e7c53870fa3148bcf0c129a9346915fbb",
        ),
        member: "stakpak",
    },
];

const STAKPAK_X64: &[Archive] = &[
    Archive {
        version: "0.3.88",
        url: "https://github.com/stakpak/agent/releases/download/v0.3.88/stakpak-darwin-x86_64.tar.gz",
        sha256: digest("8f30de7df2fa267ec6e7d8ceecf6ed8f5dc7d37d4b489ef210070df3df38845b"),
        executable_sha256: digest(
            "72f527f00cb3f1e8b9d9b283b7cc3a92918fee91ad0d19ef04fec4979573b176",
        ),
        member: "stakpak",
    },
    Archive {
        version: "0.3.87",
        url: "https://github.com/stakpak/agent/releases/download/v0.3.87/stakpak-darwin-x86_64.tar.gz",
        sha256: digest("4cb75a4caa566ac3063e16e8a8bafa446adee93dbe2999140cac077d78b6d5da"),
        executable_sha256: digest(
            "b73521fab27820134bc1e4a4ce64c43b2f8ab3db8843681d834817d345a6fa36",
        ),
        member: "stakpak",
    },
];

const POOLSIDE: &[Archive] = &[
    Archive {
        version: "1.0.16",
        url: "https://github.com/poolsideai/pool/releases/download/v1.0.16/pool-darwin-arm64.tar.gz",
        sha256: digest("0932af3eb2b57a863acacb664ec8b2b1d3a76c2570a788b086001608cc585f74"),
        executable_sha256: digest(
            "5dcb0162fd21a535e4f67117125e7d205e27a6881862aa223d0424082848f874",
        ),
        member: "pool-darwin-arm64",
    },
    Archive {
        version: "1.0.15",
        url: "https://github.com/poolsideai/pool/releases/download/v1.0.15/pool-darwin-arm64.tar.gz",
        sha256: digest("42d971d91611ed22cf2023f05bae53a4d746c015203923b392fe9b170ccb0b71"),
        executable_sha256: digest(
            "a95748ccf14a991746d01e65b5a59d80bea81d2c729411a7109c3f5c7f18a001",
        ),
        member: "pool-darwin-arm64",
    },
];

const POOLSIDE_X64: &[Archive] = &[
    Archive {
        version: "1.0.16",
        url: "https://github.com/poolsideai/pool/releases/download/v1.0.16/pool-darwin-amd64.tar.gz",
        sha256: digest("6d75fae2d7de6c35b6b467b5f682935e3ecde8ff611cb620c56b7bd607e0afde"),
        executable_sha256: digest(
            "2975c304b985e5d3f554ffa02355b16e945e4b79c6a2e19d0dcd077864d1aa08",
        ),
        member: "pool-darwin-amd64",
    },
    Archive {
        version: "1.0.15",
        url: "https://github.com/poolsideai/pool/releases/download/v1.0.15/pool-darwin-amd64.tar.gz",
        sha256: digest("508490724fb63a7ff846e9d6f303d9ab9da875f0b18b26308d85cb03c8f43d6b"),
        executable_sha256: digest(
            "f9dd3d7039286fc08d350eb2f9c06150ca477bc7c4dde87cae8d66936a719dff",
        ),
        member: "pool-darwin-amd64",
    },
];

const STAKPAK_LINUX_ARM64: &[Archive] = &[
    Archive {
        version: "0.3.88",
        url: "https://github.com/stakpak/agent/releases/download/v0.3.88/stakpak-linux-aarch64.tar.gz",
        sha256: digest("8312b611b5a635ea7411555f082b0fb3b6d644f99007d2c6a1f30fc6c13e725d"),
        executable_sha256: digest(
            "0e549ba092f298ba7bebc57da1da8a8cb47ab9a71acbaca5d896a233d0c7c3c1",
        ),
        member: "stakpak",
    },
    Archive {
        version: "0.3.87",
        url: "https://github.com/stakpak/agent/releases/download/v0.3.87/stakpak-linux-aarch64.tar.gz",
        sha256: digest("5ffd9c23ca218cbb6e11c3fd2d6ec6890f24ab0eb50c7953f4032c6f85c68616"),
        executable_sha256: digest(
            "231dcaa492cfdb0e59d85459411be1dad23eda65c422d25509adbf0c5329366d",
        ),
        member: "stakpak",
    },
];

const STAKPAK_LINUX_X64: &[Archive] = &[
    Archive {
        version: "0.3.88",
        url: "https://github.com/stakpak/agent/releases/download/v0.3.88/stakpak-linux-x86_64.tar.gz",
        sha256: digest("1e923d6b632e6bda743b3f48c40914f657853478647c26d0a47729a7728490c6"),
        executable_sha256: digest(
            "5329d4d44afbc9df57d4c99fd9f066750bce81c73d0e459171e6610640321663",
        ),
        member: "stakpak",
    },
    Archive {
        version: "0.3.87",
        url: "https://github.com/stakpak/agent/releases/download/v0.3.87/stakpak-linux-x86_64.tar.gz",
        sha256: digest("735fbaeb5d325c12d13fa1e3f5c1fd82b9bd0fd051b5d815f1739058b65d2d85"),
        executable_sha256: digest(
            "3398378ff3649b61976ed40ae313e0fab5150f496c024014e8f8af3a940c2d88",
        ),
        member: "stakpak",
    },
];

const POOLSIDE_LINUX_ARM64: &[Archive] = &[
    Archive {
        version: "1.0.16",
        url: "https://github.com/poolsideai/pool/releases/download/v1.0.16/pool-linux-arm64.tar.gz",
        sha256: digest("466343b66b03ee4e66476fcc69be1eb5bf8e9155a4ab73e0e72a232d1f8d2a12"),
        executable_sha256: digest(
            "0c06c4f5a20f092193b9968172dc6c19fd90c1b2e22f53adebaeb97d6ac550d2",
        ),
        member: "pool-linux-arm64",
    },
    Archive {
        version: "1.0.15",
        url: "https://github.com/poolsideai/pool/releases/download/v1.0.15/pool-linux-arm64.tar.gz",
        sha256: digest("df3ffd537d46943ae61513b7981df07bc5df79217fc5390b956d06bc81ac8198"),
        executable_sha256: digest(
            "5cff31e1b88a9019d9f25a4b0df78f5688b5b866797d4227702950848137b947",
        ),
        member: "pool-linux-arm64",
    },
];

const POOLSIDE_LINUX_X64: &[Archive] = &[
    Archive {
        version: "1.0.16",
        url: "https://github.com/poolsideai/pool/releases/download/v1.0.16/pool-linux-amd64.tar.gz",
        sha256: digest("e86aa8c9feef003540673ab494e91bfadc273218d531c43d662cafb69e464146"),
        executable_sha256: digest(
            "db70340b41c8bd76dbe2b5926a6e46cda804789b9774b3d4cfba3591f0de02f2",
        ),
        member: "pool-linux-amd64",
    },
    Archive {
        version: "1.0.15",
        url: "https://github.com/poolsideai/pool/releases/download/v1.0.15/pool-linux-amd64.tar.gz",
        sha256: digest("d7d7194bfe0e1e62fc3daa1b6ede8f2d4371691c663bed980eea4f5a7a659e08"),
        executable_sha256: digest(
            "03596fd6cc8437c6564c5283b905b7f209d6e5647fd358948dd57e03933c3731",
        ),
        member: "pool-linux-amd64",
    },
];

const JUNIE: &[Archive] = &[
    Archive {
        version: "26.12.1",
        url: "https://github.com/JetBrains/junie/releases/download/4289.3/junie-release-4289.3-macos-aarch64.zip",
        sha256: digest("63d1a5728d2e11b85a76911f8eb746dacaabbc516c3f2f5a1d4e02aeaa434806"),
        executable_sha256: digest(
            "ac85dd7d1d5653683fd4b20fcff6efa0f316756b28c202265bae6de94ac78ca0",
        ),
        member: "Applications/junie.app/Contents/MacOS/junie",
    },
    Archive {
        version: "26.11.4",
        url: "https://github.com/JetBrains/junie/releases/download/4231.3/junie-release-4231.3-macos-aarch64.zip",
        sha256: digest("19018a64352ece5647e7c44a96f6c9560e4da26a381dcf9bfe254bbe8113ce8b"),
        executable_sha256: digest(
            "71087e4cf96fdb61798079d5cb9e7fc8ec0257c2c9ceb1bc38589a9c5c0c3d6c",
        ),
        member: "Applications/junie.app/Contents/MacOS/junie",
    },
];

const JUNIE_X64: &[Archive] = &[
    Archive {
        version: "26.12.1",
        url: "https://github.com/JetBrains/junie/releases/download/4289.3/junie-release-4289.3-macos-amd64.zip",
        sha256: digest("599f48c72fb7fc6571666e7a924ef1818c3579fe8f3ad7ac270553d283568888"),
        executable_sha256: digest(
            "03574459faf01fd89b03911da6fdc1861f6452e06fd7b419c1220e1c03d9cb04",
        ),
        member: "Applications/junie.app/Contents/MacOS/junie",
    },
    Archive {
        version: "26.11.4",
        url: "https://github.com/JetBrains/junie/releases/download/4231.3/junie-release-4231.3-macos-amd64.zip",
        sha256: digest("e0a520a4d5f855deeac1ead69b7ce89a2a83f5149cccc94e5b6ce8876bf90d61"),
        executable_sha256: digest(
            "2717b88028ee7be219f6b118fb621647614df33842af3b65b2da94b538b2aff7",
        ),
        member: "Applications/junie.app/Contents/MacOS/junie",
    },
];

// The jpackage launcher defaults to the OS user's home independently of HOME.
// Keep version probes private while passing ordinary CLI arguments through.
const JUNIE_LAUNCHER: &[u8] = br#"#!/bin/sh
set -eu
entry=$(/usr/bin/readlink -f "$0")
native="${entry%/*}/payload/Applications/junie.app/Contents/MacOS/junie"
if [ "$#" -eq 1 ] && [ "$1" = --version ]; then
    probe=$(/usr/bin/mktemp -d "${TMPDIR:-/tmp}/shiju-junie-version.XXXXXXXX")
    trap '/bin/rm -rf "$probe"' EXIT
    JUNIE_HOME="$probe" JUNIE_DATA="$probe" JUNIE_SKIP_UPDATE_CHECK=true "$native" "$@"
else
    exec "$native" "$@"
fi
"#;

const fn digest(hex: &str) -> [u8; 32] {
    const fn nibble(byte: u8) -> u8 {
        match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => panic!("invalid SHA-256 digest"),
        }
    }

    let hex = hex.as_bytes();
    let mut digest = [0; 32];
    assert!(hex.len() == digest.len() * 2);
    let mut index = 0;
    while index < digest.len() {
        digest[index] = (nibble(hex[2 * index]) << 4) | nibble(hex[2 * index + 1]);
        index += 1;
    }
    digest
}
