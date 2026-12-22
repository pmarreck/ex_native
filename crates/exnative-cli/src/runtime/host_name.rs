/// What OTP answers if the system does not tell its name.
const UNKNOWN: &[u8] = b"nohost.nodomain";

/// The name of this system without its domain.
pub fn short() -> Vec<u8> {
    system_name().map_or_else(|| UNKNOWN.to_vec(), |name| without_domain(&name).to_vec())
}

/// The name as the system tells it, with the end of the line. Only a foreign
/// call finds it outside Linux, so this asks a program of the system to make it.
fn system_name() -> Option<Vec<u8>> {
    if cfg!(target_os = "linux") {
        return std::fs::read("/proc/sys/kernel/hostname").ok();
    }
    let mut program = if cfg!(windows) {
        std::process::Command::new("hostname")
    } else {
        let mut program = std::process::Command::new("/usr/bin/uname");
        program.arg("-n");
        program
    };
    let output = program.output().ok()?;
    output.status.success().then_some(output.stdout)
}

fn without_domain(name: &[u8]) -> &[u8] {
    let is_end = |byte: &u8| matches!(byte, b'.' | b'\r' | b'\n');
    name.split(is_end).next().unwrap_or_default()
}
