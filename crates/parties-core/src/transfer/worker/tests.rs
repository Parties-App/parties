//! Of the sources, the partial file and the refusals of transfers.

use super::*;

#[test]
fn the_partial_file_is_the_path_with_part_appended() {
    assert_eq!(
        part_path(Path::new("dir/report.pdf")),
        PathBuf::from("dir/report.pdf.part")
    );
    assert_eq!(part_path(Path::new("noext")), PathBuf::from("noext.part"));
}

#[tokio::test]
async fn bytes_are_hashed_with_their_length() {
    let bytes = Bytes::from_static(b"abc");
    let hashed = hash_source(UploadSource::Bytes(bytes), Arc::default())
        .await
        .unwrap();
    assert_eq!(hashed.size, 3);
    // The first bytes of SHA-512("abc").
    assert_eq!(hashed.sha512[..4], [0xdd, 0xaf, 0x35, 0xa1]);
}

#[tokio::test]
async fn a_file_that_is_not_there_is_an_error_of_the_file() {
    let missing = UploadSource::Path(PathBuf::from("this/file/does/not/exist"));
    assert_eq!(
        hash_source(missing, Arc::default()).await,
        Err(TransferError::Io(std::io::ErrorKind::NotFound))
    );
}

#[tokio::test]
async fn a_source_is_read_in_pieces() {
    let source = UploadSource::Bytes(Bytes::from_static(b"hello world"));
    let mut reader = Source::open(&source).await.unwrap();
    assert_eq!(reader.next(5).await.unwrap(), b"hello");
    assert_eq!(reader.next(100).await.unwrap(), b" world");
    assert!(reader.next(100).await.unwrap().is_empty());
}

#[test]
fn a_status_becomes_the_typed_refusal() {
    let status = v2::Status {
        code: StatusCode::LimitExceeded as i32,
        message: "quota".to_owned(),
        ..v2::Status::default()
    };
    assert_eq!(
        refused(&status, RequestKind::BeginUpload),
        StreamFailure::Failed(TransferError::Refused(RequestError::LimitExceeded {
            message: "quota".to_owned()
        }))
    );
    // A refusal that says OK is not one.
    assert_eq!(
        refused(&v2::Status::default(), RequestKind::BeginUpload),
        StreamFailure::Failed(TransferError::Malformed)
    );
}
