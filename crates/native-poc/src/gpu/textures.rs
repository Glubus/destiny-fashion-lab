//! Images on the device: one view per image, shared by every batch that
//! names it, and one-pixel stand-ins for the maps a material lacks.

use std::sync::Arc;

use viewer::Image;

use super::Renderer;
use crate::item::Material;

const WHITE: [u8; 4] = [235, 235, 235, 255];
const FLAT_NORMAL: [u8; 4] = [128, 128, 255, 255];
const GRAY: [u8; 4] = [128, 128, 128, 255];
const NO_DYE_SLOT: [u8; 4] = [0, 0, 0, 0];

/// What an uploaded view stands for: an image, or a one-pixel stand-in.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum TextureKey {
    /// The address of the `Arc<Image>` the view was uploaded from.
    Image {
        image: usize,
        srgb: bool,
    },
    Fallback {
        rgba: [u8; 4],
        srgb: bool,
    },
}

pub(super) fn make_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
    srgb: bool,
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let format = if srgb {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Renderer {
    /// The view of an image, uploaded the first time and shared by every
    /// batch that names the same `Arc`.
    pub(super) fn view(
        &self,
        label: &str,
        image: Option<&Arc<Image>>,
        fallback: [u8; 4],
        srgb: bool,
    ) -> wgpu::TextureView {
        let usable = image.is_some_and(|image| {
            image.width > 0
                && image.height > 0
                && image.rgba.len() == image.width as usize * image.height as usize * 4
        });
        let key = match image {
            Some(image) if usable => TextureKey::Image {
                image: Arc::as_ptr(image) as usize,
                srgb,
            },
            _ => TextureKey::Fallback {
                rgba: fallback,
                srgb,
            },
        };
        if let Some(view) = self.views.borrow().get(&key) {
            return view.clone();
        }
        let view = match image {
            Some(image) if usable => make_view(
                &self.device,
                &self.queue,
                label,
                image.width,
                image.height,
                &image.rgba,
                srgb,
            ),
            _ => make_view(&self.device, &self.queue, label, 1, 1, &fallback, srgb),
        };
        self.uploads.set(self.uploads.get() + 1);
        self.views.borrow_mut().insert(key, view.clone());
        view
    }

    pub(super) fn textures(
        &self,
        material: &Material,
        lookup: Option<&Arc<Image>>,
    ) -> Vec<wgpu::TextureView> {
        vec![
            self.view("diffuse", material.diffuse.as_ref(), WHITE, true),
            self.view("normal", material.normal.as_ref(), FLAT_NORMAL, false),
            self.view("gearstack", material.gearstack.as_ref(), GRAY, false),
            self.view("dyeslot", material.dyeslot.as_ref(), NO_DYE_SLOT, false),
            self.view(
                "armor diffuse",
                material.details[0].diffuse.as_ref(),
                WHITE,
                true,
            ),
            self.view(
                "armor normal",
                material.details[0].normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
            self.view(
                "cloth diffuse",
                material.details[1].diffuse.as_ref(),
                WHITE,
                true,
            ),
            self.view(
                "cloth normal",
                material.details[1].normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
            self.view(
                "suit diffuse",
                material.details[2].diffuse.as_ref(),
                WHITE,
                true,
            ),
            self.view(
                "suit normal",
                material.details[2].normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
            self.view("iridescence", lookup, WHITE, false),
        ]
    }

    /// Drops the uploaded images. Required before uploading another scene: the cache is keyed by the images' addresses, which a new scene may reuse.
    pub fn forget_textures(&mut self) {
        self.views.get_mut().clear();
    }
}
