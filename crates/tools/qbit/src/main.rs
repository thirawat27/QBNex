//! `qbit`: the package manager of QBNex. See `qbit --help`.

fn main() -> std::process::ExitCode {
    qb_qbit::cli::main(qb_paint::args())
}
