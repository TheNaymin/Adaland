//! Drawing surface: Direct2D on a WARP (CPU) device, shown by DirectComposition.
//! No hardware device: a GPU driver adds tens of MB of private memory on its own.

use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result};

const FLAGS: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;

/// Size in physical pixels, and how many of them are one unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    pub w: u32,
    pub h: u32,
    pub scale: f32,
}

/// Picture of one window.
struct Output {
    chain: IDXGISwapChain2,
    frame: HANDLE,
    /// `None` only during a change of the size.
    bitmap: Option<ID2D1Bitmap1>,
    scale: f32,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

/// One device for all windows: a second one would cost its memory again.
pub struct Renderer {
    pub ctx: ID2D1DeviceContext,
    outputs: Vec<Output>,
    d2d: ID2D1Device,
    dxgi: IDXGIDevice3,
    device: IDCompositionDevice,
}

impl Renderer {
    pub fn new(hwnd: HWND, s: Surface) -> Result<Self> {
        unsafe {
            let mut d3d: Option<ID3D11Device> = None;
            D3D11CreateDevice(
                None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None,
                D3D11_SDK_VERSION, Some(&mut d3d), None, None,
            )?;
            let dxgi: IDXGIDevice = d3d.unwrap().cast()?;
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = d2d.CreateDevice(&dxgi)?;
            let ctx = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            // ClearType needs an opaque background.
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let device: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let mut this = Self { ctx, outputs: Vec::new(), d2d, dxgi: dxgi.cast()?, device };
            this.add(hwnd, s)?;
            Ok(this)
        }
    }

    /// Adds a window. Its index is the number of windows before it.
    pub fn add(&mut self, hwnd: HWND, s: Surface) -> Result<()> {
        unsafe {
            let factory: IDXGIFactory2 = self.dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: s.w,
                Height: s.h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: FLAGS.0 as u32,
                ..Default::default()
            };
            let chain: IDXGISwapChain2 = factory.CreateSwapChainForComposition(&self.dxgi, &desc, None)?.cast()?;
            chain.SetMaximumFrameLatency(1)?;

            let target = self.device.CreateTargetForHwnd(hwnd, true)?;
            let visual = self.device.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            self.device.Commit()?;

            let bitmap = Some(self.bitmap(&chain)?);
            let frame = chain.GetFrameLatencyWaitableObject();
            self.outputs.push(Output { chain, frame, bitmap, scale: s.scale, _target: target, _visual: visual });
        }
        Ok(())
    }

    /// Forgets the windows from this index on.
    pub fn truncate(&mut self, len: usize) {
        unsafe { self.ctx.SetTarget(None) };
        self.outputs.truncate(len);
    }

    /// Signals when the next frame of this window can start. One signal allows one `present`.
    pub fn frame_handle(&self, index: usize) -> Option<HANDLE> {
        self.outputs.get(index).map(|o| o.frame)
    }

    pub fn resize(&mut self, index: usize, s: Surface) -> Result<()> {
        let Some(output) = self.outputs.get_mut(index) else { return Ok(()) };
        output.scale = s.scale;
        output.bitmap = None;
        let chain = output.chain.clone();
        unsafe {
            // Every reference to the buffers must be gone first.
            self.ctx.SetTarget(None);
            chain.ResizeBuffers(0, s.w, s.h, DXGI_FORMAT_UNKNOWN, FLAGS)?;
        }
        self.outputs[index].bitmap = Some(self.bitmap(&chain)?);
        Ok(())
    }

    fn bitmap(&self, chain: &IDXGISwapChain2) -> Result<ID2D1Bitmap1> {
        unsafe {
            let surface: IDXGISurface = chain.GetBuffer(0)?;
            self.ctx.CreateBitmapFromDxgiSurface(&surface, None)
        }
    }

    /// Gives the caches of the last animation back. The next one fills them again.
    pub fn trim(&self) {
        unsafe {
            self.d2d.ClearResources(0);
            self.dxgi.Trim();
        }
    }

    pub fn frame(&self, index: usize, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        let Some(output) = self.outputs.get(index) else { return Ok(()) };
        let Some(bitmap) = &output.bitmap else { return Ok(()) };
        unsafe {
            self.ctx.SetTarget(bitmap);
            self.ctx.SetDpi(96.0 * output.scale, 96.0 * output.scale);
            self.ctx.BeginDraw();
            let drawn = draw();
            self.ctx.EndDraw(None, None)?;
            drawn?;
            output.chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.frame) };
    }
}
