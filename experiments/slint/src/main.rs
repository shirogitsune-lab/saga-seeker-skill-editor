// Slint's generated ItemTreeVTable uses its own unsafe_code attribute.
#![deny(unsafe_code)]

slint::slint! {
    #[edition = "1.19"]
    export component Probe inherits Window {
        title: "Saga & Seeker R0";
        Text { text: "Saga & Seeker R0"; }
    }
}

#[forbid(unsafe_code)]
fn main() -> Result<(), slint::PlatformError> {
    Probe::new()?.run()
}
