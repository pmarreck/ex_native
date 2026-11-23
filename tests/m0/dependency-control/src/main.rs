fn main() -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    runtime.block_on(async {
        let big = ibig::IBig::from(1) << 130;
        println!("{big}");
    });
    Ok(())
}
