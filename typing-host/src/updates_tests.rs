use super::*;
use serde_json::{Value, json};

// Synthetic metadata only; these records do not advertise actual packages.
fn release(version: &str, platform: &str, arch: &str, os: &str) -> Value {
    json!({"version":version,"name":"Test fixture","platform":platform,
        "release_date":"2026-12-18",
        "page_url":if platform=="macos" {"https://xdetail.org/typing/#macos"} else {"https://xdetail.org/typing/#download"},
        "packages":[{"architecture":arch,"min_os_version":os,
            "download_url":format!("https://xdetail.org/downloads/typing/{version}/fixture.zip")}]})
}
fn check(records: Vec<Value>, installed: &str) -> Result<Discovery, Message> {
    discover(
        &serde_json::to_vec(&json!({"schema_version":1,"releases":records})).unwrap(),
        installed,
        Platform::Macos,
        Architecture::Arm64,
        OsVersion([26, 4, 0]),
    )
}
#[test]
fn numeric_beta_ordering_and_rejected_formats() {
    let ordered = [
        "1.6.0-beta",
        "1.6.0",
        "1.6.1-beta",
        "1.6.1",
        "1.9.0",
        "1.10.0-beta",
        "1.10.0",
    ];
    for pair in ordered.windows(2) {
        assert!(Version::parse(pair[0]).unwrap() < Version::parse(pair[1]).unwrap());
    }
    for invalid in [
        "1.6",
        "v1.6.0",
        "1.6.0-beta.1",
        "1.6.0-beta1",
        "1.6.0+build",
        "1.6.0-alpha",
        "1.6.-1",
        "1.6. 0",
        "1.6.0\n",
        "4294967296.0.0",
    ] {
        assert!(Version::parse(invalid).is_none(), "{invalid}");
    }
    assert!(matches!(
        check(
            vec![release("1.6.1-beta", "macos", "arm64", "26.4")],
            "1.6.0"
        ),
        Ok(Discovery::Newer(_))
    ));
}
#[test]
fn independent_platform_architecture_and_os_before_maximum() {
    let records = vec![
        release("9.0.0", "windows", "arm64", "10"),
        release("8.0.0", "macos", "x64", "26.4"),
        release("7.0.0", "macos", "arm64", "27"),
        release("1.6.1", "macos", "arm64", "26.4"),
        release("1.6.0", "macos", "arm64", "26"),
    ];
    let Ok(Discovery::Newer(selected)) = check(records.clone(), "1.6.0") else {
        panic!()
    };
    assert_eq!(selected.version, "1.6.1");
    let mut reversed = records;
    reversed.reverse();
    assert_eq!(
        check(reversed, "1.6.0").unwrap(),
        Discovery::Newer(selected)
    );
    assert!(matches!(
        check(vec![release("1.6.0", "macos", "arm64", "26.4.0")], "1.6.0"),
        Ok(Discovery::Current(_))
    ));
    assert!(matches!(
        check(
            vec![release("1.6.0-beta", "macos", "arm64", "26.4")],
            "1.6.0"
        ),
        Ok(Discovery::Ahead(_))
    ));
    assert_eq!(
        check(vec![], "1.6.0").unwrap(),
        Discovery::NoApplicableRelease
    );
    for record in [
        release("2.0.0", "windows", "arm64", "10"),
        release("2.0.0", "macos", "x64", "26"),
        release("2.0.0", "macos", "arm64", "27"),
    ] {
        assert_eq!(
            check(vec![record], "1.6.0").unwrap(),
            Discovery::NoApplicableRelease
        );
    }
}
#[test]
fn malformed_metadata_never_becomes_current() {
    let good = release("1.6.0", "macos", "arm64", "26.4");
    assert!(check(vec![good.clone(), good.clone()], "1.6.0").is_err());
    for field in [
        "version",
        "name",
        "platform",
        "release_date",
        "page_url",
        "packages",
    ] {
        let mut bad = good.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(check(vec![bad], "1.6.0").is_err(), "{field}");
    }
    for (field, value) in [
        ("version", json!("1.6.0-beta.1")),
        ("name", json!("line\nbreak")),
        ("name", json!("x".repeat(257))),
        ("release_date", json!("2026-02-30")),
        ("packages", json!([])),
        ("platform", json!("linux")),
    ] {
        let mut bad = good.clone();
        bad[field] = value;
        assert!(check(vec![bad], "1.6.0").is_err());
    }
    for field in ["architecture", "min_os_version", "download_url"] {
        let mut bad = good.clone();
        bad["packages"][0].as_object_mut().unwrap().remove(field);
        assert!(check(vec![bad], "1.6.0").is_err());
    }
    let mut bad = good.clone();
    bad["packages"]
        .as_array_mut()
        .unwrap()
        .push(good["packages"][0].clone());
    assert!(check(vec![bad], "1.6.0").is_err());
    let mut extra = good;
    extra["future_optional_field"] = json!(true);
    extra["name"] = json!("Not a version 99.0.0");
    assert!(matches!(
        check(vec![extra], "1.6.0"),
        Ok(Discovery::Current(_))
    ));
}
#[test]
fn unsafe_destinations_and_wrong_release_downloads_are_rejected() {
    for url in [
        "http://xdetail.org/typing/#macos",
        "https://xdetail.org.evil/typing/#macos",
        "https://xdetail.org@evil/typing/#macos",
        "https://xdetail.org/typing/../evil",
        "https://xdetail.org/typing/%2e%2e/evil",
        "https://xdetail.org/typing/#download",
        "https://xdetail.org/typing/#macos\n",
        "https://xdetail.org/typing/\\evil",
        "file:///typing/#macos",
        "javascript:alert(1)",
    ] {
        let mut bad = release("1.6.1", "macos", "arm64", "26.4");
        bad["page_url"] = json!(url);
        assert!(check(vec![bad], "1.6.0").is_err(), "{url}");
    }
    let mut bad = release("1.6.1", "macos", "arm64", "26.4");
    bad["packages"][0]["download_url"] =
        json!("https://xdetail.org/downloads/typing/1.6.0/fixture.zip");
    assert!(check(vec![bad], "1.6.0").is_err());
}
#[test]
fn schema_and_exact_response_boundary() {
    let check_bytes = |bytes: &[u8]| {
        discover(
            bytes,
            "1.6.0",
            Platform::Macos,
            Architecture::Arm64,
            OsVersion([26, 4, 0]),
        )
    };
    let mut padded = br#"{"schema_version":1,"releases":[]}"#.to_vec();
    padded.resize(RESPONSE_LIMIT, b' ');
    assert_eq!(
        check_bytes(&padded).unwrap(),
        Discovery::NoApplicableRelease
    );
    padded.push(b' ');
    assert!(check_bytes(&padded).is_err());
    for invalid in [
        br#"{"schema_version":2,"releases":[]}"#.as_slice(),
        br#"{"schema_version":1,"schema_version":1,"releases":[]}"#,
        b"not JSON",
        b"\xff",
    ] {
        assert!(check_bytes(invalid).is_err());
    }
}

#[test]
fn windows_x86_and_x64_choose_their_compatible_release_independently() {
    let bytes = serde_json::to_vec(&json!({"schema_version":1,"releases":[
        release("9.0.0","macos","arm64","26.4"),
        release("8.0.0","windows","arm64","10"),
        release("7.0.0","windows","x64","99"),
        release("1.6.1-beta","windows","x64","10"),
        release("1.5.2","windows","x86","6.1.7601")
    ]}))
    .unwrap();
    let x64 = discover(
        &bytes,
        "1.6.0",
        Platform::Windows,
        Architecture::X64,
        OsVersion([10, 0, 22631]),
    )
    .unwrap();
    assert!(matches!(x64,Discovery::Newer(release) if release.version=="1.6.1-beta"));
    let x86 = discover(
        &bytes,
        "1.6.0",
        Platform::Windows,
        Architecture::X86,
        OsVersion([6, 1, 7601]),
    )
    .unwrap();
    assert!(matches!(x86,Discovery::Ahead(version) if version=="1.5.2"));
}
