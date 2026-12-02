//! Where the data root is, and when it is in a synced folder (docs/07 §8.1).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use retirecraft_store::root::{FOLDER_NAME, SyncService, resolve, sync_service_with};

#[test]
fn an_explicit_folder_beats_the_environment_which_beats_the_default() {
    let docs = Some(PathBuf::from("docs"));
    let cli = resolve(Some(Path::new("cli")), Some(OsString::from("env")), docs.clone());
    let env = resolve(None, Some(OsString::from("env")), docs.clone());
    let default = resolve(None, None, docs);
    assert_eq!(cli.ok(), Some(PathBuf::from("cli")));
    assert_eq!(env.ok(), Some(PathBuf::from("env")));
    assert_eq!(default.ok(), Some(PathBuf::from("docs").join(FOLDER_NAME)));
}

#[test]
fn an_empty_override_is_no_override_and_no_documents_folder_is_an_error() {
    let resolved = resolve(Some(Path::new("")), Some(OsString::new()), Some(PathBuf::from("docs")));
    assert_eq!(resolved.ok(), Some(PathBuf::from("docs").join(FOLDER_NAME)));
    assert!(resolve(None, None, None).is_err());
}

#[test]
fn folders_of_the_sync_services_are_recognised_and_others_are_not() {
    let in_one_drive = Path::new("C:/Users/a/OneDrive - Acme/Documents/RetireCraft");
    let in_icloud = Path::new("/Users/a/Library/Mobile Documents/com~apple~CloudDocs/RetireCraft");
    let in_dropbox = Path::new("/home/a/Dropbox/RetireCraft");
    let local = Path::new("C:/Users/a/Documents/RetireCraft");
    assert_eq!(sync_service_with(in_one_drive, &[]), Some(SyncService::OneDrive));
    assert_eq!(sync_service_with(in_icloud, &[]), Some(SyncService::ICloudDrive));
    assert_eq!(sync_service_with(in_dropbox, &[]), Some(SyncService::Dropbox));
    assert_eq!(sync_service_with(local, &[]), None);
}

#[test]
fn a_redirected_documents_folder_is_found_by_the_root_the_service_publishes() {
    let roots = [(SyncService::OneDrive, PathBuf::from("D:/Sync/Work"))];
    let redirected = Path::new("D:/Sync/Work/Documents/RetireCraft");
    assert_eq!(sync_service_with(redirected, &roots), Some(SyncService::OneDrive));
    assert_eq!(sync_service_with(Path::new("D:/Elsewhere/RetireCraft"), &roots), None);
}
