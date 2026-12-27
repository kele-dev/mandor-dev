//! The helper program of the terminal panel (D7), in the console subsystem. See `agent`.

fn main() {
    std::process::exit(mandor_dev::terminal_main(std::env::args_os().skip(1)));
}
