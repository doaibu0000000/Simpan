fn main() {
    #[cfg(windows)]
    {
        if std::path::Path::new("assets/icon.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "Simpan");
            res.set(
                "FileDescription",
                "Pengunduh video & audio publik multi-platform berbasis Full Rust & egui",
            );
            res.set("LegalCopyright", "MIT License - Doa Ibu & Dev Vis");
            let _ = res.compile();
        }
    }
}
