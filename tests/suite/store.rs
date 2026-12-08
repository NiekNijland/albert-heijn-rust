//! The file token store.

use std::path::PathBuf;

use albert_heijn::auth::{FileTokenStore, Profile, TokenStore};
use albert_heijn::{Reason, TokenSet};

use super::common::assert_reason;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ah-store-test-{}-{name}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();

    dir
}

fn profile(name: &str) -> Profile {
    Profile::new(name).unwrap()
}

#[tokio::test]
async fn it_round_trips_tokens_and_forgets_them() {
    let dir = temp_dir("roundtrip");
    let store = FileTokenStore::new(&dir, "appie-ios");
    let token = TokenSet::new("access", Some("refresh".to_owned()), 1234, true);

    assert!(store.get(&profile("personal")).await.unwrap().is_none());
    store
        .put(&profile("personal"), token.clone())
        .await
        .unwrap();
    store
        .put(&profile("other"), TokenSet::new("o", None, 1, false))
        .await
        .unwrap();

    assert_eq!(store.get(&profile("personal")).await.unwrap(), Some(token));
    store.forget(&profile("personal")).await.unwrap();
    store.forget(&profile("personal")).await.unwrap();
    assert!(store.get(&profile("personal")).await.unwrap().is_none());
    assert!(store.get(&profile("other")).await.unwrap().is_some());
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test]
async fn it_names_files_after_the_sha256_of_client_id_and_profile() {
    let dir = temp_dir("naming");
    let store = FileTokenStore::new(&dir, "appie-ios");

    let path = store.path(&profile("personal"));

    // printf 'appie-ios:personal' | shasum -a 256
    assert_eq!(
        path.file_name().unwrap().to_str().unwrap(),
        "641d79294652691dd5ba2d66816b5276f1fd7b496e192d73ba507a55a26109dd.json"
    );
    assert_eq!(store.directory(), dir.as_path());
}

#[tokio::test]
async fn it_uses_a_separate_file_per_client_id() {
    let dir = temp_dir("clients");
    let first = FileTokenStore::new(&dir, "appie-ios");
    let second = FileTokenStore::new(&dir, "other-client");

    assert_ne!(first.path(&profile("p")), second.path(&profile("p")));
    assert_ne!(first.path(&profile("p")), first.path(&profile("q")));
}

#[cfg(unix)]
#[tokio::test]
async fn it_creates_private_directories_and_files_without_leftovers() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("modes").join("nested");
    let store = FileTokenStore::new(&dir, "appie-ios");

    store
        .put(&profile("personal"), TokenSet::new("a", None, 1, true))
        .await
        .unwrap();
    store
        .put(&profile("personal"), TokenSet::new("b", None, 2, true))
        .await
        .unwrap();

    let dir_mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
    let file_mode = std::fs::metadata(store.path(&profile("personal")))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700);
    assert_eq!(file_mode, 0o600);
    let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(entries.len(), 1, "no temporary files remain");
    assert_eq!(
        store
            .get(&profile("personal"))
            .await
            .unwrap()
            .unwrap()
            .access_token(),
        "b"
    );
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

#[tokio::test]
async fn it_reports_unreadable_files_as_token_storage_errors_without_contents() {
    let dir = temp_dir("corrupt");
    let store = FileTokenStore::new(&dir, "appie-ios");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        store.path(&profile("personal")),
        "not json with secret-value",
    )
    .unwrap();

    let error = store.get(&profile("personal")).await.unwrap_err();

    assert_reason(&error, Reason::TokenStorage);
    assert!(!error.to_string().contains("secret-value"));
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test]
async fn it_reports_write_failures_as_token_storage_errors() {
    let dir = temp_dir("blocked");
    std::fs::write(&dir, "a file where the directory should be").unwrap();
    let store = FileTokenStore::new(&dir, "appie-ios");

    let error = store
        .put(&profile("personal"), TokenSet::new("a", None, 1, true))
        .await
        .unwrap_err();

    assert_reason(&error, Reason::TokenStorage);
    std::fs::remove_file(&dir).ok();
}
