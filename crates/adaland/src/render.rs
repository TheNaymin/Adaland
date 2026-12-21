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

pub struct Renderer {
    pub ctx: ID2D1DeviceContext,
    chain: IDXGISwapChain2,
    frame: HANDLE,
    d2d: ID2D1Device,
    dxgi: IDXGIDevice3,
    _device: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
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
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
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
            let chain: IDXGISwapChain2 = factory.CreateSwapChainForComposition(&dxgi, &desc, None)?.cast()?;
            chain.SetMaximumFrameLatency(1)?;

            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = d2d.CreateDevice(&dxgi)?;
            let ctx = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            // ClearType needs an opaque background.
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let device: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = device.CreateTargetForHwnd(hwnd, true)?;
            let visual = device.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            device.Commit()?;

            let frame = chain.GetFrameLatencyWaitableObject();
            let this = Self { ctx, chain, frame, d2d, dxgi: dxgi.cast()?, _device: device, _target: target, _visual: visual };
            this.bind(s.scale)?;
            Ok(this)
        }
    }

    /// Signals when the next frame can start. One signal allows one `present`.
    pub fn frame_handle(&self) -> HANDLE {
        self.frame
    }

    pub fn resize(&self, s: Surface) -> Result<()> {
        unsafe {
            // Every reference to the buffers must be gone first.
            self.ctx.SetTarget(None);
            self.chain.ResizeBuffers(0, s.w, s.h, DXGI_FORMAT_UNKNOWN, FLAGS)?;
        }
        self.bind(s.scale)
    }

    fn bind(&self, scale: f32) -> Result<()> {
        unsafe {
            let surface: IDXGISurface = self.chain.GetBuffer(0)?;
            self.ctx.SetTarget(&self.ctx.CreateBitmapFromDxgiSurface(&surface, None)?);
            self.ctx.SetDpi(96.0 * scale, 96.0 * scale);
        }
        Ok(())
    }

    /// Gives the caches of the last animation back. The next one fills them again.
    pub fn trim(&self) {
        unsafe {
            self.d2d.ClearResources(0);
            self.dxgi.Trim();
        }
    }

    pub fn frame(&self, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        unsafe {
            self.ctx.BeginDraw();
            let drawn = draw();
            self.ctx.EndDraw(None, None)?;
            drawn?;
            self.chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.frame) };
    }
}
