//! PTY test mode `--keyboard-test`, built only with the `test-tools` feature.
//!
//! Checks the kitty keyboard protocol end to end through the bundled ConPTY: a console
//! program asks for it with `CSI > 1 u`, the terminal must see the request, and a
//! Shift+Enter encoded as `CSI 13;2u` must reach the program unchanged.

use crate::*;

const CHILD: &str = r#"$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class TvKeys {
    [DllImport("kernel32.dll")] public static extern IntPtr GetStdHandle(int n);
    [DllImport("kernel32.dll")] public static extern bool SetConsoleMode(IntPtr h, uint m);
    [DllImport("kernel32.dll")] public static extern bool ReadFile(IntPtr h, byte[] b, uint n, out uint r, IntPtr o);
}
'@
$stdin = [TvKeys]::GetStdHandle(-10)
# Raw VT input: no line editing, no echo, no Ctrl+C processing.
if (-not [TvKeys]::SetConsoleMode($stdin, 0x200)) { throw 'SetConsoleMode' }
[Console]::Out.Write("$([char]27)[>1u")
[Console]::Out.Write("TV_BEREIT`r`n")
$received = [System.Collections.Generic.List[byte]]::new()
$buffer = [byte[]]::new(64)
while (-not ($received.Count -ge 3 -and $received[$received.Count - 1] -eq 0x75)) {
    $read = 0
    if (-not [TvKeys]::ReadFile($stdin, $buffer, 64, [ref]$read, [IntPtr]::Zero)) { throw 'ReadFile' }
    for ($i = 0; $i -lt $read; $i++) { $received.Add($buffer[$i]) }
}
[Console]::Out.Write("$([char]27)[<u")
[Console]::Out.Write('TV_ERHALTEN:' + (($received | ForEach-Object { $_.ToString('x2') }) -join '') + "`r`n")
"#;

pub(super) fn keyboard_test() -> Result<(), Box<dyn std::error::Error>> {
    use std::time::{Duration, Instant};
    let base = std::env::current_exe()?
        .parent()
        .ok_or("Programmordner fehlt")?
        .to_path_buf();
    let program = Shell::PowerShell
        .resolve(None, &base)
        .ok_or("PowerShell fehlt")?;
    let directory =
        std::env::temp_dir().join(format!("terminalvelocity-keyboard-{}", std::process::id()));
    std::fs::create_dir_all(&directory)?;
    let script = directory.join("kitty-echo.ps1");
    std::fs::write(&script, CHILD)?;
    let result = (|| -> Result<String, Box<dyn std::error::Error>> {
        let (sender, receiver) = mpsc::channel();
        let mut backend = TerminalBackend::new(
            1,
            egui::Context::default(),
            sender,
            BackendSettings {
                shell: program.display().to_string(),
                args: [
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ]
                .into_iter()
                .map(String::from)
                .chain([script.display().to_string()])
                .collect(),
                working_directory: Some(directory.clone()),
                env: Default::default(),
            },
        )?;
        let screen = |backend: &mut TerminalBackend| -> (String, egui_term::TerminalMode) {
            let content = backend.sync();
            (
                content.grid.display_iter().map(|c| c.c).collect(),
                content.terminal_mode,
            )
        };
        // 1. The program's request has to come through ConPTY.
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let (text, mode) = screen(&mut backend);
            if text.contains("TV_BEREIT") {
                if !mode.contains(egui_term::TerminalMode::DISAMBIGUATE_ESC_CODES) {
                    return Err("ConPTY hat CSI > 1 u nicht an das Terminal weitergereicht".into());
                }
                break;
            }
            if Instant::now() > deadline {
                return Err(format!("Testprogramm nicht bereit: {}", text.trim()).into());
            }
            let _ = receiver.recv_timeout(Duration::from_millis(50));
        }
        // 2. Shift+Enter as the view encodes it has to reach the program unchanged.
        backend.process_command(egui_term::BackendCommand::Write(b"\x1b[13;2u".to_vec()));
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let (text, mode) = screen(&mut backend);
            if let Some(rest) = text.split("TV_ERHALTEN:").nth(1) {
                let received: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
                if received != "1b5b31333b3275" {
                    return Err(format!("Programm hat statt CSI 13;2u erhalten: {received}").into());
                }
                // 3. Popping the mode switches the encoding off again.
                if mode.intersects(egui_term::TerminalMode::DISAMBIGUATE_ESC_CODES) {
                    return Err("CSI < u hat den Modus nicht zurückgesetzt".into());
                }
                return Ok(format!("Kitty-Tastaturprotokoll durch ConPTY: Anfrage erkannt, Umschalt+Enter als CSI 13;2u empfangen, Modus zurückgesetzt ({})", program.display()));
            }
            if Instant::now() > deadline {
                return Err(format!("Keine Antwort des Testprogramms: {}", text.trim()).into());
            }
            let _ = receiver.recv_timeout(Duration::from_millis(50));
        }
    })();
    let _ = std::fs::remove_dir_all(&directory);
    let report = result?;
    std::fs::write(base.join("keyboard-test.txt"), report)?;
    Ok(())
}
