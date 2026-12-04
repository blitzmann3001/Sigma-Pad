fn main() {
    // Das Laufzeit-Icon wird in main.rs gesetzt. Diese Ressource sorgt zusätzlich
    // dafür, dass Windows dasselbe Icon für die .exe-Datei und im Explorer nutzt.
    #[cfg(windows)]
    {
        let mut resource = winres::WindowsResource::new();
        resource.set_icon("assets/sigma-notepad-icon.ico");
        resource
            .compile()
            .expect("Windows-Icon konnte nicht in die EXE eingebettet werden");
    }
}
