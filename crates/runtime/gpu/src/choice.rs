//! Which graphics interface and adapter a program uses.
//!
//! Hardware comes before software, and within each the interfaces go in the order of
//! [`Choice::order`]: Direct3D 12 on Windows, then Vulkan (Metal on macOS), then OpenGL. A
//! computer whose graphics card has an OpenGL driver and no Vulkan one (older cards,
//! many virtual machines) so still draws on the card. `QB_GPU` picks one instead:
//! `vulkan`, `opengl`, `dx12` or `metal`.

use crate::wgpu::Backends;

/// What `QB_GPU` asks for: words separated by commas, in any letter case. Words that mean
/// nothing here are ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    /// `off`: as if the computer had no adapter
    pub off: bool,
    /// `verbose`: say on stderr what is used
    pub verbose: bool,
    /// the interfaces that are named; None = every one there is
    pub only: Option<Backends>,
}

impl Choice {
    /// The choice of this run (`QB_GPU`, else wgpu's own `WGPU_BACKEND`).
    pub fn from_env() -> Choice {
        let mut choice = Choice::parse(&std::env::var("QB_GPU").unwrap_or_default());
        choice.only = choice.only.or_else(Backends::from_env);
        choice
    }

    fn parse(text: &str) -> Choice {
        let mut choice = Choice::default();
        for word in text.split(',') {
            let named = match word.trim().to_ascii_lowercase().as_str() {
                "off" => {
                    choice.off = true;
                    continue;
                }
                "verbose" => {
                    choice.verbose = true;
                    continue;
                }
                "vulkan" | "vk" => Backends::VULKAN,
                "opengl" | "gl" | "gles" => Backends::GL,
                "dx12" | "d3d12" => Backends::DX12,
                "metal" => Backends::METAL,
                _ => continue,
            };
            choice.only = Some(choice.only.unwrap_or(Backends::empty()) | named);
        }
        choice
    }

    /// The interfaces to look for an adapter in, one after the other. Opening one loads the
    /// drivers of every GPU in the machine, so the later ones are opened only when the
    /// earlier ones have no hardware.
    pub fn order(&self) -> Vec<Backends> {
        [Backends::DX12, Backends::VULKAN | Backends::METAL, Backends::GL]
            .into_iter()
            .map(|b| b & self.only.unwrap_or(Backends::all()))
            // (a Backends of another system finds nothing there and costs nothing)
            .filter(|b| !b.is_empty())
            .collect()
    }
}

/// How an interface is called in messages.
pub fn backend_name(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::Dx12 => "Direct3D 12",
        wgpu::Backend::Gl => "OpenGL",
        wgpu::Backend::BrowserWebGpu => "WebGPU",
        wgpu::Backend::Noop => "none",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_of_the_setting() {
        assert_eq!(Choice::parse(""), Choice::default());
        assert_eq!(Choice::parse("off"), Choice { off: true, ..Choice::default() });
        assert_eq!(Choice::parse("Verbose, OpenGL"), Choice { off: false, verbose: true, only: Some(Backends::GL) });
        assert_eq!(Choice::parse("vulkan,gl").only, Some(Backends::VULKAN | Backends::GL));
        // a word of another version changes nothing
        assert_eq!(Choice::parse("glide"), Choice::default());
    }

    #[test]
    fn opengl_comes_last_and_a_named_interface_is_the_only_one() {
        let all = Choice::default().order();
        assert_eq!(all.last(), Some(&Backends::GL));
        assert!(all.iter().any(|b| b.contains(Backends::VULKAN)));
        assert_eq!(Choice::parse("opengl").order(), [Backends::GL]);
        assert_eq!(Choice::parse("vulkan").order(), [Backends::VULKAN]);
        assert_eq!(Choice::parse("gl,vulkan").order(), [Backends::VULKAN, Backends::GL]);
    }
}
