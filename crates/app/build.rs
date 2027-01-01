//! Значок і відомості про програму у файлі .exe; на macOS — запуск на системах, старіших за 11.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/rizak.ico");
    // Вікно вибору файла (rfd) приєднує бібліотеку, якої до macOS 11 немає, і програма там не запустилася б узагалі.
    // «Слабке» приєднання дозволяє запуститися без неї; тоді її не чіпаємо (save_kinds в app.rs).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,UniformTypeIdentifiers");
    }
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/rizak.ico").set("ProductName", "Rizak").set("FileDescription", "Rizak");
        // без значка програма працює так само, тож збирання через нього не зупиняємо
        if let Err(e) = resource.compile() {
            println!("cargo:warning=значок у .exe не вбудовано: {e}");
        }
    }
}
