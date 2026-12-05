use ksni::Icon;

/// Compiled-in artwork also covers direct binary launches and missing icon files.
pub fn pixmaps() -> Vec<Icon> {
    vec![
        Icon {
            width: 32,
            height: 32,
            data: include_bytes!("../../../assets/branding/klicky-tray-32.argb").to_vec(),
        },
        Icon {
            width: 64,
            height: 64,
            data: include_bytes!("../../../assets/branding/klicky-tray-64.argb").to_vec(),
        },
    ]
}
