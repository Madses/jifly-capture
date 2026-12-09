//! Recording one area of one screen to an MP4 (H.264), with Windows Graphics Capture.
//!
//! Windows only sends a frame when something on screen changed, so every frame is stamped with
//! the time since recording started, and the last one is repeated when recording stops: the video
//! is as long as the recording, even if the screen stood still at the end.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::encoder::{
    AudioSettingsBuilder, ContainerSettingsBuilder, VideoEncoder, VideoSettingsBuilder,
    VideoSettingsSubType,
};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Frames per second at most (GIFs rarely play faster).
const FPS: u32 = 30;
/// Enough for sharp screen content at the sizes the editor uses.
const BITRATE: u32 = 6_000_000;
/// Longest recording; the record bar stops at 20 s, this is the safety net.
pub const MAX_RECORDING: Duration = Duration::from_secs(21);

/// Pixels no brighter than this (of 255) are black. Dark themes are brighter than this; video that
/// Windows keeps out of recordings (protected films, some YouTube videos) is exactly 0.
const BLACK: u8 = 4;
/// Where the last black recording is kept, to see what went wrong.
pub const BLACK_COPY: &str = "jifly-capture-black.mp4";

/// Whether these BGRA pixels show anything besides the mouse pointer: at least 1 in 25 pixels
/// isn't black. Every 7th pixel is enough to tell.
fn shows_something(pixels: &[u8]) -> bool {
    let (mut seen, mut lit) = (0usize, 0usize);
    for p in pixels.chunks_exact(4).step_by(7) {
        seen += 1;
        if p[0] > BLACK || p[1] > BLACK || p[2] > BLACK {
            lit += 1;
        }
    }
    lit * 25 > seen
}

/// An area of a screen, in that screen's pixels.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    /// The part of the area that is on a screen of this size, with even sides (H.264 needs them).
    pub fn fit(self, screen_width: u32, screen_height: u32) -> Option<Area> {
        let x = self.x.min(screen_width);
        let y = self.y.min(screen_height);
        let width = self.width.min(screen_width - x) & !1;
        let height = self.height.min(screen_height - y) & !1;
        (width >= 2 && height >= 2).then_some(Area {
            x,
            y,
            width,
            height,
        })
    }
}

struct Flags {
    area: Area,
    path: PathBuf,
}

struct Recorder {
    encoder: Option<VideoEncoder>,
    area: Area,
    started: Option<Instant>,
    last_sent: Option<Duration>,
    last_frame: Vec<u8>,
    scratch: Vec<u8>,
    /// A frame so far showed something; if none did, the recording came out black.
    seen: bool,
}

/// Windows wants the rows bottom to top.
fn flip_rows(pixels: &[u8], width: u32, out: &mut Vec<u8>) {
    let row = width as usize * 4;
    out.clear();
    out.reserve(pixels.len());
    for line in pixels.chunks_exact(row).rev() {
        out.extend_from_slice(line);
    }
}

/// 100-nanosecond units, as the encoder counts time.
fn ticks(d: Duration) -> i64 {
    (d.as_nanos() / 100) as i64
}

impl Recorder {
    fn finish(&mut self) -> Result<(), BoxError> {
        let Some(mut encoder) = self.encoder.take() else {
            return Ok(());
        };
        if let (Some(started), false) = (self.started, self.last_frame.is_empty()) {
            let now = started.elapsed().min(MAX_RECORDING);
            if self.last_sent.is_some_and(|t| now > t) {
                encoder.send_frame_buffer(&self.last_frame, ticks(now))?;
            }
        }
        encoder.finish()?;
        Ok(())
    }
}

