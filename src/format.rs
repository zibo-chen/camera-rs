//! Capture requests, negotiated formats, and frame memory contracts.
use crate::{CameraError, CameraResult, VideoFormat};
use std::time::Duration;

#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// Positive rational frame rate that preserves values such as 30_000/1_001.
pub struct FrameRate {
    numerator: u32,
    denominator: u32,
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for FrameRate {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        struct RawFrameRate {
            numerator: u32,
            denominator: u32,
        }

        let raw = RawFrameRate::deserialize(deserializer)?;
        Self::new(raw.numerator, raw.denominator).map_err(serde::de::Error::custom)
    }
}
impl FrameRate {
    /// Creates and normalizes a positive rational frame rate.
    pub fn new(numerator: u32, denominator: u32) -> CameraResult<Self> {
        if numerator == 0 || denominator == 0 {
            return Err(CameraError::invalid_config(
                "Frame rate must be positive".into(),
            ));
        }
        let mut a = numerator;
        let mut b = denominator;
        while b != 0 {
            let r = a % b;
            a = b;
            b = r;
        }
        Ok(Self {
            numerator: numerator / a,
            denominator: denominator / a,
        })
    }
    /// Returns the normalized frames-per-second numerator.
    pub const fn numerator(self) -> u32 {
        self.numerator
    }
    /// Returns the normalized frames-per-second denominator.
    pub const fn denominator(self) -> u32 {
        self.denominator
    }
    /// Returns the approximate frames per second as a floating-point value.
    pub fn as_f64(self) -> f64 {
        self.numerator as f64 / self.denominator as f64
    }
    /// Returns the nominal duration between consecutive frames.
    pub fn interval(self) -> Duration {
        Duration::from_secs_f64(1.0 / self.as_f64()).max(Duration::from_nanos(1))
    }
}
impl PartialOrd for FrameRate {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for FrameRate {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (u64::from(self.numerator) * u64::from(other.denominator))
            .cmp(&(u64::from(other.numerator) * u64::from(self.denominator)))
    }
}
impl Default for FrameRate {
    fn default() -> Self {
        Self {
            numerator: 30,
            denominator: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Rgb8,
    Native,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionPolicy {
    #[allow(dead_code)]
    Exact,
    Closest,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Possible values for `OverflowPolicy`.
pub enum OverflowPolicy {
    /// The `DropOldest` variant.
    DropOldest,
    /// The `DropNewest` variant.
    DropNewest,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryPolicy {
    Latest,
    Buffered {
        capacity: usize,
        overflow: OverflowPolicy,
    },
}
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Values for `MemoryBudget`.
pub struct MemoryBudget {
    /// The buffers value.
    pub buffers: usize,
    /// Maximum byte budget.
    pub bytes: usize,
}
impl Default for MemoryBudget {
    fn default() -> Self {
        Self {
            buffers: 6,
            bytes: 192 * 1024 * 1024,
        }
    }
}
impl MemoryBudget {
    /// Performs the `validate` operation.
    pub fn validate(self) -> CameraResult<()> {
        if !(2..=256).contains(&self.buffers) || self.bytes == 0 {
            return Err(CameraError::invalid_config(
                "Memory budget requires 2..=256 buffers and nonzero bytes".into(),
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct StreamRequest {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: FrameRate,
    pub(crate) format: Option<VideoFormat>,
    pub(crate) output: OutputFormat,
    pub(crate) selection: SelectionPolicy,
    pub(crate) memory: MemoryBudget,
    pub(crate) startup_timeout: Duration,
    pub(crate) driver_buffers: Option<usize>,
    pub(crate) reconnect: Option<ReconnectPolicy>,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug)]
/// Values for `ReconnectPolicy`.
pub struct ReconnectPolicy {
    /// Maximum recovery attempts, or no limit.
    pub max_attempts: Option<u32>,
    /// Delay between recovery attempts.
    pub delay: Duration,
    /// Maximum interval without a frame before recovery.
    pub stall_timeout: Duration,
}
impl ReconnectPolicy {
    /// Wait for a removable camera to return until the session is explicitly
    /// closed. Each attempt has a first-frame deadline and retries are paced.
    /// Reopening retains the native device identity; it never selects another
    /// camera by enumeration index. USB permission FDs must be reopened by the host.
    pub fn hotplug() -> Self {
        Self {
            max_attempts: None,
            ..Self::default()
        }
    }
}
impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            max_attempts: Some(10),
            delay: Duration::from_secs(1),
            stall_timeout: Duration::from_secs(5),
        }
    }
}
#[derive(Clone, Debug)]
pub struct StreamRequestBuilder(StreamRequest);
impl StreamRequest {
    pub fn builder() -> StreamRequestBuilder {
        StreamRequestBuilder(Self {
            width: 640,
            height: 480,
            fps: FrameRate::default(),
            format: None,
            output: OutputFormat::Native,
            selection: SelectionPolicy::Closest,
            memory: MemoryBudget::default(),
            startup_timeout: Duration::from_secs(3),
            driver_buffers: None,
            reconnect: None,
        })
    }
}
impl StreamRequestBuilder {
    pub fn resolution(mut self, w: u32, h: u32) -> Self {
        self.0.width = w;
        self.0.height = h;
        self
    }
    pub fn frame_rate(mut self, fps: FrameRate) -> Self {
        self.0.fps = fps;
        self
    }
    pub fn capture_format(mut self, format: VideoFormat) -> Self {
        self.0.format = Some(format);
        self
    }
    pub fn output(mut self, v: OutputFormat) -> Self {
        self.0.output = v;
        self
    }
    pub fn selection(mut self, v: SelectionPolicy) -> Self {
        self.0.selection = v;
        self
    }
    pub fn memory_budget(mut self, v: MemoryBudget) -> Self {
        self.0.memory = v;
        self
    }
    pub fn startup_timeout(mut self, v: Duration) -> Self {
        self.0.startup_timeout = v;
        self
    }
    pub fn reconnect(mut self, v: ReconnectPolicy) -> Self {
        self.0.reconnect = Some(v);
        self
    }
    pub fn build(self) -> CameraResult<StreamRequest> {
        let r = self.0;
        r.memory.validate()?;
        let rgb = (r.width as usize)
            .checked_mul(r.height as usize)
            .and_then(|n| n.checked_mul(3));
        if r.width == 0 || r.height == 0 || rgb.is_none() || r.startup_timeout.is_zero() {
            return Err(CameraError::invalid_config(
                "Invalid resolution/startup deadline".into(),
            ));
        }
        if r.output == OutputFormat::Rgb8 && rgb.unwrap() > r.memory.bytes / r.memory.buffers {
            return Err(CameraError::invalid_config(
                "RGB buffers exceed memory budget".into(),
            ));
        }
        if r.driver_buffers.is_some_and(|n| !(2..=32).contains(&n)) {
            return Err(CameraError::invalid_config(
                "Driver buffer count must be 2..=32".into(),
            ));
        }
        if r.reconnect.as_ref().is_some_and(|p| {
            p.delay.is_zero() || p.stall_timeout.is_zero() || p.max_attempts == Some(0)
        }) {
            return Err(CameraError::invalid_config(
                "Invalid reconnect policy".into(),
            ));
        }
        Ok(r)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Possible values for `PixelFormat`.
pub enum PixelFormat {
    /// The `Rgb8` variant.
    Rgb8,
    /// The `Bgr8` variant.
    Bgr8,
    /// The `Bgra8` variant.
    Bgra8,
    /// The `Rgba8` variant.
    Rgba8,
    /// The `Argb8` variant.
    Argb8,
    /// The `Yuyv` variant.
    Yuyv,
    /// The `Uyvy` variant.
    Uyvy,
    /// The `Nv12` variant.
    Nv12,
    /// The `Nv21` variant.
    Nv21,
    /// The `Yuv420p` variant.
    Yuv420p,
    /// The `Gray8` variant.
    Gray8,
    /// The `Mjpeg` variant.
    Mjpeg,
    /// The `H264` variant.
    H264,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
/// Possible values for `ColorMatrix`.
pub enum ColorMatrix {
    #[default]
    /// The `Unknown` variant.
    Unknown,
    /// The `Bt601` variant.
    Bt601,
    /// The `Bt709` variant.
    Bt709,
    /// The `Bt2020` variant.
    Bt2020,
    /// The `Smpte240M` variant.
    Smpte240M,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
/// Possible values for `ColorRange`.
pub enum ColorRange {
    #[default]
    /// The `Unknown` variant.
    Unknown,
    /// The `Full` variant.
    Full,
    /// The `Limited` variant.
    Limited,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
/// Values for `ColorInfo`.
pub struct ColorInfo {
    /// The matrix value.
    pub matrix: ColorMatrix,
    /// The range value.
    pub range: ColorRange,
    /// The primaries value.
    pub primaries: ColorPrimaries,
    /// The transfer value.
    pub transfer: TransferFunction,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
/// Possible values for `ColorPrimaries`.
pub enum ColorPrimaries {
    #[default]
    /// The `Unknown` variant.
    Unknown,
    /// The `Bt709` variant.
    Bt709,
    /// The `Bt601_525` variant.
    Bt601_525,
    /// The `Bt601_625` variant.
    Bt601_625,
    /// The `Bt2020` variant.
    Bt2020,
    /// The `DisplayP3` variant.
    DisplayP3,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
/// Possible values for `TransferFunction`.
pub enum TransferFunction {
    #[default]
    /// The `Unknown` variant.
    Unknown,
    /// The `Linear` variant.
    Linear,
    /// The `Srgb` variant.
    Srgb,
    /// The `Bt709` variant.
    Bt709,
    /// The `Pq` variant.
    Pq,
    /// The `Hlg` variant.
    Hlg,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
/// Possible values for `ClockDomain`.
pub enum ClockDomain {
    #[default]
    /// The `Unknown` variant.
    Unknown,
    /// The `HostMonotonic` variant.
    HostMonotonic,
    /// The `MediaPresentation` variant.
    MediaPresentation,
    /// The `DeviceMonotonic` variant.
    DeviceMonotonic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Values for `SourceTimestamp`.
pub struct SourceTimestamp {
    /// The nanoseconds value.
    pub nanoseconds: i64,
    /// The clock value.
    pub clock: ClockDomain,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
/// Values for `Orientation`.
pub struct Orientation {
    /// The rotation degrees value.
    pub rotation_degrees: u16,
    /// The mirrored value.
    pub mirrored: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Values for `PlaneLayout`.
pub struct PlaneLayout {
    /// Byte offset from the beginning of the frame.
    pub offset: usize,
    /// Length in bytes.
    pub length: usize,
    /// Distance in bytes between adjacent rows.
    pub row_stride: usize,
    /// Distance in bytes between adjacent pixels.
    pub pixel_stride: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(any(target_os = "android", test))]
pub(crate) struct ChromaPlaneSpan {
    pub start: usize,
    pub length: usize,
    pub row_stride: usize,
    pub pixel_stride: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(any(target_os = "android", test))]
pub(crate) struct InterleavedChromaLayout {
    pub start: usize,
    pub length: usize,
    pub row_stride: usize,
    pub format: PixelFormat,
}

/// Recognize the adjacent, overlapping U/V views commonly returned for
/// YUV_420_888. The lower view must contain every byte described by the upper
/// view and the complete visible chroma area; otherwise callers must retain the
/// original three-plane representation.
#[cfg(any(target_os = "android", test))]
pub(crate) fn interleaved_chroma_layout(
    width: usize,
    height: usize,
    u: ChromaPlaneSpan,
    v: ChromaPlaneSpan,
) -> Option<InterleavedChromaLayout> {
    if width == 0
        || height == 0
        || u.pixel_stride != 2
        || v.pixel_stride != 2
        || u.row_stride != v.row_stride
    {
        return None;
    }
    let (base, other, format) = if u.start.checked_add(1) == Some(v.start) {
        (u, v, PixelFormat::Nv12)
    } else if v.start.checked_add(1) == Some(u.start) {
        (v, u, PixelFormat::Nv21)
    } else {
        return None;
    };
    let base_end = base.start.checked_add(base.length)?;
    let other_end = other.start.checked_add(other.length)?;
    let row_bytes = width.div_ceil(2).checked_mul(2)?;
    let required = height
        .div_ceil(2)
        .checked_sub(1)?
        .checked_mul(base.row_stride)?
        .checked_add(row_bytes)?;
    if other_end > base_end || base.row_stride < row_bytes || base.length < required {
        return None;
    }
    Some(InterleavedChromaLayout {
        start: base.start,
        length: base.length,
        row_stride: base.row_stride,
        format,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Values for `FrameLayout`.
pub struct FrameLayout {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Pixel or capture format.
    pub format: PixelFormat,
    /// Plane layouts in storage order.
    pub planes: Vec<PlaneLayout>,
    /// Color-space metadata.
    pub color: ColorInfo,
    /// Display orientation metadata.
    pub orientation: Orientation,
    /// Whether row zero is the bottom image row (e.g. a Windows RGB DIB).
    pub bottom_up: bool,
}
impl FrameLayout {
    #[allow(dead_code)]
    pub(crate) fn rgb(w: u32, h: u32) -> Self {
        Self {
            width: w,
            height: h,
            format: PixelFormat::Rgb8,
            planes: vec![PlaneLayout {
                offset: 0,
                length: (w as usize)
                    .checked_mul(h as usize)
                    .and_then(|n| n.checked_mul(3))
                    .unwrap_or(0),
                row_stride: (w as usize).checked_mul(3).unwrap_or(0),
                pixel_stride: 3,
            }],
            color: ColorInfo::default(),
            orientation: Orientation::default(),
            bottom_up: false,
        }
    }
    /// Build a single packed/encoded plane. Padding remains part of the payload.
    #[allow(dead_code)]
    pub(crate) fn packed(
        w: u32,
        h: u32,
        format: PixelFormat,
        stride: usize,
        length: usize,
    ) -> Self {
        let pixel_stride = match format {
            PixelFormat::Rgb8 | PixelFormat::Bgr8 => 3,
            PixelFormat::Bgra8 | PixelFormat::Rgba8 | PixelFormat::Argb8 => 4,
            PixelFormat::Yuyv | PixelFormat::Uyvy => 2,
            _ => 1,
        };
        Self {
            width: w,
            height: h,
            format,
            planes: vec![PlaneLayout {
                offset: 0,
                length,
                row_stride: stride,
                pixel_stride,
            }],
            color: ColorInfo::default(),
            orientation: Orientation::default(),
            bottom_up: false,
        }
    }
    /// Performs the `validate` operation.
    pub fn validate(&self, length: usize) -> CameraResult<()> {
        let invalid =
            || CameraError::invalid_frame("Invalid frame dimensions, planes, or strides".into());
        if self.width == 0
            || self.height == 0
            || ![0, 90, 180, 270].contains(&self.orientation.rotation_degrees)
        {
            return Err(invalid());
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let mut specs = [(0, 0, 0); 3];
        let spec_count = match self.format {
            PixelFormat::Mjpeg | PixelFormat::H264 => {
                specs[0] = (1, 1, 1);
                1
            }
            PixelFormat::Nv12 | PixelFormat::Nv21 => {
                specs[0] = (w, h, 1);
                specs[1] = (w.div_ceil(2), h.div_ceil(2), 2);
                2
            }
            PixelFormat::Yuv420p => {
                specs[0] = (w, h, 1);
                specs[1] = (w.div_ceil(2), h.div_ceil(2), 1);
                specs[2] = (w.div_ceil(2), h.div_ceil(2), 1);
                3
            }
            PixelFormat::Rgb8 | PixelFormat::Bgr8 => {
                specs[0] = (w, h, 3);
                1
            }
            PixelFormat::Bgra8 | PixelFormat::Rgba8 | PixelFormat::Argb8 => {
                specs[0] = (w, h, 4);
                1
            }
            PixelFormat::Yuyv | PixelFormat::Uyvy => {
                if w % 2 != 0 {
                    return Err(invalid());
                }
                specs[0] = (w, h, 2);
                1
            }
            PixelFormat::Gray8 => {
                specs[0] = (w, h, 1);
                1
            }
        };
        if self.planes.len() != spec_count {
            return Err(invalid());
        }
        for (p, (cols, rows, channels)) in
            self.planes.iter().zip(specs[..spec_count].iter().copied())
        {
            if p.length == 0 || p.offset.checked_add(p.length).is_none_or(|n| n > length) {
                return Err(invalid());
            }
            if matches!(self.format, PixelFormat::Mjpeg | PixelFormat::H264) {
                continue;
            }
            let row = (cols - 1)
                .checked_mul(p.pixel_stride)
                .and_then(|n| n.checked_add(channels))
                .ok_or_else(invalid)?;
            let required = (rows - 1)
                .checked_mul(p.row_stride)
                .and_then(|n| n.checked_add(row))
                .ok_or_else(invalid)?;
            if (matches!(self.format, PixelFormat::Yuyv | PixelFormat::Uyvy) && p.pixel_stride != 2)
                || p.pixel_stride < channels
                || p.row_stride < row
                || p.length < required
            {
                return Err(invalid());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod interleaved_chroma_tests {
    use super::*;

    fn plane(start: usize, length: usize) -> ChromaPlaneSpan {
        ChromaPlaneSpan {
            start,
            length,
            row_stride: 4,
            pixel_stride: 2,
        }
    }

    #[test]
    fn detects_overlapping_nv12_and_nv21_without_assuming_missing_tail_bytes() {
        let nv12 = interleaved_chroma_layout(4, 4, plane(100, 8), plane(101, 7)).unwrap();
        assert_eq!(nv12.start, 100);
        assert_eq!(nv12.length, 8);
        assert_eq!(nv12.row_stride, 4);
        assert_eq!(nv12.format, PixelFormat::Nv12);

        let nv21 = interleaved_chroma_layout(4, 4, plane(101, 7), plane(100, 8)).unwrap();
        assert_eq!(nv21.start, 100);
        assert_eq!(nv21.length, 8);
        assert_eq!(nv21.format, PixelFormat::Nv21);

        assert!(interleaved_chroma_layout(4, 4, plane(100, 8), plane(101, 8)).is_none());
        assert!(interleaved_chroma_layout(4, 6, plane(100, 8), plane(101, 7)).is_none());
    }

    #[test]
    fn rejects_disjoint_or_incompatible_chroma_planes() {
        assert!(interleaved_chroma_layout(4, 4, plane(100, 8), plane(200, 8)).is_none());

        let mut wrong_stride = plane(101, 7);
        wrong_stride.row_stride = 6;
        assert!(interleaved_chroma_layout(4, 4, plane(100, 8), wrong_stride).is_none());

        let mut planar = plane(101, 7);
        planar.pixel_stride = 1;
        assert!(interleaved_chroma_layout(4, 4, plane(100, 8), planar).is_none());
    }
}
