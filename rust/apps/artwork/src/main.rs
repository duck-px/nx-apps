fn main() {
    let r = artwork::app_early();
    if r >= 0 {
        std::process::exit(r);
    }
    artwork::app_main();
}
