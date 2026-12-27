//! The Parties client for Android (`docs/architecture/20-android-client.md`).
//!
//! The library an activity loads. The activity is a few lines of Java in
//! `host/`; from `android_main` on everything is here and in `parties-phone`,
//! which has what is no matter of Android: the client put together, and what
//! follows it for the phone.
//!
//! | Module | What it holds |
//! |---|---|
//! | `activity` | `android_main`, the start and the end, on Android alone |
//! | `call_audio` | The bridge to `CallAudio.java`: the devices, the mode and the interruptions of a call, the permission for the microphone; on Android alone |
//! | [`call_devices`] | The devices of a call as Java tells them |
//! | `call_notification` | The bridge to the notification of a call and its service, `CallService.java`; on Android alone |
//! | [`call_state`] | What interrupts a call, as Java tells it |
//! | [`camera_list`] | The cameras of the phone as Java tells them, and what one is opened with |
//! | [`camera_picture`] | From the memory of a camera to an upright picture |
//! | [`copies`] | The copies of the files the user chose |
//! | `drawn_buffers` | The pictures of the decoders of the phone in the window, without a copy; on Android alone |
//! | [`files`] | What the window asks of the files of the phone |
//! | `java` | The way to the library's own Java, on Android alone |
//! | [`java_numbers`] | The numbers the library and its own Java agree on |
//! | [`keys`] | Ctrl and a letter of a connected keyboard, on their way into the window |
//! | `l10n` | What is said of files |
//! | [`logging`] | What goes to the log of the system |
//! | `phone_cameras` | The bridge to `Camera.java`: the cameras of the phone as something to share; on Android alone |
//! | `phone_clipboard` | The bridge to `Clipboard.java`; on Android alone |
//! | `phone_files` | The bridge to `Files.java`; on Android alone |
//! | `phone_licences` | The licences of others in the assets of the package; on Android alone |
//! | `phone_photos` | The bridge to `Photo.java`: the camera application; on Android alone |
//! | `phone_notices` | The bridge to `Notices.java`; on Android alone |
//! | `phone_settings` | The way to the page of the application in the settings of the phone; on Android alone |
//! | `phone_screen` | The bridge to the window of the activity: the bars of the system, the light of the screen, its darkness at the ear, and who may take its picture; on Android alone |
//! | `phone_zone` | The bridge to `Zone.java`; on Android alone |
//! | [`phone_video`] | What the engine decodes a watched stream and encodes the camera with |
//! | [`photos`] | A photo of themselves that the user takes with the camera application |
//! | `video_codecs` | The bridge to `VideoCodecs.java`; on Android alone |
//! | [`video_lists`] | The video codecs of the phone as Java tells them |
//!
//! The screen as a source is not connected yet.

#[cfg(target_os = "android")]
mod activity;
#[cfg(target_os = "android")]
mod call_audio;
pub mod call_devices;
#[cfg(target_os = "android")]
mod call_notification;
pub mod call_state;
pub mod camera_list;
pub mod camera_picture;
pub mod copies;
#[cfg(target_os = "android")]
mod drawn_buffers;
pub mod files;
#[cfg(target_os = "android")]
mod java;
pub mod java_numbers;
pub mod keys;
mod l10n;
pub mod logging;
#[cfg(target_os = "android")]
mod phone_cameras;
#[cfg(target_os = "android")]
mod phone_clipboard;
#[cfg(target_os = "android")]
mod phone_files;
#[cfg(target_os = "android")]
mod phone_licences;
#[cfg(target_os = "android")]
mod phone_notices;
#[cfg(target_os = "android")]
mod phone_photos;
#[cfg(target_os = "android")]
mod phone_screen;
#[cfg(target_os = "android")]
mod phone_settings;
pub mod phone_video;
#[cfg(target_os = "android")]
mod phone_zone;
pub mod photos;
#[cfg(target_os = "android")]
mod video_codecs;
pub mod video_lists;
