//! Offscreen experiments only. No change to the default Windows image pipeline.
#![cfg(windows)]

use windows::{
    Data::Pdf::PdfDocument,
    Storage::StorageFile,
    Win32::{
        Foundation::{HMODULE, POINT},
        Graphics::{
            Direct2D::Common::{D2D_COLOR_F, D2D_RECT_F},
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::*,
            Dxgi::{Common::*, IDXGIDevice, IDXGISurface},
        },
        System::WinRT::{
            Pdf::{PDF_RENDER_PARAMS, PdfCreateRenderer},
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
    },
    core::{HSTRING, IUnknown, Interface, Result},
};

fn warp() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut ctx) = (None, None);
    // SAFETY: request a software adapter, with owned output slots and no feature-level array.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut ctx),
        )?;
    }
    Ok((device.unwrap(), ctx.unwrap()))
}

fn readback(
    device: &ID3D11Device,
    ctx: &ID3D11DeviceContext,
    src: &ID3D11Texture2D,
    desc: &D3D11_TEXTURE2D_DESC,
    channels: usize,
) -> Result<Vec<u8>> {
    let desc = D3D11_TEXTURE2D_DESC {
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..*desc
    };
    let mut staging = None;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    let row = desc.Width as usize * channels;
    let mut out = Vec::with_capacity(row * desc.Height as usize);
    // SAFETY: same-size, same-format textures. Copy only valid rows, respecting driver padding.
    unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        let staging = staging.unwrap();
        ctx.CopyResource(&staging, src);
        ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        assert!(mapped.RowPitch as usize >= row && !mapped.pData.is_null());
        for i in 0..desc.Height as usize {
            let p = mapped.pData.cast::<u8>().add(i * mapped.RowPitch as usize);
            out.extend_from_slice(std::slice::from_raw_parts(p, row));
        }
        ctx.Unmap(&staging, 0);
    }
    Ok(out)
}

#[test]
#[ignore = "requires Windows D3D11 WARP"]
fn reader_gray8_d3d11_roundtrip() -> Result<()> {
    let (device, ctx) = warp()?;
    let values: Vec<u8> = (0..=255).collect();
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: values.as_ptr().cast(),
        SysMemPitch: 16,
        SysMemSlicePitch: 256,
    };
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 16,
        Height: 16,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let mut image = None;
    // SAFETY: the source remains alive for the synchronous upload of 16 rows of 16 bytes.
    unsafe {
        let flags = device.CheckFormatSupport(desc.Format)?;
        assert_ne!(flags & D3D11_FORMAT_SUPPORT_SHADER_SAMPLE.0 as u32, 0);
        device.CreateTexture2D(&desc, Some(&data), Some(&mut image))?;
    }
    assert_eq!(readback(&device, &ctx, &image.unwrap(), &desc, 1)?, values);
    Ok(())
}

#[test]
#[ignore = "requires the Windows PDF component and D3D11 WARP"]
fn first_page_on_a_dxgi_surface() -> Result<()> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: created only after RoInitialize on this same test thread.
            unsafe { RoUninitialize() }
        }
    }
    // SAFETY: no UI apartment exists on this test thread. Calls are balanced by the guard.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let _guard = Apartment;
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("docs/example/Spiral/Spiral-study.pdf");
    // Deliberately join a forward-slash suffix, just like a portable book link.
    assert!(sample.is_file());
    let native = violet_workspace::winrt_path(&sample);
    assert!(!native.as_encoded_bytes().contains(&b'/'));
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(&*native))?.join()?;
    eprintln!("StorageFile opened the portable path");
    let pdf = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let page = pdf.GetPage(0)?;
    let size = page.Size()?;
    let (device, ctx) = warp()?;
    let width = 400;
    let height = (width as f32 * size.Height / size.Width).round() as u32;
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        ArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        ..Default::default()
    };
    let params = PDF_RENDER_PARAMS {
        DestinationWidth: width,
        DestinationHeight: height,
        BackgroundColor: D2D_COLOR_F {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 1.,
        },
        SourceRect: D2D_RECT_F {
            left: 0.,
            top: 0.,
            right: size.Width,
            bottom: size.Height,
        },
        IgnoreHighContrast: true,
    };
    let mut image = None;
    eprintln!("Rendering the first page to {width} x {height} BGRA");
    // SAFETY: rendering stays on the initialized thread. The surface belongs to this
    // device, and the destination rect fits it exactly. All references outlive the call.
    unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut image))?;
        let renderer = PdfCreateRenderer(&device.cast::<IDXGIDevice>()?)?;
        let surface = image.as_ref().unwrap().cast::<IDXGISurface>()?;
        renderer.RenderPageToSurface(
            &page.cast::<IUnknown>()?,
            &surface,
            POINT::default(),
            Some(&params),
        )?;
    }
    let bytes = readback(&device, &ctx, &image.unwrap(), &desc, 4)?;
    page.Close()?;
    assert!(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[0] < 128 && c[3] > 240)
    );
    assert!(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[0] > 240 && c[3] > 240)
    );
    Ok(())
}
