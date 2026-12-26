use windows::Win32::System::Com::{COINIT, CoInitializeEx, CoUninitialize};

// COM objects belong to the thread that made them; the apartment is left on every return.
pub(crate) struct Apartment(bool);
impl Apartment {
    pub(crate) fn new(model: COINIT) -> Self {
        Self(unsafe { CoInitializeEx(None, model).is_ok() })
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}
