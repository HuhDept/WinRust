//! Render one page to memory on the worker. No external viewer and no temporary files.
use super::Bitmap;
use std::path::Path;
use windows::{core::HSTRING, Data::Pdf::{PdfDocument, PdfPageRenderOptions}, Graphics::Imaging::*, Storage::{StorageFile, Streams::InMemoryRandomAccessStream}};
use windows_sys::Win32::Graphics::Gdi::*;

pub(super) fn page(path: &Path, index: u32) -> Option<(Bitmap, u32)> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str())).ok()?.join().ok()?;
    let document = PdfDocument::LoadFromFileAsync(&file).ok()?.join().ok()?;
    let count = document.PageCount().ok()?;
    if index >= count { return None; }
    let page = document.GetPage(index).ok()?;
    let size = page.Size().ok()?;
    if !(size.Width > 0.0 && size.Height > 0.0 && size.Width.is_finite() && size.Height.is_finite()) { return None; }
    // The Windows PDF renderer takes DIPs, then scales them to display pixels.
    // Aim for a 1,600-pixel long edge at any display scale.
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() }.max(96);
    let scale = (1600.0 * 96.0 / dpi as f32) / size.Width.max(size.Height);
    let options = PdfPageRenderOptions::new().ok()?;
    options.SetDestinationWidth((size.Width * scale).clamp(1.0, 1600.0) as u32).ok()?;
    options.SetDestinationHeight((size.Height * scale).clamp(1.0, 1600.0) as u32).ok()?;
    let stream = InMemoryRandomAccessStream::new().ok()?;
    let rendered = page.RenderWithOptionsToStreamAsync(&stream, &options).ok()?.join();
    let _ = page.Close();
    rendered.ok()?;
    stream.Seek(0).ok()?;
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
    let (w, h) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
    if w == 0 || h == 0 || w > 3200 || h > 3200 { return None; }
    let pixels = decoder.GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied,
        &BitmapTransform::new().ok()?, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)
        .ok()?.join().ok()?.DetachPixelData().ok()?;
    if pixels.len() != (w * h * 4) as usize { return None; }
    unsafe {
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32),
            biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..Default::default()
        }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let image = CreateDIBSection(std::ptr::null_mut(), &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if image.is_null() { return None; }
        let bitmap = Bitmap(image as isize);
        if bits.is_null() { return None; }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast(), pixels.len());
        Some((bitmap, count))
    }
}

#[cfg(test)]
struct TestRuntime;

#[cfg(test)]
impl Drop for TestRuntime {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::WinRT::RoUninitialize(); }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn both_pages_render_at_the_current_desktop_dpi() {
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        use std::{fs, fmt::Write};
        // The native PDF renderer loads WinRT services with process-wide
        // lifetime. Exercise their shutdown separately from the other Shell
        // tests and require the child to exit cleanly, not just render.
        const PROBE: &str = "WINRUST_PDF_TEST_CHILD";
        if std::env::var_os(PROBE).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "file_preview::document::tests::both_pages_render_at_the_current_desktop_dpi", "--nocapture"])
                .env(PROBE, "1").status().unwrap();
            assert!(status.success(), "PDF render process failed: {status}");
            return;
        }
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap(); }
        let _runtime = super::TestRuntime;
        let path = std::env::temp_dir().join(format!("RustExplorer-{}-pages.pdf", std::process::id()));
        let mut pdf = "%PDF-1.4\n".to_string();
        let mut xref = "xref\n0 5\n0000000000 65535 f \n".to_string();
        for (i, body) in [
            "/Type /Catalog /Pages 2 0 R",
            "/Type /Pages /Count 2 /Kids [3 0 R 4 0 R]",
            "/Type /Page /Parent 2 0 R /MediaBox [0 0 640 480] /Resources << >>",
            "/Type /Page /Parent 2 0 R /MediaBox [0 0 480 640] /Resources << >>",
        ].iter().enumerate() {
            writeln!(xref, "{:010} 00000 n ", pdf.len()).unwrap();
            writeln!(pdf, "{} 0 obj\n<< {body} >>\nendobj", i + 1).unwrap();
        }
        let pos = pdf.len();
        writeln!(pdf, "{xref}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{pos}\n%%EOF").unwrap();
        fs::write(&path, pdf).unwrap();
        let results = [0, 1, 2].map(|i| super::page(&path, i).map(|p| p.1));
        let _ = fs::remove_file(path);
        assert_eq!(results, [Some(2), Some(2), None]);
    }
}
