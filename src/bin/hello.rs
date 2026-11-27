//! Step 0: proves that the toolchain works on the device.
//! Shows a greeting plus device model, firmware and screen size; any key closes the app.

use inkview::bindings::APPLICATION_ATTRIBUTE_APPLICATION_READER;
use inkview::{bindings, Event};
use std::ffi::{c_char, c_int, CStr, CString};

/// Converts a C string from libinkview into a Rust string; NULL becomes "?".
fn c_str(ptr: *mut c_char) -> String {
    if ptr.is_null() {
        return "?".into();
    }
    unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
}

fn main() {
    let iv = Box::leak(Box::new(inkview::load())) as &_;
    const TITLE_SIZE: c_int = 48;
    const TEXT_SIZE: c_int = 28;

    inkview::iv_main(iv, move |event| {
        match event {
            Event::Init => unsafe {
                iv.SetCurrentApplicationAttribute(APPLICATION_ATTRIBUTE_APPLICATION_READER, 1);

                let width = iv.ScreenWidth();
                let height = iv.ScreenHeight();
                let info = format!(
                    "Modell: {}\nFirmware: {}\nBildschirm: {} x {}\n\nTaste drücken zum Beenden",
                    c_str(iv.GetDeviceModel()),
                    c_str(iv.GetSoftwareVersion()),
                    width,
                    height,
                );

                let font_name = CString::new("LiberationSans").unwrap();
                let title = CString::new("Hello, PocketBook!").unwrap();
                let info = CString::new(info).unwrap();

                iv.ClearScreen();

                let title_font = iv.OpenFont(font_name.as_ptr(), TITLE_SIZE, 0);
                iv.SetFont(title_font, bindings::BLACK as c_int);
                iv.DrawTextRect(
                    0,
                    height / 3,
                    width,
                    TITLE_SIZE * 2,
                    title.as_ptr(),
                    bindings::ALIGN_CENTER as c_int,
                );

                let text_font = iv.OpenFont(font_name.as_ptr(), TEXT_SIZE, 0);
                iv.SetFont(text_font, bindings::BLACK as c_int);
                iv.DrawTextRect(
                    50,
                    height / 3 + TITLE_SIZE * 3,
                    width - 100,
                    TEXT_SIZE * 8,
                    info.as_ptr(),
                    bindings::ALIGN_CENTER as c_int,
                );

                // Copies the buffer to the real screen
                iv.FullUpdate();

                iv.CloseFont(title_font);
                iv.CloseFont(text_font);
            },
            Event::KeyDown { .. } => unsafe {
                iv.CloseApp();
            },
            _ => {}
        }
        Some(())
    });
}
