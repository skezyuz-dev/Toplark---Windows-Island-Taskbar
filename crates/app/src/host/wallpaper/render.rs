//! The small Direct3D 11 renderer behind the live wallpaper.
use toplark_gfx::Image;
use toplark_model::WallpaperConfig;
use windows::core::{s, Interface, PCSTR};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

const SHADER: &str = include_str!("shader.hlsl");

/// An error for "succeeded but returned nothing", which COM out parameters allow in theory.
fn some<T>(v: Option<T>) -> windows::core::Result<T> {
    v.ok_or_else(windows::core::Error::empty)
}

pub struct Gpu {
    pub device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps_picture: ID3D11PixelShader,
    ps_dawn: ID3D11PixelShader,
    params: ID3D11Buffer,
    sampler: ID3D11SamplerState,
}

/// A texture that can be sampled.
pub struct Picture {
    pub texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    pub w: u32,
    pub h: u32,
}

#[repr(C)]
struct Params {
    view: [f32; 4],
    tone: [f32; 4],
    anim: [f32; 4],
}

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<Vec<u8>> {
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    // SAFETY: source pointer and length describe the same string; blobs outlive the slices copied.
    unsafe {
        let r = D3DCompile(
            SHADER.as_ptr().cast(),
            SHADER.len(),
            None,
            None,
            None,
            entry,
            target,
            1 << 15, // D3DCOMPILE_OPTIMIZATION_LEVEL3
            0,
            &mut code,
            Some(&mut errors),
        );
        if let Err(e) = r {
            if let Some(b) = errors {
                let msg = std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize());
                return Err(windows::core::Error::new(e.code(), String::from_utf8_lossy(msg).as_ref()));
            }
            return Err(e);
        }
        let b = some(code)?;
        Ok(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec())
    }
}

impl Gpu {
    pub fn new() -> windows::core::Result<Gpu> {
        // SAFETY: out parameters are locals, descriptions are fully initialised.
        unsafe {
            let (mut device, mut ctx) = (None, None);
            let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
            // Video decoding wants a device that allows it; not every driver does.
            let tries = [
                (D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT),
                (D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT),
            ];
            let mut last = Ok(());
            for (kind, flags) in tries {
                last = D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    flags,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut ctx),
                );
                if last.is_ok() {
                    break;
                }
            }
            last?;
            let (device, ctx) = (some(device)?, some(ctx)?);
            // Media Foundation decodes on its own threads with the same device.
            if let Ok(m) = device.cast::<ID3D11Multithread>() {
                _ = m.SetMultithreadProtected(true);
            }
            let (mut vs, mut ps_picture, mut ps_dawn, mut params, mut sampler) = (None, None, None, None, None);
            device.CreateVertexShader(&compile(s!("vs"), s!("vs_4_0"))?, None, Some(&mut vs))?;
            device.CreatePixelShader(&compile(s!("ps_picture"), s!("ps_4_0"))?, None, Some(&mut ps_picture))?;
            device.CreatePixelShader(&compile(s!("ps_dawn"), s!("ps_4_0"))?, None, Some(&mut ps_dawn))?;
            let bd = D3D11_BUFFER_DESC {
                ByteWidth: size_of::<Params>() as u32,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            device.CreateBuffer(&bd, None, Some(&mut params))?;
            let sd = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            device.CreateSamplerState(&sd, Some(&mut sampler))?;
            Ok(Gpu {
                device,
                ctx,
                vs: some(vs)?,
                ps_picture: some(ps_picture)?,
                ps_dawn: some(ps_dawn)?,
                params: some(params)?,
                sampler: some(sampler)?,
            })
        }
    }

    /// `picture` = `None` draws the built-in dawn at `t` seconds.
    fn draw(&self, to: &ID3D11RenderTargetView, w: u32, h: u32, picture: Option<&Picture>, c: &WallpaperConfig, t: f32) {
        let (sw, sh) = picture.map_or((1, 1), |p| (p.w, p.h));
        let p = Params {
            view: [w as f32, h as f32, sw as f32, sh as f32],
            tone: [c.hue.to_radians(), c.saturation, c.brightness, c.contrast],
            anim: [t, 0., 0., 0.],
        };
        let vp = D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1., ..Default::default() };
        // SAFETY: all objects belong to this device; `p` matches the constant buffer's layout and size.
        unsafe {
            self.ctx.UpdateSubresource(&self.params, 0, None, (&raw const p).cast(), 0, 0);
            self.ctx.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            self.ctx.RSSetViewports(Some(&[vp]));
            self.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.ctx.VSSetShader(&self.vs, None);
            self.ctx.PSSetShader(if picture.is_some() { &self.ps_picture } else { &self.ps_dawn }, None);
            self.ctx.PSSetConstantBuffers(0, Some(&[Some(self.params.clone())]));
            self.ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            self.ctx.PSSetShaderResources(0, Some(&[picture.map(|p| p.view.clone())]));
            self.ctx.Draw(3, 0);
            // Unbound so the video engine may write to its texture again.
            self.ctx.PSSetShaderResources(0, Some(&[None]));
            self.ctx.OMSetRenderTargets(None, None);
        }
    }

    fn target_view(&self, t: &ID3D11Texture2D) -> windows::core::Result<ID3D11RenderTargetView> {
        let mut v = None;
        // SAFETY: the texture was created with the render-target flag.
        unsafe { self.device.CreateRenderTargetView(t, None, Some(&mut v))? };
        some(v)
    }

    fn texture(&self, w: u32, h: u32, format: DXGI_FORMAT, usage: D3D11_USAGE, bind: u32, cpu: u32, data: Option<&[u8]>) -> windows::core::Result<ID3D11Texture2D> {
        let d = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: usage,
            BindFlags: bind,
            CPUAccessFlags: cpu,
            MiscFlags: 0,
        };
        let init = data.map(|d| D3D11_SUBRESOURCE_DATA { pSysMem: d.as_ptr().cast(), SysMemPitch: w * 4, SysMemSlicePitch: 0 });
        let mut t = None;
        // SAFETY: `data`, when given, holds w*h 4-byte pixels (see the only caller).
        unsafe { self.device.CreateTexture2D(&d, init.as_ref().map(|i| i as *const _), Some(&mut t))? };
        some(t)
    }

    /// Renders one small frame and reads it back, for glass widgets.
    pub fn snapshot(&self, w: u32, h: u32, picture: Option<&Picture>, c: &WallpaperConfig, t: f32) -> windows::core::Result<Image> {
        let f = DXGI_FORMAT_R8G8B8A8_UNORM;
        let target = self.texture(w, h, f, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0 as u32, 0, None)?;
        let staging = self.texture(w, h, f, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, None)?;
        self.draw(&self.target_view(&target)?, w, h, picture, c, t);
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        // SAFETY: rows are read inside the mapping, which spans h rows of RowPitch bytes.
        unsafe {
            self.ctx.CopyResource(&staging, &target);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            for y in 0..h as usize {
                out.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w as usize * 4));
            }
            self.ctx.Unmap(&staging, 0);
        }
        some(Image::from_premul(w, h, out))
    }
}

