fn main() {
    // Gate tool is standalone (no mediaservo-common dependency) — refuse non-UTF-8 args inline.
    let args: Vec<String> = {
        let mut out = Vec::new();
        for (i, arg) in std::env::args_os().enumerate().skip(1) {
            match arg.into_string() {
                Ok(s) => out.push(s),
                Err(bad) => {
                    eprintln!("argument {i} is not valid UTF-8 ({bad:?})");
                    std::process::exit(2)
                }
            }
        }
        out
    };
    std::process::exit(mediaservo_gates::run(&args));
}
