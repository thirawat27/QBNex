//! How long a program takes to load and run, measured with divan:
//!   cargo bench -p qb-exec --bench load
//! The large case is the compiler itself (bootstrap/qbnex.qir, 6 MB of QIR): it
//! shows the cost of parsing, checking and lowering a real program. The small
//! cases are the programs under benches/qir, loaded and run to the end.

use std::path::Path;

fn main() {
    divan::main();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn compiler_qir() -> String {
    read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../bootstrap/qbnex.qir"))
}

fn bench_qir(name: &str) -> String {
    read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("benches/qir").join(format!("{name}.qir")))
}

mod compiler {
    use divan::Bencher;

    #[divan::bench(sample_count = 10)]
    fn parse(b: Bencher) {
        let src = super::compiler_qir();
        b.bench(|| qb_ir::parse(divan::black_box(&src)).unwrap());
    }

    #[divan::bench(sample_count = 10)]
    fn validate(b: Bencher) {
        let m = qb_ir::parse(&super::compiler_qir()).unwrap();
        b.bench(|| qb_ir::validate(divan::black_box(&m)).unwrap());
    }

    #[divan::bench(sample_count = 10)]
    fn lower(b: Bencher) {
        let m = qb_ir::parse(&super::compiler_qir()).unwrap();
        b.bench(|| qb_exec::lower(divan::black_box(&m)).unwrap());
    }
}

const PROGRAMS: &[&str] = &["array", "concat", "float", "func", "gosub", "loop", "strfn", "sub"];

#[divan::bench(args = PROGRAMS, sample_count = 10)]
fn run(b: divan::Bencher, name: &str) {
    let src = bench_qir(name);
    b.bench(|| {
        let mut out = Vec::new();
        qb_exec::run_ir(divan::black_box(&src), &mut out).unwrap();
        out
    });
}
