use shinki_emu_render::SoftwareFrameBuffer;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

#[derive(Default)]
pub(super) struct SlintFrameBuffer {
    next: Option<SharedPixelBuffer<Rgba8Pixel>>,
    shown: Option<SharedPixelBuffer<Rgba8Pixel>>,
    spare: Option<SharedPixelBuffer<Rgba8Pixel>>,
}

impl SoftwareFrameBuffer for SlintFrameBuffer {
    fn rgba8(&mut self, width: u32, height: u32) -> &mut [u8] {
        self.next = Some(match self.spare.take() {
            Some(buffer) if buffer.width() == width && buffer.height() == height => buffer,
            _ => SharedPixelBuffer::new(width, height),
        });
        self.next.as_mut().unwrap().make_mut_bytes()
    }
}

impl SlintFrameBuffer {
    pub(super) fn present(&mut self, has_pixels: bool) -> Image {
        if !has_pixels {
            *self = Self::default();
            return Image::default();
        }
        let buffer = self
            .next
            .take()
            .expect("software renderer supplied a frame");
        let image = Image::from_rgba8(buffer.clone());
        self.spare = self.shown.replace(buffer);
        image
    }
}
