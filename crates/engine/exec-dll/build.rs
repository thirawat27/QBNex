fn main() {
    // OpenGL is loaded when a program first draws with it: a library that imports
    // opengl32.dll makes the system load it at start and spend tens of milliseconds
    // on it again at the end of every program, console programs included
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.ends_with("windows-msvc") {
        println!("cargo:rustc-cdylib-link-arg=/DELAYLOAD:opengl32.dll");
        println!("cargo:rustc-link-lib=delayimp");
    }
}
