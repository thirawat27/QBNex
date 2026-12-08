//! Time of teaching a real model three facts with a LoRA adapter, as
//! `ai_teach.bas` does, and where the time goes:
//!
//!   cargo run --release -p qb-ml --features gpu --example train_bench -- <model.gguf> [gpu|cpu] [epochs]
//!
//! With `QBNEX_ML_GPU_PROFILE=1` it also prints the GPU time per kernel.

use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use qb_ml::autograd::Graph;
use qb_ml::gpu;
use qb_ml::llm::bot::LocalBot;
use qb_ml::llm::load::load_model;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().expect("the path of a GGUF model");
    let device = args.get(1).map_or("gpu", String::as_str);
    let epochs: usize = args.get(2).and_then(|e| e.parse().ok()).unwrap_or(12);
    let mut g = Graph::new();
    let t = Instant::now();
    let loaded = load_model(&mut g, Path::new(path), device).unwrap();
    println!("load: {:.2} s", t.elapsed().as_secs_f64());
    let mut bot = LocalBot::new(loaded.model, Rc::new(loaded.tokenizer.expect("the model's tokenizer")));
    bot.set("learning_rate", "0.002").unwrap();
    bot.example("When does the shop open?", "Every day from 9 am to 8 pm.");
    bot.example("Where is the shop?", "At 12 Nimman Road, Chiang Mai, next to the post office.");
    bot.example("Do you deliver?", "Yes, free delivery in Chiang Mai for orders over 500 baht.");
    let steps = epochs * bot.steps_per_epoch();
    let t = Instant::now();
    let first = bot.train_step().unwrap();
    println!("first step (makes the adapter): {:.2} s, loss {:.3}", t.elapsed().as_secs_f64(), first.loss);
    let t = Instant::now();
    let mut last = first.loss;
    for _ in 1..steps {
        last = bot.train_step().unwrap().loss;
    }
    let rest = t.elapsed().as_secs_f64();
    println!("{} more steps: {rest:.2} s ({:.3} s a step), loss {last:.4}", steps - 1, rest / (steps - 1).max(1) as f64);
    let p = gpu::profile_take();
    if !p.is_empty() {
        let total: f64 = p.iter().map(|x| x.2).sum();
        println!("GPU kernels, {total:.2} s in all:");
        for (name, n, s) in p.iter().take(15) {
            println!("  {name:<24} {n:>8} runs {s:>10.3} s {:>5.1}%", 100.0 * s / total.max(1e-9));
        }
    }
}