impl Picture {
    fn wrap(gpu: &Gpu, texture: ID3D11Texture2D, w: u32, h: u32) -> windows::core::Result<Picture> {
        let mut v = None;
        // SAFETY: the texture was created with the shader-resource flag.
        unsafe { gpu.device.CreateShaderResourceView(&texture, None, Some(&mut v))? };
        Ok(Picture { texture, view: some(v)?, w, h })
    }
    pub fn from_image(gpu: &Gpu, i: &Image) -> windows::core::Result<Picture> {
        let (w, h) = (i.width(), i.height());
        let t = gpu.texture(w, h, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_USAGE_IMMUTABLE, D3D11_BIND_SHADER_RESOURCE.0 as u32, 0, Some(i.data()))?;
        Picture::wrap(gpu, t, w, h)
    }
    /// Empty, for the video engine to draw into.
    pub fn target(gpu: &Gpu, w: u32, h: u32) -> windows::core::Result<Picture> {
        let bind = (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32;
        let t = gpu.texture(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_USAGE_DEFAULT, bind, 0, None)?;
        Picture::wrap(gpu, t, w, h)
    }
}

/// The swap chain of one wallpaper window.
pub struct Output {
    chain: IDXGISwapChain1,
    view: ID3D11RenderTargetView,
    w: u32,
    h: u32,
}
impl Output {
    pub fn new(gpu: &Gpu, hwnd: HWND, w: u32, h: u32) -> windows::core::Result<Output> {
        // SAFETY: COM calls on live objects; the window belongs to this thread.
        unsafe {
            let factory: IDXGIFactory2 = gpu.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let d = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 1,
                // Smaller buffers are stretched to the window.
                Scaling: DXGI_SCALING_STRETCH,
                // Flip-model swap chains cannot present into layered child windows.
                SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
                ..Default::default()
            };
            let chain = factory.CreateSwapChainForHwnd(&gpu.device, hwnd, &d, None, None)?;
            _ = factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
            let view = gpu.target_view(&chain.GetBuffer(0)?)?;
            Ok(Output { chain, view, w, h })
        }
    }
    /// False when the GPU was reset or removed and everything must be rebuilt.
    pub fn show(&self, gpu: &Gpu, picture: Option<&Picture>, c: &WallpaperConfig, t: f32) -> bool {
        gpu.draw(&self.view, self.w, self.h, picture, c, t);
        // SAFETY: COM call. Interval 0: the caller paces, and several screens must not add up.
        let r = unsafe { self.chain.Present(0, DXGI_PRESENT(0)) };
        r != DXGI_ERROR_DEVICE_REMOVED && r != DXGI_ERROR_DEVICE_RESET
    }
}
