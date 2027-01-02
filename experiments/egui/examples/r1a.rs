#![forbid(unsafe_code)]
#[path = "../../r1a/mod.rs"]
mod trial;
use eframe::egui;

fn windows_fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let Some(root) = std::env::var_os("SystemRoot") else {
        eprintln!("SystemRoot missing. Using default fonts.");
        return fonts;
    };
    let dir = std::path::PathBuf::from(root).join("Fonts");
    if !dir.is_absolute() {
        eprintln!("Invalid Windows fonts directory. Using default fonts.");
        return fonts;
    }
    for name in ["meiryo.ttc", "simsunb.ttf", "seguiemj.ttf"] {
        if let Ok(bytes) = std::fs::read(dir.join(name)) {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_owned(bytes).into());
            for family in fonts.families.values_mut() {
                family.push(name.into());
            }
        } else {
            eprintln!("Missing fallback: {name}");
        }
    }
    fonts
}

fn main() -> eframe::Result {
    let mut text = trial::SAMPLE.to_owned();
    let mut result = "未確認";
    let mut fonts = Some(windows_fonts());
    eframe::run_ui_native("R1-A egui", Default::default(), move |ui, frame| {
        if let Some(definitions) = fonts.take() {
            ui.ctx().set_fonts(definitions);
            ui.ctx().request_repaint();
            return;
        }
        let label = ui.label(trial::LABEL);
        ui.add(egui::TextEdit::multiline(&mut text).desired_rows(4))
            .labelled_by(label.id);
        for (i, label) in trial::ACTIONS.into_iter().enumerate() {
            if ui.button(label).clicked() {
                result = if i == 0 {
                    trial::check(&text)
                } else {
                    trial::choose(rfd::FileDialog::new().set_parent(frame), i == 2)
                };
            }
        }
        ui.label(result);
    })
}
