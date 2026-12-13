//! A phone's own maker and model, as its settings show them -- there is no
//! hostname.

pub(super) fn device_name() -> String {
    let prop = |name: &str| {
        std::process::Command::new("getprop")
            .arg(name)
            .output()
            .ok()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .filter(|v| !v.is_empty())
    };
    match (prop("ro.product.manufacturer"), prop("ro.product.model")) {
        (Some(maker), Some(model)) if model.to_lowercase().starts_with(&maker.to_lowercase()) => {
            model
        }
        (Some(maker), Some(model)) => format!("{maker} {model}"),
        (_, Some(model)) => model,
        _ => "An Android phone".to_string(),
    }
}
