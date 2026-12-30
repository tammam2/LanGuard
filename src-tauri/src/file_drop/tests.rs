use super::compress::should_compress_filename;
use super::helpers::{sanitize_leaf_name, sanitize_rel_path};
use super::protocol::{DropAck, DropHeader, FolderEntryHeader, FolderManifestEntry};
use super::approval::evaluate_auto_accept_policy;
use super::receive_folder::{cleanup_cancelled_folder, record_missing_ancestors};
use std::path::PathBuf;

#[test]
fn sanitize_leaf_name_preserves_unicode_and_guards_windows() {
    assert_eq!(sanitize_leaf_name("ملف_اختبار.pdf", "file.bin"), "ملف_اختبار.pdf");
    assert_eq!(sanitize_leaf_name("../../etc/passwd", "file.bin"), "passwd");
    assert_eq!(sanitize_leaf_name("C:\\Users\\a\\b.txt", "file.bin"), "b.txt");
    assert_eq!(sanitize_leaf_name("CON", "file.bin"), "_CON");
    assert_eq!(sanitize_leaf_name("NUL.txt", "file.bin"), "_NUL.txt");
    assert_eq!(sanitize_leaf_name("com1", "file.bin"), "_com1");
    assert_eq!(sanitize_leaf_name("lpt9.log", "file.bin"), "_lpt9.log");
    assert_eq!(sanitize_leaf_name("report.txt . .", "file.bin"), "report.txt");
    assert_eq!(sanitize_leaf_name("   ..  ", "fallback.bin"), "fallback.bin");
    assert_eq!(sanitize_leaf_name("a<b>c:d|e?f*g", "file.bin"), "a_b_c_d_e_f_g");
    assert_eq!(sanitize_leaf_name("console.log", "file.bin"), "console.log");
}

#[test]
fn sanitize_rel_path_blocks_traversal_and_reserved_parts() {
    let mut expected = PathBuf::new();
    expected.push("dir");
    expected.push("_CON.txt");
    assert_eq!(sanitize_rel_path("../dir/./CON.txt"), expected);

    let mut back = PathBuf::new();
    back.push("sub");
    back.push("ملف.bin");
    assert_eq!(sanitize_rel_path("..\\sub\\ملف.bin"), back);

    assert_eq!(sanitize_rel_path("../../"), PathBuf::from("file.bin"));
}

