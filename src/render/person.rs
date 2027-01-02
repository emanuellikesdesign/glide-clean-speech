//! Convert camera frames to premultiplied BGRA without changing the source video.
use anyhow::{Context, Result};
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CGAffineTransform};
use objc2_core_graphics::{CGColorSpace, kCGColorSpaceSRGB};
use objc2_core_image::{CIContext, CIFilter, CIImage};
use objc2_core_video::*;
use objc2_foundation::NSArray;
use objc2_vision::{
    VNGeneratePersonSegmentationRequest as Segment,
    VNGeneratePersonSegmentationRequestQualityLevel as Quality, VNRequest, VNSequenceRequestHandler,
};

use crate::util::{dict, make_pool, ns, obj};

struct Sequence {
    handler: Retained<VNSequenceRequestHandler>,
    request: Retained<Segment>,
    context: Retained<CIContext>,
    color_space: CFRetained<CGColorSpace>,
    pool: CFRetained<CVPixelBufferPool>,
    size: (usize, usize),
}

impl Sequence {
    fn new(size: (usize, usize)) -> Self {
        // SAFETY: each sequence is owned and used by one renderer at a time.
        unsafe {
            let request = Segment::new();
            // Use the same real-time model for camera setup, playback and export.
            request.setQualityLevel(Quality::Fast);
            request.setOutputPixelFormat(kCVPixelFormatType_OneComponent8);
            Self {
                request,
                handler: VNSequenceRequestHandler::new(),
                context: CIContext::contextWithOptions(None),
                color_space: CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).expect("sRGB"),
                pool: make_pool(size.0, size.1, kCVPixelFormatType_32BGRA),
                size,
            }
        }
    }

    fn cutout(&self, input: &CVPixelBuffer) -> Result<CFRetained<CVPixelBuffer>> {
        // SAFETY: Vision runs synchronously. The source and observation stay alive
        // through the Core Image render, which writes into a separate pool.
        unsafe {
            let requests = NSArray::<VNRequest>::from_slice(&[&self.request]);
            self.handler.performRequests_onCVPixelBuffer_error(&requests, input)
                .map_err(|e| anyhow::anyhow!("Person segmentation: {e}"))?;
            let result = self.request.results().and_then(|r| r.firstObject()).context("Missing person mask")?;
            let mask = CIImage::imageWithCVPixelBuffer(&result.pixelBuffer());
            let src = CIImage::imageWithCVPixelBuffer(input);
            let extent = src.extent();
            let small = mask.extent().size;
            let mask = mask.imageByClampingToExtent().imageByApplyingTransform(CGAffineTransform {
                a: extent.size.width / small.width, d: extent.size.height / small.height,
                b: 0., c: 0., tx: 0., ty: 0.,
            }).imageByApplyingGaussianBlurWithSigma(extent.size.height / 720.).imageByCroppingToRect(extent);
            let params = dict(vec![
                (&*ns("inputImage"), obj(&*src)),
                (&*ns("inputMaskImage"), obj(&*mask)),
                (&*ns("inputBackgroundImage"), obj(&*CIImage::emptyImage())),
            ]);
            let image = CIFilter::filterWithName_withInputParameters(&ns("CIBlendWithMask"), Some(&params))
                .and_then(|filter| filter.outputImage()).context("Cannot apply person mask")?;
            let mut raw = std::ptr::null_mut();
            CVPixelBufferPool::create_pixel_buffer(None, &self.pool, std::ptr::NonNull::from(&mut raw));
            let output = CFRetained::from_raw(std::ptr::NonNull::new(raw).context("Cannot allocate camera cutout")?);
            self.context.render_toCVPixelBuffer_bounds_colorSpace(&image, &output, extent, Some(&self.color_space));
            Ok(output)
        }
    }
}

#[derive(Default)]
pub struct PersonMask {
    sequence: Option<Sequence>,
    last: Option<(f64, CFRetained<CVPixelBuffer>)>,
}

impl PersonMask {
    pub fn apply(&mut self, input: &CVPixelBuffer, pts: Option<f64>) -> Result<CFRetained<CVPixelBuffer>> {
        let size = (CVPixelBufferGetWidth(input), CVPixelBufferGetHeight(input));
        if self.sequence.as_ref().is_some_and(|s| s.size != size) {
            *self = Self::default();
        }
        if let (Some(time), Some((previous, output))) = (pts, &self.last) {
            if time == *previous {
                return Ok(output.clone());
            }
            // Don't carry Vision's temporal mask across a seek or a cut.
            if time < *previous || time - previous > 150. {
                self.sequence = None;
            }
        }
        let output = objc2::rc::autoreleasepool(|_| {
            self.sequence.get_or_insert_with(|| Sequence::new(size)).cutout(input)
        })?;
        self.last = pts.map(|t| (t, output.clone()));
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_camera_background_is_transparent_and_does_not_modify_source() {
        let pool = make_pool(640, 480, kCVPixelFormatType_32BGRA);
        let mut raw = std::ptr::null_mut();
        // SAFETY: the pool returns a retained BGRA buffer. Only this test writes it.
        let pb = unsafe {
            CVPixelBufferPool::create_pixel_buffer(None, &pool, std::ptr::NonNull::from(&mut raw));
            let pb = CFRetained::from_raw(std::ptr::NonNull::new(raw).unwrap());
            CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags::empty());
            std::ptr::write_bytes(CVPixelBufferGetBaseAddress(&pb).cast::<u8>(), 255, CVPixelBufferGetBytesPerRow(&pb) * 480);
            CVPixelBufferUnlockBaseAddress(&pb, CVPixelBufferLockFlags::empty());
            pb
        };
        let mut mask = PersonMask::default();
        let output = mask.apply(&pb, Some(0.)).unwrap();
        let cached = mask.apply(&pb, Some(0.)).unwrap();
        assert!(std::ptr::eq(&*cached, &*output));
        for (buffer, expected) in [(pb, 255), (output, 0)] {
            let frame = crate::media::Frame { pts_ms: 0., pb: crate::util::SendBox(buffer) };
            frame.with_bgra(|f| {
                let i = 240 * f.stride + 320 * 4;
                assert_eq!(&f.bgra[i..i + 4], &[expected; 4]);
            });
        }
    }
}
