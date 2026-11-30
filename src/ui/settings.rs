//! Settings window: language, transparency, terminal input, effects, paths.

use crate::*;

impl TerminalApp {
    /// Settings window; returns whether "save and restart failed sessions" was clicked.
    pub(crate) fn settings_window(
        &mut self,
        ctx: &egui::Context,
        dialog_owner: *mut std::ffi::c_void,
    ) -> bool {
        let app_dir = self.app_dir().to_path_buf();
        let mut apply_paths = false;
        if self.settings {
            egui::Window::new(tr("Einstellungen")).open(&mut self.settings).resizable(false).vscroll(true).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Sprache"));
                    egui::ComboBox::from_id_salt("language")
                        .selected_text(self.workspace.language.label())
                        .show_ui(ui, |ui| {
                            for language in i18n::Language::ALL {
                                ui.selectable_value(&mut self.workspace.language, language, language.label());
                            }
                        });
                });
                // Takes effect immediately; egui redraws every text each frame.
                i18n::set_language(self.workspace.language);
                ui.separator();
                ui.checkbox(&mut self.workspace.compatibility_transparency, tr("Kompatible Fenstertransparenz"));
                let minimum = if self.workspace.compatibility_transparency { 0.2 } else { 0.0 };
                ui.add(egui::Slider::new(&mut self.workspace.opacity, minimum..=1.0).text(tr("Deckkraft")));
                if self.workspace.compatibility_transparency {
                    self.workspace.acrylic = false;
                    ui.small(tr("Windows mischt das gesamte Fenster mit dem Desktop. Auch Schrift und Bedienelemente werden durchsichtig. 1 = undurchsichtig."));
                } else {
                    ui.small(tr("Nur die Hintergrundflächen werden durchsichtig; benötigt Unterstützung durch den Grafiktreiber."));
                }
                ui.add_enabled(!self.workspace.compatibility_transparency, egui::Checkbox::new(&mut self.workspace.acrylic, tr("Hintergrund weichzeichnen (Windows-Acryl)")));
                ui.add(egui::Slider::new(&mut self.workspace.font_size, 10.0..=28.0).text(tr("Schriftgröße")));
                ui.separator();
                ui.checkbox(&mut self.workspace.sixel_enabled, tr("Bilder im Terminal anzeigen (Sixel und lokale Dateien)"));
                ui.small(tr("Bis 4096 Pixel pro Seite, 2 Megapixel je Bild; 16 MiB Bilddaten je Bildschirm. Größenänderungen löschen Bilder. Abschalten entfernt gespeicherte Grafiken."));
                if let Some(backend) = self.sessions.get(&self.focused).and_then(|s| s.backend.as_ref()) { let (images, rejected) = backend.sixel_status(); ui.small(trf!("Aktiver Bereich: {images} Bilder · {rejected} verworfene Bildsequenzen", images = images, rejected = rejected)); }
                ui.separator();
                ui.checkbox(&mut self.workspace.kitty_keyboard, tr("Erweiterte Tastenerkennung für Programme (Kitty-Protokoll)"));
                ui.small(tr("Programme wie Claude Code, Codex oder Neovim unterscheiden damit Umschalt+Enter von Enter und Esc von Strg+[. Abschalten, falls ein abgestürztes Programm die Eingabe mit Tastencodes durcheinanderbringt."));
                ui.separator();
                self.workspace.effects.ui(ui);
                ui.separator();
                self.background_cache.ui(ui, &mut self.workspace.background, dialog_owner);
                ui.separator();
                ui.label(tr("Startordner ohne aktiven Bereich"));
                ui.small(tr("Neue Tabs und Teilungen übernehmen den aktuellen Ordner des aktiven Bereichs. KI-Sitzungen starten im selben Projektordner."));
                ui.text_edit_singleline(&mut self.directory);
                if !PathBuf::from(&self.directory).is_dir() { ui.colored_label(Color32::LIGHT_RED, tr("Dieser Ordner existiert nicht.")); }
                ui.separator();
                ui.label(tr("OpenSSH (leer = automatisch erkennen)"));
                ui.text_edit_singleline(&mut self.workspace.ssh_path);
                ui.label(tr("Shells und KI-CLIs (leer = automatisch erkennen)"));
                egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                for shell in Shell::ALL {
                    ui.label(shell.label());
                    ui.add(egui::TextEdit::singleline(&mut self.workspace.shell_paths[shell as usize]).desired_width(480.0).hint_text(tr("Vollständiger EXE-Pfad oder relativ zum Programmordner")));
                    if let Some(path) = shell.resolve(Some(&self.workspace.shell_paths[shell as usize]), &app_dir) {
                        ui.label(egui::RichText::new(path.display().to_string()).small().color(Color32::LIGHT_GREEN));
                    } else { ui.colored_label(Color32::YELLOW, tr("Nicht gefunden")); }
                }
                });
                apply_paths = ui.button(tr("Speichern und fehlgeschlagene Sitzungen neu starten")).clicked();
                ui.small(tr("Laufende Sitzungen bleiben aktiv. Geänderte Pfade gelten für neue Sitzungen."));
                ui.separator();
                ui.label(tr("Strg+Umschalt+P: Befehlspalette"));
                ui.label(tr("Strg+Tab: Nächster Bereich"));
                ui.label(tr("Strg+Umschalt+Rechts: Nächster Tab"));
                ui.label(tr("Strg+Umschalt+C / V: Kopieren / Einfügen"));
                ui.small(tr("Layouts werden beim Beenden gespeichert. Prozesse und Ausgaben werden nicht wiederhergestellt."));
            });
        }
        apply_paths
    }
}
