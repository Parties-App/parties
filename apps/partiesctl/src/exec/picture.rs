//! The picture of the server.

use core::fmt::Write as _;
use core::time::Duration;

use parties_core::{PictureError, PictureHash, PictureLookup, RequestError};
use parties_proto::bytes::Bytes;
use parties_proto::v2;

use super::Run;
use crate::error::CtlError;
use crate::output::{Output, ServerPicture};

/// How long `settings picture show` waits for the server to send the
/// picture its settings name.
pub const PICTURE_WAIT: Duration = Duration::from_secs(20);

impl Run<'_> {
    /// The picture the settings of the server name, as the server sends
    /// it: asked for, and waited for at most [`PICTURE_WAIT`].
    pub(super) async fn server_picture(&self) -> Result<Option<Box<ServerPicture>>, CtlError> {
        let deadline = tokio::time::Instant::now() + PICTURE_WAIT;
        // Listened to before the first look, so that the picture cannot
        // come in between.
        let mut changes = self.session.reader().changes();
        loop {
            match self.session.server_picture() {
                PictureLookup::None => return Ok(None),
                PictureLookup::Ready(picture) => {
                    return Ok(Some(Box::new(ServerPicture {
                        sha512: hex(PictureHash::of(&picture.bytes).as_bytes()),
                        format: picture_format(&picture.bytes),
                        bytes: picture.bytes,
                    })));
                }
                PictureLookup::Unavailable => {
                    return Err(CtlError::Local(
                        "the server did not send the picture its settings name".to_owned(),
                    ));
                }
                PictureLookup::Pending => {}
            }
            match tokio::time::timeout_at(deadline, changes.next()).await {
                Ok(Some(_)) => {}
                Ok(None) => return Err(RequestError::Disconnected.into()),
                Err(_) => return Err(RequestError::TimedOut.into()),
            }
        }
    }

    /// Sends a picture, and says what the server has now.
    pub(super) async fn set_server_picture(&self, bytes: Bytes) -> Result<Output, CtlError> {
        self.session
            .set_server_picture(bytes.clone())
            .await
            .map_err(picture_error)?;
        Ok(Output::Picture(Some(Box::new(ServerPicture {
            sha512: hex(PictureHash::of(&bytes).as_bytes()),
            format: picture_format(&bytes),
            bytes,
        }))))
    }
}

/// A picture the server refused is the server's answer; anything else is
/// a failure on this side (the file was checked before it was sent).
pub(super) fn picture_error(error: PictureError) -> CtlError {
    match error {
        PictureError::Request(error) => CtlError::Request(error),
        other => CtlError::Local(other.to_string()),
    }
}

/// `jpeg` or `png`, as the content of a picture says.
fn picture_format(bytes: &[u8]) -> &'static str {
    match parties_core::pictures::check_own(bytes) {
        Ok(v2::PictureFormat::Jpeg) => "jpeg",
        Ok(v2::PictureFormat::Png) => "png",
        _ => "unknown",
    }
}

/// Lower-case hex digits.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}
