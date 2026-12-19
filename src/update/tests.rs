use super::*;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::json;
use std::io::Cursor;

fn encoded(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn fixture(data: &[u8]) -> (String, Vec<u8>) {
    // Deterministic test key. Never trusted by the application.
    let key = SigningKey::from_bytes(&[69; 32]);
    let size = data.len();
    let sha256 = format!("{:x}", Sha256::digest(data));
    let msg = format!("GitLuneo/windows-x64/1\nv2.10.1\n{size}\n{sha256}\n");
    let sig = key.sign(msg.as_bytes());
    (encoded(&key.verifying_key().to_bytes()), serde_json::to_vec(
        &json!({"tag":"v2.10.1","size":size,"sha256":sha256,"signature":encoded(&sig.to_bytes())})).unwrap())
}

#[test]
fn semver_no_rollback_or_unstable_channel() {
    assert!(newer("v1.10.0", "1.9.9").unwrap());
    assert!(!newer("v1.1.1", "1.1.1").unwrap());
    assert!(!newer("v1.1.0", "1.1.1").unwrap());
    for name in [
        "v2.0.0-rc.1",
        "v2.0.0+build",
        "v2.0",
        "v02.0.0",
        "v2.0.0/../",
        "V2.0.0",
        "v2.0.0\r\n",
    ] {
        assert!(newer(name, "1.0.0").is_err());
    }
}

#[test]
fn public_key_and_payload_are_bound_to_the_tag_and_size() {
    let (key, doc) = fixture(b"zip");
    let offer = Offer::verify(doc.clone(), "2.9.0", &key).unwrap();
    assert!(Offer::verify(doc.clone(), "2.9.0", PUBLIC_KEY).is_err());
    assert!(Offer::verify(doc.clone(), "2.10.1", &key).is_err());
    let mut m: serde_json::Value = serde_json::from_slice(&doc).unwrap();
    m["tag"] = json!("v3.0.0");
    assert!(Offer::verify(m.to_string().into_bytes(), "2.9.0", &key).is_err());
    m["tag"] = json!("v2.10.1");
    m["size"] = json!(4);
    assert!(Offer::verify(m.to_string().into_bytes(), "2.9.0", &key).is_err());
    assert!(offer.validate(b"zip").is_ok());
    assert!(offer.validate(b"zap").is_err());
    assert!(hex::<1>("å").is_err());
    assert!(hex::<32>(PUBLIC_KEY.trim()).is_ok());
    assert!(Offer::verify(vec![0; MAX_MANIFEST + 1], "1.0.0", &key).is_err());
}

#[test]
fn download_reports_progress_and_rejects_truncation_overrun_cancel_or_corruption() {
    let data = vec![42u8; 123456];
    let (key, doc) = fixture(&data);
    let offer = Offer::verify(doc, "1.0.0", &key).unwrap();
    let mut n = 0;
    assert_eq!(
        receive(Cursor::new(&data), &offer, |count| {
            n = count;
            true
        })
        .unwrap(),
        data
    );
    assert_eq!(n, data.len());
    assert!(receive(Cursor::new(&data), &offer, |_| false).is_err());
    assert!(receive(Cursor::new(&data[1..]), &offer, |_| true).is_err());
    assert!(receive(Cursor::new(vec![42; data.len() + 1]), &offer, |_| true).is_err());
    assert!(receive(Cursor::new(vec![43; data.len()]), &offer, |_| true).is_err());
}

#[test]
fn skips_hidden_versions_and_refuses_incomplete_or_ambiguous_assets() {
    let (key, doc) = fixture(b"abc");
    let make = |name: &str, size| Asset {
        name: name.into(),
        state: "uploaded".into(),
        size,
    };
    let mut r = Release {
        tag_name: "v2.10.1".into(),
        draft: true,
        prerelease: false,
        assets: vec![],
    };
    let skip = |r: &Release| {
        r.discover("2.0.0", &key, |_, _| panic!("unnecessary manifest request"))
            .unwrap()
            .is_none()
    };
    assert!(skip(&r));
    r.draft = false;
    r.prerelease = true;
    assert!(skip(&r));
    r.prerelease = false;
    let get = |_: &str, _| Ok(doc.clone());
    assert!(r.discover("2.0.0", &key, get).is_err());
    r.assets = vec![make(ZIP, 3), make(MANIFEST, doc.len())];
    assert!(r.discover("2.0.0", &key, get).unwrap().is_some());
    assert!(r.discover("2.0.0", PUBLIC_KEY, get).is_err());
    r.tag_name = "v2.10.2".into();
    assert!(r.discover("2.0.0", &key, get).is_err());
    r.tag_name = "v2.10.1".into();
    r.assets.push(make(ZIP, 3));
    assert!(r.discover("2.0.0", &key, get).is_err());
    r.assets.pop();
    for size in [0, 2, MAX_ZIP + 1] {
        r.assets[0].size = size;
        assert!(r.discover("2.0.0", &key, get).is_err());
    }
}

#[test]
fn redirects_only_to_github_release_hosts() {
    assert!(trusted(
        &Url::parse("https://release-assets.githubusercontent.com/download").unwrap()
    ));
    for url in [
        "http://github.com/x",
        "https://github.com.example.org",
        "https://github.com:9090",
        "https://user@github.com",
        "https://user.github.io",
    ] {
        assert!(!trusted(&Url::parse(url).unwrap()));
    }
}
