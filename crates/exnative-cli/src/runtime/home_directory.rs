static STARTUP_HOME: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();

fn initialize_home_directory() {
    STARTUP_HOME.get_or_init(|| {
        let directory = if cfg!(windows) {
            match (std::env::var_os("HOMEDRIVE"), std::env::var_os("HOMEPATH")) {
                (Some(mut drive), Some(path)) => {
                    drive.push(path);
                    Some(drive)
                }
                _ => std::env::home_dir().map(std::path::PathBuf::into_os_string),
            }
        } else {
            std::env::var_os("HOME")
        };
        directory.map(std::ffi::OsString::into_encoded_bytes)
    });
}

fn startup_home_directory() -> Option<&'static [u8]> {
    STARTUP_HOME
        .get()
        .expect("the program initialized its startup directory")
        .as_deref()
}