impl GraphicsCaptureApiHandler for Recorder {
    type Flags = Flags;
    type Error = BoxError;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        let Flags { area, path } = ctx.flags;
        let encoder = VideoEncoder::new(
            VideoSettingsBuilder::new(area.width, area.height)
                .sub_type(VideoSettingsSubType::H264)
                .bitrate(BITRATE)
                .frame_rate(FPS),
            AudioSettingsBuilder::default().disabled(true),
            ContainerSettingsBuilder::default(),
            path,
        )?;
        Ok(Self {
            encoder: Some(encoder),
            area,
            started: None,
            last_sent: None,
            last_frame: Vec::new(),
            scratch: Vec::new(),
            seen: false,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        if self.encoder.is_none() {
            return Ok(());
        }
        if self.started.is_none() {
            eprintln!("[capture] first frame {}x{}", frame.width(), frame.height());
        }
        let started = *self.started.get_or_insert_with(Instant::now);
        let at = started.elapsed();
        if at > MAX_RECORDING {
            self.finish()?;
            control.stop();
            return Ok(());
        }
        let Some(area) = self.area.fit(frame.width(), frame.height()) else {
            return Err("The chosen area is not on this screen.".into());
        };
        let buffer =
            frame.buffer_crop(area.x, area.y, area.x + area.width, area.y + area.height)?;
        let pixels = buffer.as_nopadding_buffer(&mut self.scratch);
        if !self.seen && shows_something(pixels) {
            self.seen = true;
        }
        flip_rows(pixels, area.width, &mut self.last_frame);
        if let Some(encoder) = self.encoder.as_mut() {
            encoder.send_frame_buffer(&self.last_frame, ticks(at))?;
        }
        self.last_sent = Some(at);
        Ok(())
    }
}

/// A recording in progress.
pub struct Recording {
    control: CaptureControl<Recorder, BoxError>,
    recorder: Arc<parking_lot::Mutex<Recorder>>,
    pub path: PathBuf,
}

/// The screen with this device name (`\\.\DISPLAY1`), else the main one.
fn monitor_named(name: Option<&str>) -> Result<Monitor, BoxError> {
    if let Some(name) = name {
        for monitor in Monitor::enumerate()? {
            if monitor.device_name().is_ok_and(|n| n == name) {
                return Ok(monitor);
            }
        }
    }
    Ok(Monitor::primary()?)
}

pub fn start(name: Option<&str>, area: Area, path: &Path) -> Result<Recording, BoxError> {
    let monitor = monitor_named(name)?;
    let area = area
        .fit(monitor.width()?, monitor.height()?)
        .ok_or("The chosen area is not on this screen.")?;
    eprintln!(
        "[capture] monitor {:?} {}x{}, recording {:?}",
        monitor.device_name().ok(),
        monitor.width()?,
        monitor.height()?,
        area
    );
    // Windows 11 can leave out the yellow border and slow down updates; Windows 10 can't, so
    // fall back to its defaults there.
    let make = |strict: bool| -> Result<_, BoxError> {
        Ok(Settings::new(
            monitor_named(name)?,
            CursorCaptureSettings::WithCursor,
            if strict {
                DrawBorderSettings::WithoutBorder
            } else {
                DrawBorderSettings::Default
            },
            SecondaryWindowSettings::Default,
            if strict {
                MinimumUpdateIntervalSettings::Custom(Duration::from_millis(1000 / FPS as u64))
            } else {
                MinimumUpdateIntervalSettings::Default
            },
            DirtyRegionSettings::Default,
            ColorFormat::Bgra8,
            Flags {
                area,
                path: path.to_path_buf(),
            },
        ))
    };
    let control = match Recorder::start_free_threaded(make(true)?) {
        Ok(control) => control,
        Err(_) => Recorder::start_free_threaded(make(false)?)?,
    };
    let recorder = control.callback();
    Ok(Recording {
        control,
        recorder,
        path: path.to_path_buf(),
    })
}

impl Recording {
    /// Stops recording and writes the file.
    pub fn stop(self) -> Result<PathBuf, BoxError> {
        if !self.control.is_finished() {
            self.control.stop()?;
        } else {
            self.control.wait()?;
        }
        let mut recorder = self.recorder.lock();
        if recorder.last_sent.is_none() {
            return Err("Nothing was recorded. Please try again.".into());
        }
        recorder.finish()?;
        if !recorder.seen {
            eprintln!("[capture] the recording came out black");
            // Kept (the last one only) to see what happened; the upload never gets it.
            let copy = std::env::temp_dir().join(BLACK_COPY);
            let _ = std::fs::rename(&self.path, &copy);
            return Err("Came out black. Some videos can't be recorded.".into());
        }
        Ok(self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_keeps_the_area_on_screen_with_even_sides() {
        let area = Area {
            x: 100,
            y: 50,
            width: 301,
            height: 201,
        };
        assert_eq!(
            area.fit(1920, 1080),
            Some(Area {
                x: 100,
                y: 50,
                width: 300,
                height: 200
            })
        );
        let over = Area {
            x: 1800,
            y: 1000,
            width: 500,
            height: 500,
        };
        assert_eq!(
            over.fit(1920, 1080),
            Some(Area {
                x: 1800,
                y: 1000,
                width: 120,
                height: 80
            })
        );
        assert_eq!(
            Area {
                x: 1919,
                y: 0,
                width: 50,
                height: 50
            }
            .fit(1920, 1080),
            None
        );
    }

    #[test]
    fn rows_are_flipped() {
        let pixels = [1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3];
        let mut out = Vec::new();
        flip_rows(&pixels, 1, &mut out);
        assert_eq!(out, [3, 3, 3, 3, 2, 2, 2, 2, 1, 1, 1, 1]);
    }

    #[test]
    fn black_is_told_apart_from_a_dark_screen() {
        let pixel = |v: u8| [v, v, v, 255];
        assert!(!shows_something(&pixel(0).repeat(700)));
        // Black video with the mouse pointer on it.
        let mut pointer = pixel(0).repeat(700);
        pointer[..4 * 14].copy_from_slice(&pixel(255).repeat(14));
        assert!(!shows_something(&pointer));
        // A dark theme.
        assert!(shows_something(&pixel(12).repeat(700)));
    }

    #[test]
    fn time_is_in_100ns_units() {
        assert_eq!(ticks(Duration::from_millis(1)), 10_000);
    }
}

/// Records a real 2-second clip of the main screen: `cargo test -- --ignored records_a_clip`.
#[cfg(test)]
mod screen_tests {
    use super::*;

    #[test]
    #[ignore = "needs a screen"]
    fn records_a_clip() {
        let path = std::env::temp_dir().join("jifly-capture-test.mp4");
        let area = Area {
            x: 0,
            y: 0,
            width: 401,
            height: 301,
        };
        let recording = start(None, area, &path).expect("start");
        std::thread::sleep(Duration::from_secs(2));
        let path = recording.stop().expect("stop");
        let bytes = std::fs::read(&path).expect("file");
        assert_eq!(&bytes[4..8], b"ftyp");
        assert!(bytes.len() > 1000, "only {} bytes", bytes.len());
        println!("{} bytes at {}", bytes.len(), path.display());
    }
}