#[test]
fn protocol_json_round_trip_with_and_without_optional_fields() {
    // Legacy DropHeader without folder_manifest or compression
    let legacy_hdr = r#"{"transfer_id":"t1","filename":"a.txt","size":10,"sender_name":"PC"}"#;
    let parsed: DropHeader = serde_json::from_str(legacy_hdr).unwrap();
    assert_eq!(parsed.kind, "file");
    assert_eq!(parsed.file_count, 1);
    assert!(!parsed.require_ack);
    assert!(parsed.folder_manifest.is_empty());
    assert!(parsed.compression.is_none());

    // Full DropHeader with optional fields
    let full_hdr = DropHeader {
        transfer_id: "t2".to_string(),
        batch_id: Some("b1".to_string()),
        batch_total: Some(3),
        kind: "folder".to_string(),
        filename: "game".to_string(),
        size: 1024,
        file_count: 1,
        sender_name: "PC".to_string(),
        require_ack: true,
        sha256: Some("abc".to_string()),
        is_retry: true,
        folder_manifest: vec![FolderManifestEntry {
            rel_path: "a/b.txt".to_string(),
            size: 1024,
        }],
        compression: Some("deflate".to_string()),
    };
    let json = serde_json::to_string(&full_hdr).unwrap();
    let round: DropHeader = serde_json::from_str(&json).unwrap();
    assert_eq!(round.folder_manifest, full_hdr.folder_manifest);
    assert_eq!(round.compression.as_deref(), Some("deflate"));

    // DropAck legacy + full
    let legacy_ack: DropAck = serde_json::from_str(r#"{"accepted":true}"#).unwrap();
    assert_eq!(legacy_ack.resume_offset, 0);
    assert!(legacy_ack.skip_files.is_empty());
    assert!(legacy_ack.compression.is_none());

    let full_ack = DropAck {
        accepted: true,
        resume_offset: 512,
        skip_files: vec!["a/b.txt".to_string()],
        compression: Some("deflate".to_string()),
    };
    let ack_round: DropAck =
        serde_json::from_str(&serde_json::to_string(&full_ack).unwrap()).unwrap();
    assert_eq!(ack_round.skip_files, vec!["a/b.txt".to_string()]);
    assert_eq!(ack_round.compression.as_deref(), Some("deflate"));

    // FolderEntryHeader legacy + compressed
    let e_legacy: FolderEntryHeader =
        serde_json::from_str(r#"{"rel_path":"x.bin","size":9}"#).unwrap();
    assert!(e_legacy.compressed_size.is_none());
    let e_comp: FolderEntryHeader =
        serde_json::from_str(r#"{"rel_path":"x.txt","size":90,"compressed_size":40}"#).unwrap();
    assert_eq!(e_comp.compressed_size, Some(40));
}

#[test]
fn auto_accept_policy_never_bypasses_always_ask() {
    // Under always_ask, untrusted non-text non-retry MUST prompt (even if require_ack were false).
    assert!(!evaluate_auto_accept_policy(
        "always_ask", false, false, 0, false, false
    ));
    assert!(!evaluate_auto_accept_policy(
        "always_ask", false, true, 0, false, false
    ));
    assert!(evaluate_auto_accept_policy(
        "always_ask", false, true, 128, false, false
    ));
    assert!(evaluate_auto_accept_policy(
        "always_ask", true, false, 0, false, false
    ));
    assert!(evaluate_auto_accept_policy(
        "always_ask", false, false, 0, true, false
    ));
    assert!(evaluate_auto_accept_policy(
        "always_ask", false, false, 0, false, true
    ));
    assert!(evaluate_auto_accept_policy(
        "auto_all", false, false, 0, false, false
    ));
}

#[test]
fn should_compress_skips_precompressed_extensions() {
    assert!(should_compress_filename("notes.txt"));
    assert!(should_compress_filename("save.sav"));
    assert!(should_compress_filename("data.json"));
    assert!(!should_compress_filename("video.MP4"));
    assert!(!should_compress_filename("archive.7z"));
    assert!(!should_compress_filename("app.apk"));
    assert!(!should_compress_filename("photo.jpg"));
    assert!(!should_compress_filename("pakchunk0.pak"));
}

#[test]
fn cancel_cleanup_on_preexisting_folder_preserves_older_files() {
    let root = std::env::temp_dir().join(format!("languard_cancel_test_{}", uuid::Uuid::new_v4()));
    let existing_sub = root.join("old_sub");
    let _ = std::fs::create_dir_all(&existing_sub);
    let old_file = existing_sub.join("keep.txt");
    std::fs::write(&old_file, b"existing user data").unwrap();

    // Simulate receiving new files into the pre-existing folder (overwrite/retry mode)
    let created_fresh_dir = false;
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let new_sub = root.join("new_sub").join("nested");
    record_missing_ancestors(&new_sub, &root, &mut created_dirs);
    std::fs::create_dir_all(&new_sub).unwrap();

    let new_file_1 = existing_sub.join("new_in_old.bin");
    let new_file_2 = new_sub.join("partial.bin");
    std::fs::write(&new_file_1, b"session file 1").unwrap();
    std::fs::write(&new_file_2, b"session file 2").unwrap();
    let written_files = vec![new_file_1.clone(), new_file_2.clone()];

    cleanup_cancelled_folder(&root, created_fresh_dir, &written_files, &created_dirs);

    assert!(root.exists(), "pre-existing root folder must remain");
    assert!(existing_sub.exists(), "pre-existing subfolder must remain");
    assert!(old_file.exists(), "pre-existing user file must remain");
    assert!(!new_file_1.exists(), "newly written file in old dir must be removed");
    assert!(!new_file_2.exists(), "partial file in new dir must be removed");
    assert!(!new_sub.exists(), "newly created empty nested dir must be pruned");
    assert!(!root.join("new_sub").exists(), "newly created empty parent dir must be pruned");

    let _ = std::fs::remove_dir_all(&root);
}
