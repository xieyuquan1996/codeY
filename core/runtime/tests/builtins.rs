use std::sync::Arc;

use codey_runtime::builtins::fs_read::FsRead;
use codey_runtime::builtins::fs_write::FsWrite;
use codey_runtime::builtins::text_concat::TextConcat;
use codey_runtime::{Tool, ToolError};
use serde_json::json;
use tempfile::tempdir;

#[tokio::test]
async fn fs_read_reads_allowed_file() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("input.txt");
    std::fs::write(&path, "hello").unwrap();
    let tool = FsRead::new(Arc::new(vec![temp.path().to_path_buf()]));

    let output = tool
        .invoke(&json!({ "path": path.display().to_string() }))
        .await
        .unwrap();

    assert_eq!(output, json!({ "content": "hello", "bytes": 5 }));
}

#[tokio::test]
async fn fs_write_writes_allowed_file() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("output.txt");
    let tool = FsWrite::new(Arc::new(vec![temp.path().to_path_buf()]));

    let output = tool
        .invoke(&json!({ "path": path.display().to_string(), "content": "hello" }))
        .await
        .unwrap();

    assert_eq!(output, json!({ "bytes": 5 }));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "hello");
}

#[cfg(unix)]
#[tokio::test]
async fn fs_write_rejects_symlink_leaf_outside_allowlist() {
    let allowed = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let outside_file = outside.path().join("secret.txt");
    std::fs::write(&outside_file, "secret").unwrap();
    let symlink = allowed.path().join("link.txt");
    std::os::unix::fs::symlink(&outside_file, &symlink).unwrap();
    let tool = FsWrite::new(Arc::new(vec![allowed.path().to_path_buf()]));

    let err = tool
        .invoke(&json!({ "path": symlink.display().to_string(), "content": "overwrite" }))
        .await
        .unwrap_err();

    assert!(matches!(err, ToolError::PathNotAllowed(_)));
}

#[tokio::test]
async fn fs_read_rejects_path_outside_allowlist() {
    let allowed = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let path = outside.path().join("input.txt");
    std::fs::write(&path, "secret").unwrap();
    let tool = FsRead::new(Arc::new(vec![allowed.path().to_path_buf()]));

    let err = tool
        .invoke(&json!({ "path": path.display().to_string() }))
        .await
        .unwrap_err();

    assert!(matches!(err, ToolError::PathNotAllowed(_)));
}

#[tokio::test]
async fn text_concat_concatenates_two_strings() {
    let tool = TextConcat::new();

    let output = tool
        .invoke(&json!({ "first": "hello", "second": " world" }))
        .await
        .unwrap();

    assert_eq!(output, json!({ "text": "hello world" }));
}
